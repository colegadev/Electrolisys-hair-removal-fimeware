use core::fmt::Write;

use arrayvec::ArrayString;
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, signal::Signal,
};
use embassy_time::{Duration, TimeoutError, Timer, WithTimeout};

use crate::{
    buzzer::{BUZZER_COMMAND_CHANNEL, BuzzerCommand},
    charge_pump::ChargePump,
    current_dac::{CurrentDac, MAX_CURRENT_MA},
    gui::self_test_results::{SelfTestResults, SweepPoint},
    meter::Meter,
};

static OUTPUT_COMMAND_CHANNEL: Channel<CriticalSectionRawMutex, OutputCommand, 1> = Channel::new();
static SELF_TEST_RESULT_CHANNEL: Signal<CriticalSectionRawMutex, SelfTestResults> = Signal::new();
static BATTERY_VOLTAGE: Signal<CriticalSectionRawMutex, f64> = Signal::new();

enum OutputCommand {
    SelfTest,
}

pub struct OutputHandler<'a> {
    charge_pump: ChargePump<'a>,
    current_dac: CurrentDac<'a>,
    meter: Meter<'a>,
}

impl<'a> OutputHandler<'a> {
    pub fn new(charge_pump: ChargePump<'a>, current_dac: CurrentDac<'a>, meter: Meter<'a>) -> Self {
        Self {
            charge_pump,
            current_dac,
            meter,
        }
    }

    pub async fn tick_forever(&mut self) {
        loop {
            self.tick().await;
        }
    }

    async fn tick(&mut self) {
        match OUTPUT_COMMAND_CHANNEL
            .receive()
            .with_timeout(Duration::from_millis(100))
            .await
        {
            Ok(OutputCommand::SelfTest) => self.self_test_inner().await,
            Err(TimeoutError) => {
                // nothing to do, so let's poll the battery voltage
                BATTERY_VOLTAGE.signal(self.meter.battery_voltage().await);
            }
        }
    }

    async fn self_test_inner(&mut self) {
        self.current_dac.disable();
        self.charge_pump.enable();
        Timer::after_millis(1000).await;
        let voltage = self.meter.charge_pump_voltage().await;
        defmt::info!("{}", voltage);

        let mut sweep = [SweepPoint::empty(); 32];

        defmt::info!(
            "\tRequested current (mA)\tMeasured current (mA)\tComputed resistance (ohms)\tCharge pump voltage (V)\t",
        );

        for (i, sample) in sweep.iter_mut().enumerate() {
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

            *sample = SweepPoint::new(requested_current, measured_current);
        }

        self.charge_pump.disable();
        self.current_dac.disable();

        SELF_TEST_RESULT_CHANNEL.signal(SelfTestResults::new(voltage, sweep));
    }

    // commands

    pub async fn self_test() {
        OUTPUT_COMMAND_CHANNEL
            .sender()
            .send(OutputCommand::SelfTest)
            .await;
    }

    // responses

    pub fn battery_voltage() -> Option<f64> {
        BATTERY_VOLTAGE.try_take()
    }

    pub async fn self_test_results() -> SelfTestResults {
        SELF_TEST_RESULT_CHANNEL.wait().await
    }
}
