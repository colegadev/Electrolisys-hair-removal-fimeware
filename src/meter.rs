use ads1x1x::{
    Ads1x1x, FullScaleRange, TargetAddr,
    channel::{SingleA0, SingleA1, SingleA2, SingleA3},
    ic::{Ads1015, Resolution12Bit},
    mode::OneShot,
};
use embassy_rp::{
    Peri,
    adc::{Adc, Channel},
    gpio::Pull,
    i2c::{Async, I2c},
    peripherals::{I2C1, PIN_26, PIN_27, PIN_28, PIN_29},
};
use nb::block;

const SCALE: f64 = 4.096 / 2047.0; // volts per diff

pub struct Meter<'a> {
    adc: Ads1x1x<I2c<'a, I2C1, Async>, Ads1015, Resolution12Bit, OneShot>,
}

impl<'a> Meter<'a> {
    pub fn new(i2c: I2c<'a, I2C1, Async>) -> Self {
        let mut adc = Ads1x1x::new_ads1015(i2c, TargetAddr::Gnd);
        adc.set_full_scale_range(FullScaleRange::Within4_096V)
            .unwrap();
        Self { adc }
    }

    pub async fn battery_voltage(&mut self) -> f64 {
        let val = block!(self.adc.read(SingleA1)).unwrap();
        val as f64 * 2.0 * SCALE
    }

    pub async fn charge_pump_voltage(&mut self) -> f64 {
        let val = block!(self.adc.read(SingleA3)).unwrap();
        val as f64 * 5.7 * SCALE
    }

    pub async fn low_side_voltage(&mut self) -> f64 {
        let val = block!(self.adc.read(SingleA2)).unwrap();
        val as f64 * 5.7 * SCALE
    }

    pub async fn delta_voltage(&mut self) -> f64 {
        self.charge_pump_voltage().await - self.low_side_voltage().await
    }

    pub async fn measure_current_ma(&mut self) -> f64 {
        let val = block!(self.adc.read(SingleA0)).unwrap();
        val as f64 / 0.680 * SCALE
    }
}
