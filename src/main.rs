#![no_std]
#![no_main]

mod buzzer;
mod charge_pump;
mod meter;
mod pwm_helpers;

use core::{
    fmt::Write,
    sync::atomic::{AtomicI32, Ordering},
};

use crate::{buzzer::Buzzer, charge_pump::ChargePump, meter::Meter};
use arrayvec::ArrayString;
use defmt::info;
use embassy_executor::Spawner;
use embassy_rp::{
    adc, bind_interrupts, i2c,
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
    ADC_IRQ_FIFO => adc::InterruptHandler;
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

    let mut charge_pump = ChargePump::new(p.PWM_SLICE7, p.PIN_14, p.PIN_15);

    // set up buzzer
    let mut buzzer = Buzzer::new(p.PWM_SLICE3, p.PIN_6, p.PIN_7);

    let mut meter = Meter::new(
        adc::Adc::new(p.ADC, Irqs, adc::Config::default()),
        p.PIN_26,
        p.PIN_27,
        p.PIN_28,
        p.PIN_29,
    );

    let character_style = MonoTextStyle::new(&FONT_6X10, BinaryColor::On);
    let textbox_style = TextBoxStyleBuilder::new()
        .height_mode(HeightMode::FitToText)
        .alignment(HorizontalAlignment::Justified)
        .paragraph_spacing(6)
        .build();

    // Specify the bounding box. Note the 0px height. The `FitToText` height mode will
    // measure and adjust the height of the text box in `into_styled()`.
    let bounds = Rectangle::new(Point::new(0, 0), Size::new(128, 0));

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

        let mut s = ArrayString::<64>::new();
        write!(
            &mut s,
            "Frequency: {} Hz\nVoltage: {:.2} V",
            freq,
            meter.battery_voltage().await
        )
        .unwrap();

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
