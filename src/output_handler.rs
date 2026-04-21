use core::fmt::Write;

use arrayvec::ArrayString;
use embassy_futures::select::{Either, select};
use embassy_rp::{
    Peri,
    gpio::{Input, Pull},
    peripherals::PIN_16,
};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, signal::Signal,
};
use embassy_time::{Duration, Instant, TimeoutError, Timer, WithTimeout};
use micromath::F32Ext;
use pio::ArrayVec;

use crate::{
    buzzer::{BUZZER_COMMAND_CHANNEL, BuzzerCommand},
    charge_pump::ChargePump,
    current_dac::{CurrentDac, MAX_CURRENT_MA},
    gui::self_test_results::{SelfTestResults, SweepPoint},
    meter::Meter,
};

static OUTPUT_COMMAND_CHANNEL: Channel<CriticalSectionRawMutex, OutputCommand, 1> = Channel::new();
static ABORT_RUN_CHANNEL: Signal<CriticalSectionRawMutex, ()> = Signal::new();

static SELF_TEST_RESULT_CHANNEL: Signal<CriticalSectionRawMutex, SelfTestResults> = Signal::new();
static BATTERY_VOLTAGE_CHANNEL: Signal<CriticalSectionRawMutex, f64> = Signal::new();
static RUN_STATUS_CHANNEL: Signal<CriticalSectionRawMutex, RunStatus> = Signal::new();
static RUN_ABORTED_CHANNEL: Signal<CriticalSectionRawMutex, ()> = Signal::new();

enum OutputCommand {
    SelfTest,
    Run(RunParams),
}

pub struct RunParams {
    pub lye_units: f64,
    pub max_current_ma: f64,
    pub ramp_time_ms: u16,
}

pub struct RunStatus {
    pub lye_units: f64,
    pub current_ma: f64,
    pub measured_current_ma: f64,
    pub body_resistance: f64,
    pub duration_ms: u32,
}

impl Default for RunStatus {
    fn default() -> Self {
        Self {
            lye_units: 0.0,
            current_ma: 0.0,
            measured_current_ma: 0.0,
            body_resistance: 0.0,
            duration_ms: 0,
        }
    }
}

pub struct OutputHandler<'a> {
    charge_pump: ChargePump<'a>,
    current_dac: CurrentDac<'a>,
    meter: Meter<'a>,
    foot_pedal: Input<'a>,
}

impl<'a> OutputHandler<'a> {
    pub fn new(
        charge_pump: ChargePump<'a>,
        current_dac: CurrentDac<'a>,
        meter: Meter<'a>,
        foot_pedal: Peri<'a, PIN_16>,
    ) -> Self {
        Self {
            charge_pump,
            current_dac,
            meter,
            foot_pedal: Input::new(foot_pedal, Pull::Up),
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
            Ok(OutputCommand::Run(params)) => self.run_inner(params).await,
            Err(TimeoutError) => {
                // nothing to do, so let's poll the battery voltage
                BATTERY_VOLTAGE_CHANNEL.signal(self.meter.battery_voltage().await);
            }
        }
    }

    async fn self_test_inner(&mut self) {
        self.current_dac.disable().await;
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
            self.current_dac.set_ma(requested_current).await;
            Timer::after_millis(50).await;
            let measured_current = self.meter.measure_current_ma().await;
            let delta_v = self.meter.delta_voltage().await;
            let computed_resistance = delta_v * 1000.0 / measured_current;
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
        self.current_dac.disable().await;

        SELF_TEST_RESULT_CHANNEL.signal(SelfTestResults::new(voltage, sweep));
    }

    // todo abort if usb is connected
    async fn run_inner(&mut self, params: RunParams) {
        while let Either::First(_) =
            select(self.foot_pedal.wait_for_low(), ABORT_RUN_CHANNEL.wait()).await
        {
            // debounce
            Timer::after_millis(10).await;
            if self.foot_pedal.is_low() {
                self.run_once_inner(&params).await;
            }
        }

        RUN_ABORTED_CHANNEL.signal(());
    }

