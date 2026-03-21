#![no_std]
#![no_main]

use core::{
    fmt::Write,
    sync::atomic::{AtomicI32, Ordering},
};

use arrayvec::ArrayString;
use defmt::info;
use embassy_executor::Spawner;
use embassy_rp::{
    bind_interrupts, i2c,
    peripherals::{I2C0, PIO0},
    pio,
    pio_programs::rotary_encoder::{Direction, PioEncoder, PioEncoderProgram},
    pwm::{self, SetDutyCycle},
};
use embedded_graphics::{
    Drawable,
    mono_font::{MonoTextStyle, ascii::FONT_6X10},
    pixelcolor::BinaryColor,
    prelude::{Point, Size},
    primitives::Rectangle,
};
use embedded_text::{
    TextBox,
    alignment::HorizontalAlignment,
    style::{HeightMode, TextBoxStyleBuilder},
};
use ssd1306::{
    I2CDisplayInterface, Ssd1306Async, mode::DisplayConfigAsync, prelude::DisplayRotation,
    size::DisplaySize128x64,
};
use {defmt_rtt as _, panic_probe as _};

bind_interrupts!(struct Irqs {
    I2C0_IRQ => i2c::InterruptHandler<I2C0>;
    PIO0_IRQ_0 => pio::InterruptHandler<PIO0>;
});

static COUNT: AtomicI32 = AtomicI32::new(30);

#[embassy_executor::task]
async fn encoder(mut encoder: PioEncoder<'static, PIO0, 0>) {
    loop {
        let delta = match encoder.read().await {
            Direction::Clockwise => 1,
            Direction::CounterClockwise => -1,
        };

        COUNT.store(COUNT.load(Ordering::Relaxed) + delta, Ordering::Relaxed);
    }
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    info!("Hello World! {}", embassy_rp::clocks::clk_sys_freq());

    let pio::Pio {
        mut common, sm0, ..
    } = pio::Pio::new(p.PIO0, Irqs);

    let prg = PioEncoderProgram::new(&mut common);
    let rotary_encoder = PioEncoder::new(&mut common, sm0, p.PIN_2, p.PIN_3, &prg);

    spawner.spawn(encoder(rotary_encoder)).unwrap();

    let mut config = i2c::Config::default();
    config.frequency = 400_000;
    let display_i2c = i2c::I2c::new_async(p.I2C0, p.PIN_1, p.PIN_0, Irqs, config);
    let mut display = Ssd1306Async::new(
        I2CDisplayInterface::new(display_i2c),
        DisplaySize128x64,
        DisplayRotation::Rotate0,
    )
    .into_buffered_graphics_mode();

    display.init().await.unwrap();

    // set up charge pump
    let mut charge_pump_pwm_config = pwm::Config::default();
    charge_pump_pwm_config.invert_b = true;
    charge_pump_pwm_config.top = compute_pwm_period(2000); // 1 kHz
    charge_pump_pwm_config.divider = 16.into();
    charge_pump_pwm_config.phase_correct = true;
    charge_pump_pwm_config.enable = true;
    let mut charge_pump_pwm =
        pwm::Pwm::new_output_ab(p.PWM_SLICE7, p.PIN_14, p.PIN_15, charge_pump_pwm_config);
    charge_pump_pwm.set_duty_cycle_percent(50).unwrap();

    // set up buzzer
    let mut pwm_config = pwm::Config::default();
    pwm_config.invert_b = true;
    pwm_config.top = compute_pwm_period(6000);
    pwm_config.divider = 16.into();
    pwm_config.phase_correct = true;
    pwm_config.enable = false;
    let mut pwm = pwm::Pwm::new_output_ab(p.PWM_SLICE3, p.PIN_6, p.PIN_7, pwm_config.clone());
    pwm.set_duty_cycle_percent(50).unwrap();

    let character_style = MonoTextStyle::new(&FONT_6X10, BinaryColor::On);
    let textbox_style = TextBoxStyleBuilder::new()
        .height_mode(HeightMode::FitToText)
        .alignment(HorizontalAlignment::Justified)
        .paragraph_spacing(6)
        .build();

    // Specify the bounding box. Note the 0px height. The `FitToText` height mode will
    // measure and adjust the height of the text box in `into_styled()`.
    let bounds = Rectangle::new(Point::new(0, 32), Size::new(128, 0));

    loop {
        display.clear_buffer();

        TextBox::with_textbox_style(
            "meowww mrrp mrrp mow   Hello world!!!! :3 :3 :3",
            bounds,
            character_style,
            textbox_style,
        )
        .draw(&mut display)
        .unwrap();

        let freq = COUNT.load(Ordering::Relaxed) * 100;

        let mut s = ArrayString::<32>::new();
        write!(&mut s, "Frequency: {} Hz", freq).unwrap();

        TextBox::with_textbox_style(
            s.as_str(),
            Rectangle::new(Point::new(0, 16), Size::new(128, 0)),
            character_style,
            textbox_style,
        )
        .draw(&mut display)
        .unwrap();

        display.flush().await.unwrap();
    }
}

fn compute_pwm_period(freq: u32) -> u16 {
    let clock_freq_hz = embassy_rp::clocks::clk_sys_freq();
    let divider = 16u8;

    (clock_freq_hz / (freq * divider as u32)) as u16 - 1
}
