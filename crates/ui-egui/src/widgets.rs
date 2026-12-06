//! Numeric fields for the Qwen controls, backed by the framework's named number field.
use craft::ui::contract::{Bind, Show as _};
use craft::ui::text::NumberField;
use std::ops::RangeInclusive;

pub fn integer_value_field(ui: &mut egui::Ui, value: &mut u32, range: RangeInclusive<u32>, width: f32) -> egui::Response {
    let old = *value;
    let mut number = Some(f64::from(old));
    let mut response = ui
        .allocate_ui_with_layout(egui::vec2(width, 0.0), *ui.layout(), |ui| {
            NumberField::new("", Bind::bound(&mut number))
                .range(f64::from(*range.start())..=f64::from(*range.end()))
                .whole_only(true)
                .commit_decimals(0)
                .step(1.0)
                .show(ui)
                .edit
                .response
        })
        .inner;
    if let Some(number) = number {
        *value = (number.round() as u32).clamp(*range.start(), *range.end());
    }
    if old != *value {
        response.mark_changed();
    }
    response
}

#[cfg(test)]
mod tests;
