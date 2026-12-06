//! Image action eligibility and the native subject control shared with the unified AI bar.

use crate::PhotocraftApp;

/// The native subject-selection control, shared by the unified AI bar.
pub(crate) fn subject_button(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    use craft::ui::contract::{Props as _, Show as _};
    craft::ui::buttons::IconButton::new(craft::behavior::IconId::new("quick_selection"))
        .label(tl!("Select Subject"))
        .tooltip(tl!("Select Subject"))
        .enabled(enabled)
        .show(ui)
        .response
}

// ── guards ──────────────────────────────────────────────────────────────────

/// Whether `layer_id` is an image layer that should show the image Quick Actions contextual task bar.
///
/// Returns true for:
/// - Smart Objects (placed/embedded/linked image assets);
/// - Pixel/raster layers (including the Background layer and empty pixel layers).
pub fn is_image_layer(st: &photocraft_engine::DocState, layer_id: photocraft_doc::LayerId) -> bool {
    let Some(layer) = st.doc.layer(layer_id) else { return false };
    matches!(layer.content, photocraft_doc::LayerContent::Smart(_) | photocraft_doc::LayerContent::Raster(_))
}

/// All conditions for the bar to show: the toggle is on, no dialog, no transform box open,
/// no modal tool (Crop or Type) task bar active, exactly one active image layer is selected,
/// and it is not a group.
fn wanted(app: &PhotocraftApp) -> bool {
    if !app.ui.panels.context_task_bar {
        return false;
    }
    if app.dialog_open() {
        return false;
    }
    if app.ui.transform.is_some() {
        return false;
    }
    if app.ui.tool == crate::state::Tool::Crop && app.canvas_tools.crop.tool.frame().is_some() {
        return false;
    }
    if app.ui.tool.is_type() && app.ui.text_edit.is_some() {
        return false;
    }
    let Some(st) = app.session.active() else { return false };

    // With two or more layers or a group selected, there should be no bar.
    if st.selected_layers().len() != 1 {
        return false;
    }

    let Some(active_id) = st.active_layer else { return false };
    let Some(layer) = st.doc.layer(active_id) else { return false };
    if matches!(layer.content, photocraft_doc::LayerContent::Group(_)) {
        return false;
    }

    is_image_layer(st, active_id)
}

/// Whether the bar can show now — called from `ui.inspect` so a bar hidden by `ui.set` before
/// the next draw no longer reports last frame's rect.
pub fn eligible(app: &PhotocraftApp) -> bool {
    wanted(app)
}

