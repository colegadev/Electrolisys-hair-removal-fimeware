use embassy_rp::{
    Peri,
    pwm::{ChannelAPin, ChannelBPin, Config, Pwm, SetDutyCycle, Slice},
};

use crate::pwm_helpers::compute_pwm_divider_and_top;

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
        let (divider, top) = compute_pwm_divider_and_top(frequency_hz);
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
