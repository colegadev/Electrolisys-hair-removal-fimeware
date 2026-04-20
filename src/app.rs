use core::sync::atomic::Ordering;

use arrayvec::ArrayString;
use embassy_rp::{
    Peri,
    gpio::{Input, Pull},
    i2c::{Async, I2c},
    peripherals::{I2C0, PIN_8, PIN_20, PIN_25, PIN_26},
};
use embedded_graphics::{
    Drawable,
    image::Image,
    mono_font::{MonoTextStyle, ascii::FONT_8X13},
    pixelcolor::BinaryColor,
    prelude::{DrawTarget, Point, Size},
    primitives::Rectangle,
};
use embedded_icon::{NewIcon, icons::iconoir::size18px};
use embedded_text::{
    TextBox,
    alignment::HorizontalAlignment,
    style::{HeightMode, TextBoxStyleBuilder},
};
use ssd1306::{
    I2CDisplayInterface, Ssd1306Async,
    mode::{BufferedGraphicsModeAsync, DisplayConfigAsync},
    prelude::{DisplayRotation, I2CInterface},
    size::DisplaySize128x64,
};

use crate::{
    button::Button,
    buzzer::{BUZZER_COMMAND_CHANNEL, BuzzerCommand},
    gui::{
        dialog::Dialog, menu::Menu, run_view::RunView, self_test_results::SelfTestResults,
        settings::Settings,
    },
    output_handler::{OutputHandler, RunParams},
    settings::{MAX_CURRENT_UA, RAMP_TIME_MS, TARGET_LYE_LU},
};

type MyDisplay<'a> = Ssd1306Async<
    I2CInterface<I2c<'a, I2C0, Async>>,
    DisplaySize128x64,
    BufferedGraphicsModeAsync<DisplaySize128x64>,
>;

pub struct App<'a> {
    battery_voltage: f64,
    current_view: View,
    display: MyDisplay<'a>,

    usb_sense: Input<'a>,
    btn_ok: Button<'a>,

    i: usize, // debugging
}

impl<'a> App<'a> {
    pub async fn new(
        i2c: I2c<'a, I2C0, Async>,

        usb_sense: Peri<'a, PIN_25>, // todo 26
        btn_ok: Peri<'a, PIN_8>,
    ) -> Self {
        let mut display = Ssd1306Async::new(
            I2CDisplayInterface::new(i2c),
            DisplaySize128x64,
            DisplayRotation::Rotate0,
        )
        .into_buffered_graphics_mode();

        display.init().await.unwrap();

        Self {
            battery_voltage: 0.0,
            current_view: View::main_menu(),
            display,

            usb_sense: Input::new(usb_sense, Pull::None),
            btn_ok: Button::new(btn_ok),

            i: 0,
        }
    }

    pub async fn scroll(&mut self, delta: i32) {
        if delta != 0 {
            BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::CLICK).await;
        }

        self.current_view.scroll(delta);
    }

    // todo rename this to tick? or split this out? idk idk
    pub async fn render(&mut self) {
        self.i += 1;

        if self.btn_ok.clicked() {
            self.click().await;
        }

        let character_style = MonoTextStyle::new(&FONT_8X13, BinaryColor::On);
        let textbox_style = TextBoxStyleBuilder::new()
            .height_mode(HeightMode::FitToText)
            .alignment(HorizontalAlignment::Justified)
            .paragraph_spacing(6)
            .build();

        self.display.clear_buffer();

        let maybe_title = self.current_view.render(&mut self.display).await;
        let title = maybe_title
            .as_ref()
            .map(|x| x.as_str())
            .unwrap_or("meow :3");

        TextBox::with_textbox_style(
            title,
            Rectangle::new(Point::new(0, 0), Size::new(128, 0)),
            character_style,
            textbox_style,
        )
        .draw(&mut self.display)
        .unwrap();

        self.draw_battery_icon().await;

        self.display.flush().await.unwrap()
    }

    async fn click(&mut self) {
        match &mut self.current_view {
            View::MainMenu(menu) => match menu.selection() {
                0 => {
                    // start

                    if self.usb_connected() {
                        BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::ERROR).await;
                        self.current_view = View::usb_connected_error();
                    } else {
                        BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                        self.current_view = View::Run(RunView::new());
                        OutputHandler::run(RunParams {
                            lye_units: TARGET_LYE_LU.load(Ordering::Relaxed) as f64,
                            max_current_ma: MAX_CURRENT_UA.load(Ordering::Relaxed) as f64 / 1000.0,
                            ramp_time_ms: RAMP_TIME_MS.load(Ordering::Relaxed),
                        })
                        .await;
                    }
                }
                1 => {
                    // self-test
                    BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                    self.current_view = View::self_test_preamble();
                }
                2 => {
                    // settings
                    BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                    self.current_view = View::settings_menu();
                }
                _ => unreachable!(),
            },
            View::MainMenuError(_) => {
                self.current_view = View::main_menu();
            }
            View::Run(_) => {
                OutputHandler::abort_run();
                BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::CANCEL).await;
            }
            View::SelfTestPreamble(_) => {
                BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                self.self_test().await;
            }
            View::SelfTestResults(_) => {
                self.current_view = View::main_menu();
            }
            View::SettingsMenu(menu) => match menu.selection() {
                0 => {
                    // electrolysis
                    BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                    self.current_view = View::electrolysis_settings();
                }

                1 => {
                    // about
                    BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                    self.current_view = View::about();
                }
                2 => {
                    // back
                    BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                    self.current_view = View::main_menu();
                }
                _ => unreachable!(),
            },
            View::ElectrolysisSettings(settings) => {
                if settings.click().await {
                    self.current_view = View::settings_menu()
                }
            }
            View::About(_) => {
                BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                self.current_view = View::settings_menu();
            }
        }
    }

    async fn self_test(&mut self) {
        OutputHandler::self_test().await;
        self.current_view = View::SelfTestResults(OutputHandler::self_test_results().await);
    }

    // todo this needs hysteresis
    async fn draw_battery_icon(&mut self) {
        let point = Point::new(104, 0);

        if let Some(new_bat_val) = OutputHandler::battery_voltage() {
            self.battery_voltage = new_bat_val;
        }
        let bat_val = self.battery_voltage;

        if self.usb_connected() {
            Image::new(&size18px::BatteryCharging::new(BinaryColor::On), point)
                .draw(&mut self.display)
                .unwrap();
        } else if bat_val > 3.8 {
            Image::new(&size18px::BatteryFull::new(BinaryColor::On), point)
                .draw(&mut self.display)
                .unwrap();
        } else if bat_val > 3.6 {
            Image::new(&size18px::Battery50::new(BinaryColor::On), point)
                .draw(&mut self.display)
                .unwrap();
        } else {
            Image::new(&size18px::BatteryEmpty::new(BinaryColor::On), point)
                .draw(&mut self.display)
                .unwrap();
        }
    }

    fn usb_connected(&self) -> bool {
        self.usb_sense.is_high()
    }
}

