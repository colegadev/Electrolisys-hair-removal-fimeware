use embedded_hal_async::i2c::I2c;

const ADDR: u8 = 0x60;

pub struct Mcp4725<I2C: I2c> {
    i2c: I2C,
}

impl<I2C: I2c> Mcp4725<I2C> {
    pub fn new(i2c: I2C) -> Self {
        Self { i2c }
    }

    // expects a 12-bit value
    pub async fn write_value(&mut self, value: u16) -> Result<(), I2C::Error> {
        assert!(value < (1 << 12));
        let [upper, lower] = value.to_be_bytes();
        // upper bits are all 0s, which signifies fast mode and normal operation
        self.i2c.write(ADDR, &[upper, lower]).await?;

        Ok(())
    }

    // disables most of the DAC. Places a 1kohm load between the output and ground
    pub async fn power_down(&mut self) -> Result<(), I2C::Error> {
        self.i2c.write(ADDR, &[0b00010000, 0b00000000]).await
    }
}
