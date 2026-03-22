use core::fmt::Write;

use arrayvec::ArrayString;
use embedded_graphics::{
    Drawable,
    mono_font::{MonoTextStyle, ascii::FONT_6X12},
    pixelcolor::BinaryColor,
    prelude::{DrawTarget, Point, Size},
    primitives::Rectangle,
};
use embedded_text::{
    TextBox,
    alignment::HorizontalAlignment,
    style::{HeightMode, TextBoxStyleBuilder},
};

use crate::output_handler::{OutputHandler, RunStatus};

pub struct RunView {
    status: RunStatus,
}

impl RunView {
    pub fn new() -> Self {
        Self {
            status: RunStatus::default(),
        }
    }

    pub async fn render<E: core::fmt::Debug, D: DrawTarget<Color = BinaryColor, Error = E>>(
        &mut self,
        display: &mut D,
    ) {
        if let Some(status) = OutputHandler::try_get_run_status() {
            self.status = status;
        }

        let mut s = ArrayString::<128>::new();
        write!(
            &mut s,
            "  {:.2} s\n\
             Cur   {:.2} mA ({:.2})\n\
             Lye   {:.2} LU \n\
             Body  {:.2} ohm",
            self.status.duration_ms as f64 / 1000.0,
            self.status.measured_current_ma,
            self.status.measured_current_ma - self.status.current_ma,
            self.status.lye_units,
            self.status.body_resistance
        )
        .unwrap();

        let character_style = MonoTextStyle::new(&FONT_6X12, BinaryColor::On);
        let textbox_style = TextBoxStyleBuilder::new()
            .height_mode(HeightMode::FitToText)
            .alignment(HorizontalAlignment::Left)
            .build();

        TextBox::with_textbox_style(
            s.as_str(),
            Rectangle::new(Point::new(0, 16), Size::new(128, 0)),
            character_style,
            textbox_style,
        )
        .draw(display)
        .unwrap();
    }
}
