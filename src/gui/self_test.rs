const THRESHOLD_CHARGE_PUMP_VOLTS: f64 = 12.0;
const THRESHOLD_MAX_PERCENT_DIFFERENCE: f64 = 5.0;

#[derive(Copy, Clone)]
pub struct SweepPoint {
    pub requested_current_ma: f64,
    pub measured_current_ma: f64,
    // calculated_resistance: f64,
    // charge_pump_voltage: f64,
}

impl SweepPoint {
    pub fn empty() -> Self {
        Self {
            requested_current_ma: 0.0,
            measured_current_ma: 0.0,
        }
    }

    pub fn new(requested_current_ma: f64, measured_current_ma: f64) -> Self {
        Self {
            requested_current_ma,
            measured_current_ma,
        }
    }
}

// todo it would be nice if this graphed things
pub struct SelfTest {
    measured_charge_pump_volts: f64,
    max_percent_difference: f64,
}

impl SelfTest {
    pub fn new(measured_charge_pump_volts: f64, sweep: [SweepPoint; 32]) -> Self {
        let max_percent_difference = sweep
            .iter()
            .map(|point| {
                let delta = point.requested_current_ma - point.measured_current_ma;
                let sum = point.requested_current_ma + point.measured_current_ma;

                delta.abs() * 200.0 / sum
            })
            .fold(f64::NEG_INFINITY, f64::max);

        Self {
            measured_charge_pump_volts,
            max_percent_difference,
        }
    }
}
