use egui::Modifiers;
use egui_kittest::{Harness, kittest::Queryable};

#[test]
fn hover_wheel_changes_integer_field_without_taking_focus() {
    let mut h = Harness::new_ui_state(
        |ui, value: &mut u32| {
            crate::PhotocraftApp::setup_context(ui.ctx(), Default::default());
            super::integer_value_field(ui, value, 1..=1000, 80.0).accessible_name("Sampling steps");
        },
        25,
    );
    h.run();
    h.hover_at(h.get_by_role(egui::accesskit::Role::SpinButton).rect().center());
    h.event(egui::Event::MouseWheel {
        source: egui::MouseWheelSource::Unknown,
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    h.run();
    assert_eq!(*h.state(), 26);
    assert!(!h.ctx.text_edit_focused());
    h.event(egui::Event::MouseWheel {
        source: egui::MouseWheelSource::Unknown,
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, -1.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    h.run();
    assert_eq!(*h.state(), 25);
}

#[test]
fn integer_field_small_range_keeps_whole_sampling_steps() {
    let mut h = Harness::new_ui_state(
        |ui, value: &mut u32| {
            crate::PhotocraftApp::setup_context(ui.ctx(), Default::default());
            super::integer_value_field(ui, value, 1..=8, 80.0).accessible_name("Sampling steps");
        },
        4,
    );
    h.run();
    h.hover_at(h.get_by_role(egui::accesskit::Role::SpinButton).rect().center());
    h.event(egui::Event::MouseWheel {
        source: egui::MouseWheelSource::Unknown,
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    h.run();
    assert_eq!(*h.state(), 5, "integer controls must not inherit a small range's fractional step");
    assert!(!h.ctx.text_edit_focused());
}