    async fn run_once_inner(&mut self, params: &RunParams) {
        self.current_dac.disable().await;
        self.charge_pump.enable();
        // not sure about this. may need to just run the charge pump constantly
        Timer::after_millis(100).await;

        BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;

        let mut ramp_down_start_lye_units =
            params.lye_units - params.ramp_time_ms as f64 * params.max_current_ma / 2.0 / 100.0;
        if ramp_down_start_lye_units < params.lye_units / 2.0 {
            // if the amount of lye requested is small, we ramp straight up and then immediately ramp down
            ramp_down_start_lye_units = params.lye_units / 2.0;
        }

        // let mut debugger = Debugger::new();

        // prevents ramp-down from increasing current
        // also allows us to keep track of the initial start current of ramp-down
        let mut max_rampdown_current = 0.0;
        let mut top_current = 0.0;

        let mut total_lye = 0.0;
        let start = Instant::now();
        let mut last = Instant::now();
        while total_lye < params.lye_units && self.foot_pedal.is_low() {
            let measured_current = self.meter.measure_current_ma().await;

            let now = Instant::now();
            total_lye += (now - last).as_millis() as f64 * measured_current / 100.0;
            last = now;

            let delta = now - start;
            let current = if total_lye > params.lye_units {
                0.0
            } else if total_lye > ramp_down_start_lye_units {
                // ramp-down
                let current = (((top_current / params.max_current_ma)
                    * (top_current / (params.lye_units - ramp_down_start_lye_units)
                        * (params.lye_units - total_lye))) as f32)
                    .sqrt()
                    .min(max_rampdown_current as f32) as f64;

                max_rampdown_current = current;

                current
            } else if delta >= Duration::from_millis(params.ramp_time_ms.into()) {
                // steady state
                params.max_current_ma
            } else {
                // ramp-up
                let current =
                    params.max_current_ma * delta.as_millis() as f64 / params.ramp_time_ms as f64;

                top_current = current;
                max_rampdown_current = current;

                current
            };

            // debugger.push(current, total_lye);
            self.current_dac.set_ma(current).await;

            let delta_v = self.meter.delta_voltage().await;
            let body_resistance = delta_v * 1000.0 / measured_current;

            RUN_STATUS_CHANNEL.signal(RunStatus {
                lye_units: total_lye,
                current_ma: current,
                measured_current_ma: measured_current,
                duration_ms: delta.as_millis().try_into().unwrap(),
                body_resistance,
            });

            Timer::after_millis(1).await; // to give other tasks some time
        }

        BUZZER_COMMAND_CHANNEL.send(BuzzerCommand::OK).await;

        self.current_dac.disable().await;
        self.charge_pump.disable();

        // debugger.print();

        Timer::after_millis(10).await; // debounce

        self.foot_pedal.wait_for_high().await;
    }

    // commands

    pub async fn self_test() {
        OUTPUT_COMMAND_CHANNEL
            .sender()
            .send(OutputCommand::SelfTest)
            .await;
    }

    pub async fn run(params: RunParams) {
        OUTPUT_COMMAND_CHANNEL
            .sender()
            .send(OutputCommand::Run(params))
            .await;
    }

    pub fn abort_run() {
        ABORT_RUN_CHANNEL.signal(());
    }

    // responses

    pub fn battery_voltage() -> Option<f64> {
        BATTERY_VOLTAGE_CHANNEL.try_take()
    }

    pub fn try_get_run_status() -> Option<RunStatus> {
        RUN_STATUS_CHANNEL.try_take()
    }

    pub fn run_aborted() -> bool {
        RUN_ABORTED_CHANNEL.try_take().is_some()
    }

    pub async fn self_test_results() -> SelfTestResults {
        SELF_TEST_RESULT_CHANNEL.wait().await
    }
}

// this is for plotting out current & lye vs time
#[allow(dead_code)]
struct Debugger {
    points: ArrayVec<DebugPoint, 2048>,
}

#[allow(dead_code)]
impl Debugger {
    pub fn new() -> Self {
        Self {
            points: ArrayVec::new(),
        }
    }

    pub fn push(&mut self, current_ma: f64, lye_amount: f64) {
        self.points.push(DebugPoint {
            current_ma,
            lye_amount,
        })
    }

    pub fn print(&self) {
        defmt::info!("\tstep\tcurrent (ma)\tlye (LU)\t");
        for (i, p) in self.points.iter().enumerate() {
            defmt::info!("\t{}\t{}\t{}\t", i, p.current_ma, p.lye_amount);
        }
    }
}

struct DebugPoint {
    current_ma: f64,
    lye_amount: f64,
}