/// Whether Remove background can run: not in Indexed Color, nor on a layer the command refuses (a smart
/// object, a locked layer).
#[cfg(test)]
fn can_remove_background(app: &PhotocraftApp) -> bool {
    app.session.active().is_some_and(|st| st.doc.mode != photocraft_doc::ColorMode::Indexed) && crate::menus::is_enabled(app, "layer.removeBackground")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn app_with_doc() -> Box<PhotocraftApp> {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        app.session.execute("file.new", json!({"width": 400, "height": 200})).unwrap();
        app.sync_views();
        app
    }

    fn app_with_image() -> Box<PhotocraftApp> {
        let mut app = app_with_doc();
        app.session.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap();
        app.sync_views();
        app
    }

    #[test]
    fn eligible_false_when_context_task_bar_off() {
        let mut app = app_with_image();
        app.ui.panels.context_task_bar = false;
        assert!(!eligible(&app));
    }

    #[test]
    fn eligible_true_on_new_sheet_background() {
        let mut app = app_with_doc();
        app.ui.panels.context_task_bar = true;
        assert!(eligible(&app), "new sheet with Background layer shows contextual task bar");
    }

    #[test]
    fn eligible_true_with_image_layer() {
        let mut app = app_with_image();
        app.ui.panels.context_task_bar = true;
        assert!(eligible(&app));
    }

    #[test]
    fn eligible_false_while_transforming() {
        let mut app = app_with_image();
        app.ui.panels.context_task_bar = true;
        let ctx = egui::Context::default();
        crate::menus::invoke(&mut app, &ctx, "edit.freeTransform", json!({})).unwrap();
        assert!(app.ui.transform.is_some());
        assert!(!eligible(&app));
    }

    #[test]
    fn free_transform_transitions_to_transform_task_bar() {
        let mut app = app_with_image();
        app.ui.panels.context_task_bar = true;
        assert!(eligible(&app));
        assert!(!crate::tools::transform_task_bar::eligible(&app));

        // Invoke Free Transform as the button does
        let ctx = egui::Context::default();
        crate::menus::invoke(&mut app, &ctx, "edit.freeTransform", json!({})).unwrap();
        assert!(app.ui.transform.is_some());
        assert!(!eligible(&app));
        assert!(crate::tools::transform_task_bar::eligible(&app));

        // Commit Free Transform returns to place action bar
        crate::transform_tool::commit(&mut app);
        assert!(app.ui.transform.is_none());
        assert!(eligible(&app));
        assert!(!crate::tools::transform_task_bar::eligible(&app));
    }

    #[test]
    fn eligible_false_with_multiple_layers_selected() {
        let mut app = app_with_doc();
        let bg = app.session.active().unwrap().active_layer.unwrap().0;
        let l1 = app.session.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        app.session.execute("layer.select", json!({"layer": bg})).unwrap();
        app.session.execute("layer.select", json!({"layer": l1, "mode": "add"})).unwrap();
        app.sync_views();
        assert_eq!(app.session.active().unwrap().selected_layers().len(), 2);
        assert!(!eligible(&app), "two or more selected layers must not show image quick actions");
    }

    #[test]
    fn eligible_false_with_group_selected() {
        let mut app = app_with_doc();
        app.session.execute("layer.new.group", json!({})).unwrap();
        app.sync_views();
        let group_id = app.session.active().unwrap().active_layer.unwrap();
        assert!(matches!(app.session.active().unwrap().doc.layer(group_id).unwrap().content, photocraft_doc::LayerContent::Group(_)));
        assert!(!eligible(&app), "group selection must not show image quick actions");
    }

    #[test]
    fn eligible_true_on_empty_pixel_layer() {
        let mut app = app_with_doc();
        app.session.execute("layer.new.layer", json!({})).unwrap();
        app.sync_views();
        assert!(eligible(&app), "empty pixel layer is eligible for task bar");
    }

    #[test]
    fn eligible_true_on_indexed_color() {
        let mut app = app_with_image();
        let d = app.session.active_mut().unwrap();
        let doc = std::sync::Arc::make_mut(d.doc_mut());
        doc.mode = photocraft_doc::ColorMode::Indexed;
        assert!(eligible(&app), "indexed color image layer is eligible for task bar");
    }

    /// Remove background is enabled only where the command runs: not on a smart object or a locked layer.
    #[test]
    fn remove_background_is_enabled_only_where_the_command_takes_the_layer() {
        let mut app = app_with_doc();
        assert!(can_remove_background(&app), "a pixel layer");
        let layer = app.session.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        app.session.execute("layer.setProps", json!({"layer": layer, "locks": {"all": true}})).unwrap();
        assert!(!can_remove_background(&app), "a locked layer");

        let mut smart = app_with_image();
        assert!(!can_remove_background(&smart), "a smart object");
        assert!(smart.run("layer.removeBackground", json!({})).is_err(), "the command refuses it as well");
    }

    #[test]
    fn more_properties_shows_properties_panel() {
        let mut app = app_with_doc();
        let ctx = egui::Context::default();
        crate::panel_docking::show_panel(&mut app, "properties", Some(true)).unwrap();
        assert!(crate::panel_docking::is_front(&app, "properties"));

        // Running window.panel.properties with show: true keeps it open and front
        crate::menus::invoke(&mut app, &ctx, "window.panel.properties", json!({"show": true})).unwrap();
        assert!(crate::panel_docking::is_front(&app, "properties"));
    }
}