enum View {
    MainMenu(Menu<3>),
    MainMenuError(Dialog),
    Run(RunView),
    SelfTestPreamble(Dialog),
    SelfTestResults(SelfTestResults),
    SettingsMenu(Menu<3>),
    ElectrolysisSettings(Settings),
    About(Dialog),
}

impl View {
    fn main_menu() -> Self {
        Self::MainMenu(Menu::new(["Start", "Self-test", "Settings"]))
    }

    fn usb_connected_error() -> Self {
        Self::MainMenuError(Dialog::new(
            "Cannot start when USB is connected! This is for safety. *meows cutely*",
        ))
    }

    fn self_test_preamble() -> Self {
        Self::SelfTestPreamble(Dialog::new(
            "Connect a 1K ohm resistor between the electrode terminals, then press OK",
        ))
    }

    fn settings_menu() -> Self {
        Self::SettingsMenu(Menu::new(["Electrolysis", "About", "Back"]))
    }

    fn electrolysis_settings() -> Self {
        Self::ElectrolysisSettings(Settings::new())
    }

    fn about() -> Self {
        Self::About(Dialog::new(
            "n3tcat's DIY hair electrolysis machine\nhttps://www.scd31.com\nnever stop meowing!! :3 :3",
        ))
    }

    fn scroll(&mut self, delta: i32) {
        match self {
            View::MainMenu(menu) => menu.scroll(delta),
            View::MainMenuError(_) => {}
            View::SelfTestPreamble(_) => {}
            View::SelfTestResults(_) => {}
            View::Run(_) => {}
            View::SettingsMenu(menu) => menu.scroll(delta),
            View::ElectrolysisSettings(settings) => settings.scroll(delta.try_into().unwrap()),
            View::About(_) => {}
        }
    }

    async fn render<E: core::fmt::Debug, D: DrawTarget<Color = BinaryColor, Error = E>>(
        &mut self,
        display: &mut D,
    ) -> Option<ArrayString<12>> {
        match self {
            View::MainMenu(menu) => {
                menu.render(display);
                Some("Main menu".try_into().unwrap())
            }
            View::MainMenuError(dialog) => {
                dialog.render(display);
                Some("bad kitty!".try_into().unwrap())
            }
            View::SelfTestPreamble(dialog) => {
                dialog.render(display);
                Some("Self-test".try_into().unwrap())
            }
            View::SelfTestResults(results) => {
                results.render(display);
                Some("Self-test".try_into().unwrap())
            }
            View::Run(run_view) => {
                if OutputHandler::run_aborted() {
                    *self = View::main_menu();
                    Some("Main menu".try_into().unwrap())
                } else {
                    Some(run_view.render(display).await)
                }
            }
            View::SettingsMenu(menu) => {
                menu.render(display);

                Some("Settings".try_into().unwrap())
            }
            View::ElectrolysisSettings(settings) => {
                settings.render(display);

                Some("Electrolysis".try_into().unwrap())
            }
            View::About(dialog) => {
                dialog.render(display);

                Some("About".try_into().unwrap())
            }
        }
    }
}
