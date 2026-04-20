use ads1x1x::{
    Ads1x1x, TargetAddr,
    channel::{SingleA0, SingleA1},
};
use defmt::dbg;
use embassy_rp::{
    i2c::{Async, I2c},
    peripherals::{I2C1, PIN_10, PIN_11},
};
use nb::block;

pub struct Ads1015Meter {
    //
}

impl Ads1015Meter {
    pub fn new<'a>(i2c: I2c<'a, I2C1, Async>) {
        defmt::info!("xxx");
        let mut adc = Ads1x1x::new_ads1015(i2c, TargetAddr::Gnd);
        dbg!("meow");
        loop {
            let x = block!(adc.read(SingleA1)).unwrap(); // todo very ugly do not do this
            defmt::info!("{}", x);
        }
    }
}
