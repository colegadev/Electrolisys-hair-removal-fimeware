use embassy_rp::{
    Peri,
    adc::{Adc, Async, Channel},
    gpio::Pull,
    peripherals::{PIN_26, PIN_27, PIN_28, PIN_29},
};

pub struct Meter<'a> {
    adc: Adc<'a, Async>,
    current_sense: Channel<'a>,
    battery_sense: Channel<'a>,
    output_voltage_low_sense: Channel<'a>,
    output_voltage_high_sense: Channel<'a>,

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
            current_sense: Channel::new_pin(current_sense, Pull::None),
            battery_sense: Channel::new_pin(battery_sense, Pull::None),
            output_voltage_low_sense: Channel::new_pin(output_voltage_low_sense, Pull::None),
            output_voltage_high_sense: Channel::new_pin(output_voltage_high_sense, Pull::None),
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

    pub async fn charge_pump_voltage(&mut self) -> f64 {
        let val = self
            .adc
            .read(&mut self.output_voltage_high_sense)
            .await
            .unwrap();

        // NOTE: based on the schematic this should be 5.7
        // but we're using 402K resistors instead of 470K
        // (it's what I have on hand)
        convert_adc_to_voltage(val) * 5.02
    }

    pub async fn low_side_voltage(&mut self) -> f64 {
        let val = self
            .adc
            .read(&mut self.output_voltage_low_sense)
            .await
            .unwrap();

        // NOTE: based on the schematic this should be 5.7
        // but we're using 402K resistors instead of 470K
        // (it's what I have on hand)
        convert_adc_to_voltage(val) * 5.02
    }

    pub async fn delta_voltage(&mut self) -> f64 {
        self.charge_pump_voltage().await - self.low_side_voltage().await
    }

    pub async fn measure_current_ma(&mut self) -> f64 {
        let val = self.adc.read(&mut self.current_sense).await.unwrap();

        convert_adc_to_voltage(val) / 0.680
    }
}

fn convert_adc_to_voltage(val: u16) -> f64 {
    val as f64 * 3.3 / 4095.0
}
