use core::{array, fmt::Write};

use arrayvec::ArrayString;
use embassy_rp::{
    Peri,
    gpio::{Input, Pull},
    i2c::{Async, I2c},
    peripherals::{I2C0, PIN_8, PIN_20},
};
use embassy_time::Timer;
use embedded_graphics::{
    Drawable,
    image::{Image, ImageDrawable},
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
    charge_pump::ChargePump,
    current_dac::{CurrentDac, MAX_CURRENT_MA},
    gui::{
        dialog::Dialog,
        menu::Menu,
        self_test::{SelfTestResults, SweepPoint},
    },
    meter::Meter,
};

type MyDisplay<'a> = Ssd1306Async<
    I2CInterface<I2c<'a, I2C0, Async>>,
    DisplaySize128x64,
    BufferedGraphicsModeAsync<DisplaySize128x64>,
>;

pub struct App<'a> {
    current_view: View,
    display: MyDisplay<'a>,
    meter: Meter<'a>,
    charge_pump: ChargePump<'a>,
    current_dac: CurrentDac<'a>,

    usb_sense: Input<'a>,
    btn_ok: Button<'a>,

    i: usize, // debugging
}

impl<'a> App<'a> {
    pub async fn new(
        i2c: I2c<'a, I2C0, Async>,
        meter: Meter<'a>,
        charge_pump: ChargePump<'a>,
        current_dac: CurrentDac<'a>,

        usb_sense: Peri<'a, PIN_20>,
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
            current_view: View::main_menu(),
            display,
            meter,
            charge_pump,
            current_dac,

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

        TextBox::with_textbox_style(
            "meow :3",
            Rectangle::new(Point::new(0, 0), Size::new(128, 0)),
            character_style,
            textbox_style,
        )
        .draw(&mut self.display)
        .unwrap();

        self.draw_battery_icon().await;

        self.current_view.render(&mut self.display);
        self.display.flush().await.unwrap()
    }

    async fn click(&mut self) {
        match &self.current_view {
            View::MainMenu(menu) => match menu.selection() {
                0 => {
                    // start

                    if self.usb_connected() {
                        BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::ERROR).await;
                        self.current_view = View::usb_connected_error();
                    } else {
                        BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                    }
                }
                1 => {
                    // self-test
                    BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                    self.current_view = View::self_test_preamble();
                }
                2 => {
                    // settings
                    BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::ERROR).await;
                    self.current_view = View::not_implemented_error();
                }
                _ => unreachable!(),
            },
            View::MainMenuError(_) => {
                self.current_view = View::main_menu();
            }
            View::SelfTestPreamble(_) => {
                BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;
                self.self_test().await;
            }
            View::SelfTestResults(_) => {
                self.current_view = View::main_menu();
            }
        }
    }

    async fn self_test(&mut self) {
        self.current_dac.disable();
        self.charge_pump.enable();
        Timer::after_millis(1000).await;
        let voltage = self.meter.charge_pump_voltage().await;
        defmt::info!("{}", voltage);

        let mut sweep = [SweepPoint::empty(); 32];

        defmt::info!(
            "\tRequested current (mA)\tMeasured current (mA)\tComputed resistance (ohms)\tCharge pump voltage (V)\t",
        );

        for i in 0..sweep.len() {
            BUZZER_COMMAND_CHANNEL
                .send(BuzzerCommand::new(
                    u32::try_from(i).unwrap() * 100 + 100,
                    40,
                ))
                .await;

            let requested_current = MAX_CURRENT_MA * i as f64 / 31.0;
            self.current_dac.set_ma(requested_current);
            Timer::after_millis(50).await;
            let measured_current = self.meter.measure_current_ma().await;
            let delta_v = self.meter.delta_voltage().await;
            let computed_resistance = delta_v * 1000.0 / requested_current;
            let charge_pump_voltage = self.meter.charge_pump_voltage().await;

            let mut row = ArrayString::<64>::new();
            write!(
                &mut row,
                "\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t",
                requested_current, measured_current, computed_resistance, charge_pump_voltage
            )
            .unwrap();

            defmt::info!("{}", row.as_str());

            sweep[i] = SweepPoint::new(requested_current, measured_current);
        }

        self.charge_pump.disable();
        self.current_dac.disable();

        self.current_view = View::SelfTestResults(SelfTestResults::new(voltage, sweep));
    }

    // todo this needs hysteresis
    async fn draw_battery_icon(&mut self) {
        let point = Point::new(96, 0);

        let bat_val = self.meter.battery_voltage().await;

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
        }

        Image::new(&size18px::BatteryEmpty::new(BinaryColor::On), point)
            .draw(&mut self.display)
            .unwrap();
    }

    fn usb_connected(&self) -> bool {
        self.usb_sense.is_high()
    }
}

enum View {
    MainMenu(Menu<3>),
    MainMenuError(Dialog),
    SelfTestPreamble(Dialog),
    SelfTestResults(SelfTestResults),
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

    fn not_implemented_error() -> Self {
        Self::MainMenuError(Dialog::new("Not implemented yet *cuddles you*"))
    }

    fn self_test_preamble() -> Self {
        Self::SelfTestPreamble(Dialog::new(
            "Connect a 1K ohm resistor between the electrode terminals, then press OK",
        ))
    }

    fn scroll(&mut self, delta: i32) {
        match self {
            View::MainMenu(menu) => menu.scroll(delta),
            View::MainMenuError(_) => {}
            View::SelfTestPreamble(_) => {}
            View::SelfTestResults(_) => {}
        }
    }

    fn render<E: core::fmt::Debug, D: DrawTarget<Color = BinaryColor, Error = E>>(
        &self,
        display: &mut D,
    ) {
        match self {
            View::MainMenu(menu) => menu.render(display),
            View::MainMenuError(dialog) => dialog.render(display),
            View::SelfTestPreamble(dialog) => dialog.render(display),
            View::SelfTestResults(results) => results.render(display),
        }
    }
}
