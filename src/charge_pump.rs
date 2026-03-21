use embassy_rp::{
    Peri,
    pwm::{ChannelAPin, ChannelBPin, Config, Pwm, SetDutyCycle, Slice},
};

use crate::pwm_helpers::compute_pwm_divider_and_top;

pub struct ChargePump<'a> {
    config: Config,
    pwm: Pwm<'a>,
}

impl<'a> ChargePump<'a> {
    pub fn new<T: Slice>(
        slice: Peri<'a, T>,
        a: Peri<'a, impl ChannelAPin<T>>,
        b: Peri<'a, impl ChannelBPin<T>>,
    ) -> Self {
        let (divider, top) = compute_pwm_divider_and_top(3000);
        let mut config = Config::default();
        config.invert_b = true;
        config.top = top;
        config.divider = divider;
        config.phase_correct = true;
        config.enable = false;
        let mut pwm = Pwm::new_output_ab(slice, a, b, config.clone());
        pwm.set_duty_cycle_percent(50).unwrap();

        Self { config, pwm }
    }

    pub fn enable(&mut self) {
        self.config.enable = true;
        self.pwm.set_config(&self.config);
    }

    pub fn disable(&mut self) {
        self.config.enable = false;
        self.pwm.set_config(&self.config);
    }
}
