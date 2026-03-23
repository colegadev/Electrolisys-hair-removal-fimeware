use embassy_rp::{
    Peri,
    pwm::{ChannelAPin, ChannelBPin, Config, Pwm, SetDutyCycle, Slice},
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};

use crate::pwm_helpers::compute_pwm_divider_and_top;

pub static BUZZER_COMMAND_CHANNEL: Channel<CriticalSectionRawMutex, BuzzerCommand, 16> =
    Channel::new();

#[derive(Debug, defmt::Format)]
pub struct BuzzerCommand {
    pub frequency_hz: u32,
    pub duration_ms: u32,
}

impl BuzzerCommand {
    pub const OK: Self = Self::new(700, 100);
    pub const ACCEPT: Self = Self::new(1400, 250);
    pub const ERROR: Self = Self::new(200, 100);
    pub const CLICK: Self = Self::new(100, 25);
    pub const CANCEL: Self = Self::new(500, 50);

    pub const fn new(frequency_hz: u32, duration_ms: u32) -> Self {
        Self {
            frequency_hz,
            duration_ms,
        }
    }
}

pub struct Buzzer<'a> {
    config: Config,
    pwm: Pwm<'a>,
}

impl<'a> Buzzer<'a> {
    pub fn new<T: Slice>(
        slice: Peri<'a, T>,
        a: Peri<'a, impl ChannelAPin<T>>,
        b: Peri<'a, impl ChannelBPin<T>>,
    ) -> Self {
        let mut config = Config::default();
        config.phase_correct = true;
        config.enable = false;
        let pwm = Pwm::new_output_ab(slice, a, b, config.clone());

        Self { config, pwm }
    }

    pub fn enable(&mut self, frequency_hz: u32) {
        let (divider, top) = compute_pwm_divider_and_top(frequency_hz * 2);
        self.config.invert_b = true;
        self.config.top = top;
        self.config.divider = divider;
        self.config.enable = true;
        self.pwm.set_config(&self.config);
        self.pwm.set_duty_cycle_percent(50).unwrap();
    }

    pub fn disable(&mut self) {
        self.config.invert_b = false;
        self.config.enable = false;
        self.pwm.set_config(&self.config);
    }
}
