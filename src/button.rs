use embassy_rp::{
    Peri, PeripheralType,
    gpio::{Input, Pin, Pull},
};

pub struct Button<'a> {
    input: Input<'a>,
    cur_state: bool,
}

impl<'a> Button<'a> {
    pub fn new<PIN: Pin>(pin: Peri<'a, PIN>) -> Self {
        Self {
            input: Input::new(pin, Pull::Up),
            cur_state: true,
        }
    }

    // returns true on button press
    pub fn clicked(&mut self) -> bool {
        let new_state = self.input.is_high();

        let pushed = self.cur_state && !new_state;

        self.cur_state = new_state;

        pushed
    }
}
