use embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice;
use embassy_rp::{
    i2c::{Async, I2c},
    peripherals::I2C1,
};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use num_traits::float::FloatCore;

use crate::mcp4725::Mcp4725;

// theoretical 2.2426
// experimentally determined below
pub const MAX_CURRENT_MA: f64 = 2.426;

type MyDevice<'a> = I2cDevice<'a, CriticalSectionRawMutex, I2c<'a, I2C1, Async>>;

pub struct CurrentDac<'a> {
    dac: Mcp4725<MyDevice<'a>>,
}

impl<'a> CurrentDac<'a> {
    pub fn new(i2c: MyDevice<'a>) -> Self {
        let dac = Mcp4725::new(i2c);
        Self { dac }
    }

    pub async fn disable(&mut self) {
        self.dac.power_down().await.unwrap();
    }

    pub async fn set_ma(&mut self, val: f64) {
        self.set_raw((val * 4095.0 / MAX_CURRENT_MA).round() as u16)
            .await;
    }

    async fn set_raw(&mut self, val: u16) {
        let val = val.min((1 << 12) - 1); // clamp for 12 bit DAC

        self.dac.write_value(val).await.unwrap();
    }
}
