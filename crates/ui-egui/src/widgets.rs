//! Numeric fields for the Qwen controls, backed by the framework's named number field.
use craft::ui::contract::{Bind, Show as _};
use craft::ui::text::NumberField;
use std::ops::RangeInclusive;

pub fn integer_value_field(ui: &mut egui::Ui, value: &mut u32, range: RangeInclusive<u32>, width: f32) -> egui::Response {
    let old = *value;
    let field = ui
        .allocate_ui_with_layout(egui::vec2(width, 0.0), *ui.layout(), |ui| {
            NumberField::new("", Bind::given(Some(f64::from(old))))
                .range(f64::from(*range.start())..=f64::from(*range.end()))
                .whole_only(true)
                .commit_decimals(0)
                .step(1.0)
                .show(ui)
                .edit
        })
        .inner;
    if let Some(number) = field.events.landed().copied().flatten() {
        *value = (number.round() as u32).clamp(*range.start(), *range.end());
    }
    let mut response = field.response;
    if old != *value {
        response.mark_changed();
    }
    response
}

#[cfg(test)]
mod tests;
