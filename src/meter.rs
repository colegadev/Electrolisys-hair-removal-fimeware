use embassy_rp::{
    Peri,
    adc::{Adc, Async, Channel},
    gpio::Pull,
    peripherals::{PIN_26, PIN_27, PIN_28, PIN_29},
};

pub struct Meter<'a> {
    adc: Adc<'a, Async>,
    current_sense: Peri<'a, PIN_26>,
    battery_sense: Channel<'a>,
    output_voltage_low_sense: Peri<'a, PIN_28>,
    output_voltage_high_sense: Peri<'a, PIN_29>,

    battery_avg: f64,
}

impl<'a> Meter<'a> {
    pub fn new(
        adc: Adc<'a, Async>,
        current_sense: Peri<'a, PIN_26>,
        battery_sense: Peri<'a, PIN_27>,
        output_voltage_low_sense: Peri<'a, PIN_28>,
        output_voltage_high_sense: Peri<'a, PIN_29>,
    ) -> Self {
        Self {
            adc,
            current_sense,
            battery_sense: Channel::new_pin(battery_sense, Pull::None),
            output_voltage_low_sense,
            output_voltage_high_sense,
            battery_avg: 0.0,
        }
    }

    pub async fn battery_voltage(&mut self) -> f64 {
        let val = self.adc.read(&mut self.battery_sense).await.unwrap();
        let instant_voltage = convert_adc_to_voltage(val) * 2.0;

        let avg_voltage = if (self.battery_avg - instant_voltage).abs() > 0.1 {
            instant_voltage
        } else {
            // geometric averaging
            // rp2040 ADC has a ton of noise
            self.battery_avg * 0.99 + instant_voltage * 0.01
        };

        self.battery_avg = avg_voltage;

        avg_voltage
    }
}

fn convert_adc_to_voltage(val: u16) -> f64 {
    val as f64 * 3.3 / 4095.0
}
