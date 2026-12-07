use egui::Modifiers;
use egui_kittest::{Harness, kittest::Queryable};

fn number_field(initial: u32, max: u32) -> Harness<'static, Box<crate::PhotocraftApp>> {
    use crate::app::framework::BuildApp as _;
    let mut app = crate::PhotocraftApp::new(photocraft_engine::Session::new(), Default::default());
    crate::PhotocraftApp::setup_context(app.ctx(), Default::default());
    app.ui.ai.steps = Some(initial);
    let mut harness = Harness::builder().build_app(
        move |ui, app| {
            super::integer_value_field(ui, app.ui.ai.steps.as_mut().unwrap(), 1..=max, 80.0).accessible_name("Sampling steps");
        },
        app,
    );
    harness.run_steps(6);
    harness
}

#[test]
fn hover_wheel_changes_integer_field_without_taking_focus() {
    let mut h = number_field(25, 1000);
    h.hover_at(h.get_by_role(egui::accesskit::Role::SpinButton).rect().center());
    h.run_steps(1);
    h.event(egui::Event::MouseWheel {
        source: egui::MouseWheelSource::Unknown,
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(6);
    assert_eq!(h.state().ui.ai.steps.unwrap(), 26);
    assert!(!h.ctx.text_edit_focused());
    h.event(egui::Event::MouseWheel {
        source: egui::MouseWheelSource::Unknown,
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, -1.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(6);
    assert_eq!(h.state().ui.ai.steps.unwrap(), 25);
}

#[test]
fn integer_field_small_range_keeps_whole_sampling_steps() {
    let mut h = number_field(4, 8);
    h.hover_at(h.get_by_role(egui::accesskit::Role::SpinButton).rect().center());
    h.run_steps(1);
    h.event(egui::Event::MouseWheel {
        source: egui::MouseWheelSource::Unknown,
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(6);
    assert_eq!(h.state().ui.ai.steps.unwrap(), 5, "integer controls must not inherit a small range's fractional step");
    assert!(!h.ctx.text_edit_focused());
}
