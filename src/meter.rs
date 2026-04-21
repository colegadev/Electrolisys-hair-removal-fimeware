use embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice;
use embassy_rp::{
    i2c::{Async, I2c},
    peripherals::I2C1,
};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

use crate::ads1015::{Ads1015, Channel, Range};

type MyDevice<'a> = I2cDevice<'a, CriticalSectionRawMutex, I2c<'a, I2C1, Async>>;

pub struct Meter<'a> {
    adc: Ads1015<MyDevice<'a>>,
}

impl<'a> Meter<'a> {
    pub fn new(i2c: MyDevice<'a>) -> Self {
        let adc = Ads1015::new(i2c);
        Self { adc }
    }

    pub async fn battery_voltage(&mut self) -> f64 {
        let range = Range::V2_048;
        let val = self.adc.read_channel(Channel::A1, range).await.unwrap();
        val as f64 * 2.0 * range.scale()
    }

    pub async fn charge_pump_voltage(&mut self) -> f64 {
        let range = Range::V4_096;
        let val = self.adc.read_channel(Channel::A3, range).await.unwrap();
        val as f64 * 5.7 * range.scale()
    }

    pub async fn low_side_voltage(&mut self) -> f64 {
        let range = Range::V4_096;
        let val = self.adc.read_channel(Channel::A2, range).await.unwrap();
        val as f64 * 5.7 * range.scale()
    }

    pub async fn delta_voltage(&mut self) -> f64 {
        self.charge_pump_voltage().await - self.low_side_voltage().await
    }

    pub async fn measure_current_ma(&mut self) -> f64 {
        let range = Range::V2_048;
        let val = self.adc.read_channel(Channel::A0, range).await.unwrap();
        val as f64 / 0.680 * range.scale()
    }
}
