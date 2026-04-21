use embedded_hal_async::i2c::I2c;

const ADDR: u8 = 0x48;

pub enum Channel {
    A0,
    A1,
    A2,
    A3,
}

impl Channel {
    fn bits(self) -> u16 {
        match self {
            Channel::A0 => 0b100,
            Channel::A1 => 0b101,
            Channel::A2 => 0b110,
            Channel::A3 => 0b111,
        }
    }
}

#[allow(dead_code)]
enum Register {
    Conversion,
    Config,
    LoThres,
    HiThres,
}

impl From<Register> for u8 {
    fn from(value: Register) -> Self {
        match value {
            Register::Conversion => 0,
            Register::Config => 1,
            Register::LoThres => 2,
            Register::HiThres => 3,
        }
    }
}

#[allow(dead_code)]
enum OpStatus {
    NoEffect,
    StartConversion,
}

impl OpStatus {
    fn bits(self) -> u16 {
        match self {
            OpStatus::NoEffect => 0,
            OpStatus::StartConversion => 1,
        }
    }
}

#[allow(dead_code)]
#[derive(Copy, Clone)]
pub enum Range {
    V6_144,
    V4_096,
    V2_048,
    V1_024,
    V0_512,
    V0_256,
}

impl Range {
    fn bits(self) -> u16 {
        match self {
            Range::V6_144 => 0b000,
            Range::V4_096 => 0b001,
            Range::V2_048 => 0b010,
            Range::V1_024 => 0b011,
            Range::V0_512 => 0b100,
            Range::V0_256 => 0b101,
        }
    }

    // volts per step
    pub fn scale(self) -> f64 {
        let voltage = match self {
            Range::V6_144 => 6.144,
            Range::V4_096 => 4.096,
            Range::V2_048 => 2.048,
            Range::V1_024 => 1.024,
            Range::V0_512 => 0.512,
            Range::V0_256 => 0.256,
        };

        voltage / 2047.0
    }
}

#[allow(dead_code)]
enum Mode {
    Continuous,
    SingleShot,
}

impl Mode {
    fn bits(self) -> u16 {
        match self {
            Mode::Continuous => 0,
            Mode::SingleShot => 1,
        }
    }
}

#[allow(dead_code)]
enum DataRate {
    SPS128,
    SPS250,
    SPS490,
    SPS920,
    SPS1600,
    SPS2400,
    SPS3300,
}
impl DataRate {
    fn bits(&self) -> u16 {
        match self {
            DataRate::SPS128 => 0b000,
            DataRate::SPS250 => 0b001,
            DataRate::SPS490 => 0b010,
            DataRate::SPS920 => 0b011,
            DataRate::SPS1600 => 0b100,
            DataRate::SPS2400 => 0b101,
            DataRate::SPS3300 => 0b110,
        }
    }
}

struct ConfigRegister {
    os: OpStatus,
    mux: Channel,
    pga: Range,
    mode: Mode,
    data_rate: DataRate,
}

pub struct Ads1015<I2C: I2c> {
    i2c: I2C,
}

impl<I2C: I2c> Ads1015<I2C> {
    pub fn new(i2c: I2C) -> Self {
        Self { i2c }
    }

    pub async fn read_channel(
        &mut self,
        channel: Channel,
        range: Range,
    ) -> Result<u16, I2C::Error> {
        self.write_config(ConfigRegister {
            os: OpStatus::StartConversion,
            mux: channel,
            pga: range,
            mode: Mode::SingleShot,
            data_rate: DataRate::SPS490,
        })
        .await?;

        self.set_register_for_reading(Register::Config).await?;
        // todo add a delay or check ALERT/RDY or something
        // so we don't lock up the bus and increase power consumption
        loop {
            let mut val = [0];
            self.i2c.read(ADDR, &mut val).await?;
            if val[0] & (1 << 7) > 0 {
                // device is ready
                break;
            }
        }

        let mut bytes = [0, 0];
        self.set_register_for_reading(Register::Conversion).await?;
        self.i2c.read(ADDR, &mut bytes).await?;

        let val = u16::from_be_bytes(bytes) >> 4;
        Ok(val)
    }

    async fn set_register_for_reading(&mut self, register: Register) -> Result<(), I2C::Error> {
        self.i2c.write(ADDR, &[register.into()]).await?;

        Ok(())
    }

    async fn write_config(&mut self, config: ConfigRegister) -> Result<(), I2C::Error> {
        let raw: u16 = 0b11
            | (config.data_rate.bits() << 5)
            | (config.mode.bits() << 8)
            | (config.pga.bits() << 9)
            | (config.mux.bits() << 12)
            | (config.os.bits() << 15);

        self.raw_write(Register::Config, raw).await?;

        Ok(())
    }

    async fn raw_write(&mut self, register: Register, value: u16) -> Result<(), I2C::Error> {
        let [upper, lower] = value.to_be_bytes();
        self.i2c
            .write(ADDR, &[register.into(), upper, lower])
            .await?;

        Ok(())
    }
}
