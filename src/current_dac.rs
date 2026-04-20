use embassy_rp::{
    Peri,
    gpio::{Level, Output},
    peripherals::{PIN_9, PIN_10, PIN_11, PIN_12, PIN_13, PIN_20, PIN_21, PIN_22, PIN_23, PIN_24},
};
use num_traits::float::FloatCore;

// The math says this shoudl be 2.313 but I experimentally determined this to be more accurate
// that said, either should be fine
pub const MAX_CURRENT_MA: f64 = 2.24;

pub struct CurrentDac<'a> {
    d0: Output<'a>, // LSB
    d1: Output<'a>,
    d2: Output<'a>,
    d3: Output<'a>,
    d4: Output<'a>, // MSB
}

impl<'a> CurrentDac<'a> {
    pub fn new(
        d0: Peri<'a, PIN_20>,
        d1: Peri<'a, PIN_21>,
        d2: Peri<'a, PIN_22>,
        d3: Peri<'a, PIN_23>,
        d4: Peri<'a, PIN_24>,
    ) -> Self {
        Self {
            d0: Output::new(d0, Level::Low),
            d1: Output::new(d1, Level::Low),
            d2: Output::new(d2, Level::Low),
            d3: Output::new(d3, Level::Low),
            d4: Output::new(d4, Level::Low),
        }
    }

    pub fn disable(&mut self) {
        self.set_raw(0)
    }

    pub fn set_ma(&mut self, val: f64) {
        // 0-31 raw value scales linearly to 0-2.3mA
        self.set_raw((val * 31.0 / MAX_CURRENT_MA).round() as u8);
    }

    fn set_raw(&mut self, val: u8) {
        let val = val.min(0b11111); // clamp for 5 bit DAC

        self.d4.set_level(((val & (1 << 4)) > 0).into());
        self.d3.set_level(((val & (1 << 3)) > 0).into());
        self.d2.set_level(((val & (1 << 2)) > 0).into());
        self.d1.set_level(((val & (1 << 1)) > 0).into());
        self.d0.set_level(((val & 1) > 0).into());
    }
}
