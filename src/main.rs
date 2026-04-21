#![no_std]
#![no_main]

mod ads1015;
mod app;
mod button;
mod buzzer;
mod charge_pump;
mod current_dac;
mod gui;
mod mcp4725;
mod meter;
mod output_handler;
mod pwm_helpers;
mod settings;

use core::sync::atomic::{AtomicI32, Ordering};

use crate::{
    app::App,
    buzzer::{BUZZER_COMMAND_CHANNEL, Buzzer},
    charge_pump::ChargePump,
    current_dac::CurrentDac,
    meter::Meter,
    output_handler::OutputHandler,
    settings::SettingsStore,
};
use embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice;
use embassy_executor::Spawner;
use embassy_rp::{
    adc, bind_interrupts,
    flash::Flash,
    i2c::{self, I2c},
    peripherals::{I2C0, I2C1, PIO0},
    pio,
    pio_programs::rotary_encoder::{Direction, PioEncoder, PioEncoderProgram},
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, mutex::Mutex};
use embassy_time::Timer;
use static_cell::StaticCell;

use {defmt_rtt as _, panic_probe as _};

bind_interrupts!(struct Irqs {
    I2C0_IRQ => i2c::InterruptHandler<I2C0>;
        I2C1_IRQ => i2c::InterruptHandler<I2C1>;
    PIO0_IRQ_0 => pio::InterruptHandler<PIO0>;
    ADC_IRQ_FIFO => adc::InterruptHandler;
});

static COUNT: AtomicI32 = AtomicI32::new(0);

#[embassy_executor::task]
async fn encoder(mut encoder: PioEncoder<'static, PIO0, 0>) {
    loop {
        let delta = match encoder.read().await {
            Direction::Clockwise => -1,
            Direction::CounterClockwise => 1,
        };

        COUNT.store(COUNT.load(Ordering::Relaxed) + delta, Ordering::Relaxed);
    }
}

#[embassy_executor::task]
async fn buzzer_handler(mut buzzer: Buzzer<'static>) {
    loop {
        let cmd = BUZZER_COMMAND_CHANNEL.receive().await;
        buzzer.enable(cmd.frequency_hz);
        Timer::after_millis(cmd.duration_ms.into()).await;
        buzzer.disable();
    }
}

#[embassy_executor::task]
async fn store_handler(store: SettingsStore<'static>) {
    store.tick_forever().await;
}

#[embassy_executor::task]
async fn output_handler(mut output_handler: OutputHandler<'static>) {
    output_handler.tick_forever().await;
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    let pio::Pio {
        mut common, sm0, ..
    } = pio::Pio::new(p.PIO0, Irqs);

    let flash = Flash::new_blocking(p.FLASH);
    let store = SettingsStore::new(flash).await;
    spawner.spawn(store_handler(store)).unwrap();

    let prg = PioEncoderProgram::new(&mut common);
    let rotary_encoder = PioEncoder::new(&mut common, sm0, p.PIN_2, p.PIN_3, &prg);

    spawner.spawn(encoder(rotary_encoder)).unwrap();

    let buzzer = Buzzer::new(p.PWM_SLICE3, p.PIN_6, p.PIN_7);
    spawner.spawn(buzzer_handler(buzzer)).unwrap();

    let mut config = i2c::Config::default();
    config.frequency = 400_000;
    let display_i2c = i2c::I2c::new_async(p.I2C0, p.PIN_1, p.PIN_0, Irqs, config);

    // dac & adc on i2c
    let control_i2c = I2c::new_async(p.I2C1, p.PIN_11, p.PIN_10, Irqs, i2c::Config::default());
    static CONTROL_I2C_BUS: StaticCell<
        Mutex<CriticalSectionRawMutex, I2c<'static, I2C1, i2c::Async>>,
    > = StaticCell::new();
    let control_i2c_bus = CONTROL_I2C_BUS.init(Mutex::new(control_i2c));
    let adc_i2c = I2cDevice::new(&*control_i2c_bus);
    let dac_i2c = I2cDevice::new(&*control_i2c_bus);

    let meter = Meter::new(adc_i2c);
    let current_dac = CurrentDac::new(dac_i2c);

    let charge_pump = ChargePump::new(p.PWM_SLICE7, p.PIN_14, p.PIN_15);

    spawner
        .spawn(output_handler(OutputHandler::new(
            charge_pump,
            current_dac,
            meter,
            p.PIN_16,
        )))
        .unwrap();

    let mut app = App::new(display_i2c, p.PIN_26, p.PIN_8).await;

    loop {
        let delta = COUNT.load(Ordering::Relaxed);
        COUNT.store(0, Ordering::Relaxed);
        app.scroll(delta).await;
        app.render().await;
    }
}
