//! Contextual, native prompt bar. Edits are dispatched through the engine registry.

use craft::behavior::overlay::{Align, Side};
use craft::ui::contract::overlay::{Anchor, Dismiss, Outside, Place};
use craft::ui::contract::{
    Bind, BindMut, Common, Component, Container, ContainerProps, Cx, Entry, Mount, Overlay, Pad, Props as _, Role, Show as _, ShowContainer as _, Sizing,
};
use craft::ui::pickers::Select;
use craft::ui::popover::PopoverStyle;
use craft::ui::runtime::focus::{self, FocusPolicy, FocusRequest};
use craft::ui::style::StyleCx;
use craft::ui::text::TextField;
use egui::{Rect, Stroke, pos2, vec2};
use photocraft_engine::ai_cmds::AiBackend;
use photocraft_engine::ai_cmds::{EditMode, MAX_PROMPT_BYTES, contextual_mode, regeneration, selection_signature, supported_document};
use photocraft_engine::ai_models::{self, Catalog, ModelSettings};
use photocraft_engine::prefs::{ComfyUiModel, ComfyUiTranslationModel};
use photocraft_raster::Surface;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use crate::PhotocraftApp;

type UpscaleDeviceProbe = Arc<Mutex<Option<Result<serde_json::Value, String>>>>;

/// Inputs the canvas must notice even when its picture and tools have not changed.
pub(crate) fn canvas_key(app: &PhotocraftApp) -> impl Serialize + '_ {
    let ai = &app.ui.ai;
    (
        (&ai.open, &ai.prompt, &ai.negative_prompt, ai.cfg, ai.steps, &ai.reference, ai.focus, ai.submit),
        (&ai.cutout_backend, ai.bar_pinned, ai.bar_at, ai.bar_offset),
        (
            ai.available,
            ai.service_available,
            &ai.catalog,
            &ai.available_models,
            &ai.custom_models,
            &ai.translation_models,
            ai.model_settings_open,
            ai.prompt_info_open,
        ),
    )
}

#[derive(Clone)]
pub(crate) struct ReferencePreview(pub Arc<photocraft_engine::ai_cmds::reference::Reference>, pub egui::TextureHandle);
impl std::fmt::Debug for ReferencePreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ReferencePreview").field(&self.0.id).finish()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AiUi {
    pub open: bool,
    pub cutout_backend: Option<String>,
    pub bar_pinned: bool,
    pub bar_at: Option<[f32; 2]>,
    pub bar_offset: [f32; 2],
    pub prompt: String,
    #[serde(rename = "negativePrompt")]
    pub negative_prompt: String,
    pub cfg: Option<f64>,
    pub catalog: Catalog,
    #[serde(rename = "serviceAvailable")]
    pub service_available: bool,
    /// None uses the selected checkpoint's 25/8 default.
    pub steps: Option<u32>,
    pub mode: Option<EditMode>,
    pub rect: Option<[f32; 4]>,
    pub available: bool,
    pub checking: bool,
    #[serde(rename = "availabilityError")]
    pub availability_error: Option<String>,
    #[serde(rename = "availableModels")]
    pub available_models: Vec<ComfyUiModel>,
    #[serde(rename = "customModels")]
    pub custom_models: Vec<String>,
    #[serde(rename = "modelSettingsOpen")]
    pub model_settings_open: bool,
    #[serde(rename = "modelSettingsText")]
    pub model_settings_text: String,
    pub model_settings_encoders: String,
    pub model_settings_port: u32,
    pub model_settings_configs: std::collections::BTreeMap<String, ModelSettings>,
    pub model_settings_te_tab: bool,
    pub model_settings_upscale_tab: bool,
    pub upscale_settings: photocraft_engine::upscale::Preferences,
    #[serde(skip)]
    upscale_devices: Option<UpscaleDeviceProbe>,
    #[serde(rename = "modelSettingsError")]
    pub model_settings_error: Option<String>,
    #[serde(rename = "translationModels")]
    pub translation_models: Vec<ComfyUiTranslationModel>,
    #[serde(rename = "promptInfoOpen")]
    pub prompt_info_open: bool,
    #[serde(rename = "hasPromptHistory")]
    pub has_prompt_history: bool,
    pub reference: Option<serde_json::Value>,
    #[serde(skip)]
    pub(crate) reference_preview: Option<ReferencePreview>,
    #[serde(skip)]
    pub(crate) prompt_presence_key: Option<(u64, u64)>,
    #[serde(skip)]
    pub(crate) prompt_records_key: Option<(u64, u64)>,
    #[serde(skip)]
    pub(crate) prompt_records_xmp: Option<std::sync::Arc<str>>,
    #[serde(skip)]
    pub(crate) prompt_records: Vec<photocraft_engine::ai_prompts::Entry>,
    #[serde(skip)]
    pub(crate) prompt_info_error: Option<String>,
    #[serde(skip)]
    pub(crate) prompt_info_page: usize,
    #[serde(skip)]
    document: Option<u64>,
    #[serde(skip)]
    signature: Option<u64>,
    // Keep old COW tiles alive: a recycled address must not look like an unchanged mask.
    #[serde(skip)]
    selection: Option<Surface>,
    #[serde(skip)]
    focus: bool,
    #[serde(skip)]
    submit: Option<u64>,
    #[serde(skip)]
    prompt_widget: Option<egui::Id>,
    #[serde(skip)]
    negative_widget: Option<egui::Id>,
}

impl PartialEq for AiUi {
    fn eq(&self, other: &Self) -> bool {
        self.cutout_backend == other.cutout_backend
            && self.bar_pinned == other.bar_pinned
            && self.bar_at == other.bar_at
            && self.bar_offset == other.bar_offset
            && self.open == other.open
            && self.reference == other.reference
            && self.prompt == other.prompt
            && self.negative_prompt == other.negative_prompt
            && self.cfg == other.cfg
            && self.catalog == other.catalog
            && self.service_available == other.service_available
            && self.steps == other.steps
            && self.mode == other.mode
            && self.rect == other.rect
            && self.available == other.available
            && self.checking == other.checking
            && self.availability_error == other.availability_error
            && self.available_models == other.available_models
            && self.custom_models == other.custom_models
            && self.model_settings_open == other.model_settings_open
            && self.model_settings_text == other.model_settings_text
            && self.model_settings_encoders == other.model_settings_encoders
            && self.model_settings_port == other.model_settings_port
            && self.model_settings_configs == other.model_settings_configs
            && self.model_settings_te_tab == other.model_settings_te_tab
            && self.model_settings_upscale_tab == other.model_settings_upscale_tab
            && self.upscale_settings == other.upscale_settings
            && self.model_settings_error == other.model_settings_error
            && self.translation_models == other.translation_models
            && self.prompt_info_open == other.prompt_info_open
            && self.has_prompt_history == other.has_prompt_history
    }
}

#[derive(Default)]
pub(crate) struct ServiceProbe {
    endpoint: String,
    custom_names: String,
    backend: Option<Weak<dyn AiBackend>>,
    next_check: f64,
    pending: Option<ProbeSlot>,
}

struct Availability {
    image: Vec<ComfyUiModel>,
    custom: Vec<String>,
    catalog: Catalog,
    translation: Vec<ComfyUiTranslationModel>,
}
type ProbeSlot = Arc<Mutex<Option<Result<Availability, String>>>>;

fn probe(backend: &dyn AiBackend, endpoint: &str, config: &photocraft_engine::prefs::Integrations) -> Result<Availability, String> {
    let catalog = backend.model_catalog(endpoint, config).map_err(|e| e.to_string())?;
    let mut image = Vec::new();
    let mut custom = Vec::new();
    for name in &catalog.models {
        if ai_models::ready(config, &catalog, name) {
            if let Some(model) = ai_models::builtin(name) {
                image.push(model);
            } else {
                custom.push(name.clone());
            }
        }
    }
    if !custom.is_empty() {
        image.push(ComfyUiModel::Custom);
    }
    let translation = backend.available_translation_models(endpoint).unwrap_or_default();
    Ok(Availability { image, custom, catalog, translation })
}

/// One bounded, read-only background check; never wait for HTTP on the UI thread.
pub(crate) fn poll_service(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(backend) = app.session.ai_backend.clone() else {
        app.ai_probe = ServiceProbe::default();
        app.ui.ai.available = false;
        app.ui.ai.service_available = false;
        app.ui.ai.checking = false;
        app.ui.ai.availability_error = None;
        app.ui.ai.catalog = Catalog::default();
        app.ui.ai.available_models.clear();
        app.ui.ai.custom_models.clear();
        app.ui.ai.translation_models.clear();
        return;
    };
    let endpoint = app.session.prefs().integrations.comfyui_url.clone();
    let config = app.session.prefs().integrations.clone();
    let custom_names = format!("{}|{}|{:?}", config.comfyui_custom_models, config.comfyui_custom_encoders, config.comfyui_model_settings);
    let identity = Arc::downgrade(&backend);
    if app.ai_probe.endpoint != endpoint || app.ai_probe.custom_names != custom_names || app.ai_probe.backend.as_ref().is_none_or(|old| !old.ptr_eq(&identity))
    {
        app.ai_probe = ServiceProbe { endpoint: endpoint.clone(), custom_names: custom_names.clone(), backend: Some(identity), ..Default::default() };
        app.ui.ai.available = false;
        app.ui.ai.service_available = false;
        app.ui.ai.checking = false;
        app.ui.ai.availability_error = None;
        app.ui.ai.catalog = Catalog::default();
        app.ui.ai.available_models.clear();
        app.ui.ai.custom_models.clear();
        app.ui.ai.translation_models.clear();
    }
    let now = ctx.input(|i| i.time);
    if !now.is_finite() {
        return;
    }
    let result = app.ai_probe.pending.as_ref().and_then(|slot| slot.lock().unwrap_or_else(PoisonError::into_inner).take());
    if let Some(result) = result {
        app.ai_probe.pending = None;
        app.ai_probe.next_check = now + 15.0;
        app.ui.ai.checking = false;
        match result {
            Ok(Availability { image: models, custom, catalog, translation }) => {
                let single = match models.as_slice() {
                    [model] => Some(*model),
                    _ => None,
                };
                app.ui.ai.available = !models.is_empty();
                app.ui.ai.available_models = models;
                app.ui.ai.service_available = true;
                app.ui.ai.catalog = catalog;
                app.ui.ai.custom_models = custom;
                app.ui.ai.availability_error = None;
                let saved = app.session.prefs().integrations.comfyui_translation_model;
                let next = (!translation.contains(&saved)).then(|| translation.first().copied()).flatten();
                app.ui.ai.translation_models = translation;
                if let Some(model) = next
                    && let Err(error) = set_translation_pref(app, "integrations.comfyuiTranslationModel", json!(model.name()))
                {
                    app.ui.status = error;
                    app.ui.status_error = true;
                }
                if single == Some(ComfyUiModel::Custom) && app.ui.ai.custom_models.len() == 1 {
                    if let Some(name) = app.ui.ai.custom_models.first().cloned()
                        && (app.session.prefs().integrations.comfyui_model != ComfyUiModel::Custom
                            || app.session.prefs().integrations.comfyui_custom_model != name)
                        && let Err(error) = select_custom_model(app, &name)
                    {
                        app.ui.status = error;
                        app.ui.status_error = true;
                    }
                } else if let Some(model) = single.filter(|model| *model != ComfyUiModel::Custom)
                    && model != app.session.prefs().integrations.comfyui_model
                    && let Err(error) = select_model(app, model)
                {
                    app.ui.status = error;
                    app.ui.status_error = true;
                }
            }
            Err(error) => {
                app.ui.ai.available = false;
                app.ui.ai.service_available = false;
                app.ui.ai.catalog = Catalog::default();
                app.ui.ai.available_models.clear();
                app.ui.ai.custom_models.clear();
                app.ui.ai.translation_models.clear();
                app.ui.ai.availability_error = Some(error);
            }
        }
        if !app.ui.ai.available {
            app.ui.ai.open = false;
            app.ui.ai.rect = None;
        }
    }
    if app.ai_probe.pending.is_none() && now >= app.ai_probe.next_check {
        let slot = Arc::new(Mutex::new(None));
        app.ai_probe.pending = Some(slot.clone());
        app.ui.ai.checking = true;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let repaint = ctx.clone();
            let spawned = std::thread::Builder::new().name("photocraft-ai-check".into()).spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| probe(backend.as_ref(), &endpoint, &config)))
                    .map_err(|_| "AI availability check failed".to_owned())
                    .and_then(|r| r);
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
                repaint.request_repaint();
            });
            if let Err(error) = spawned {
                app.ai_probe.pending = None;
                app.ai_probe.next_check = now + 15.0;
                app.ui.ai.checking = false;
                app.ui.ai.available = false;
                app.ui.ai.service_available = false;
                app.ui.ai.availability_error = Some(error.to_string());
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(probe(backend.as_ref(), &endpoint, &config));
            ctx.request_repaint();
        }
    }
    if app.ai_probe.pending.is_none() {
        let wait_ms = ((app.ai_probe.next_check - now).clamp(0.05, 15.0) * 1000.0) as u64;
        ctx.request_repaint_after(std::time::Duration::from_millis(wait_ms));
    }
}

pub(crate) fn clear_document(state: &mut AiUi) {
    let placement = (state.cutout_backend.clone(), state.bar_pinned, state.bar_at, state.bar_offset);
    let (available, checking) = (state.available, state.checking);
    let error = state.availability_error.take();
    let available_models = std::mem::take(&mut state.available_models);
    let catalog = std::mem::take(&mut state.catalog);
    let service_available = state.service_available;
    let custom_models = std::mem::take(&mut state.custom_models);
    let translation_models = std::mem::take(&mut state.translation_models);
    *state = AiUi {
        cutout_backend: placement.0,
        bar_pinned: placement.1,
        bar_at: placement.2,
        bar_offset: if placement.1 { placement.3 } else { [0.0; 2] },
        available,
        checking,
        availability_error: error,
        available_models,
        custom_models,
        translation_models,
        catalog,
        service_available,
        ..Default::default()
    };
}

fn set_translation_pref(app: &mut PhotocraftApp, path: &str, value: serde_json::Value) -> Result<(), String> {
    let old = app.session.prefs().integrations.comfyui_translation_model;
    app.run("prefs.set", json!({"path":path,"value":value}))?;
    crate::prefs_ui::save_preferences(app)?;
    if old != app.session.prefs().integrations.comfyui_translation_model {
        unload_models(app)?;
    }
    Ok(())
}

fn external_toggle(app: &mut PhotocraftApp, ui: &mut egui::Ui, label: &str, height: f32, erase: bool) {
    let enabled = if erase { app.session.prefs().integrations.external_erase } else { app.session.prefs().integrations.external_cutout };
    let path = if erase { "integrations.externalErase" } else { "integrations.externalCutout" };
    let width = external_cutout_width(ui, label);
    if ui.add_sized(vec2(width, height), egui::Button::new(label).selected(enabled).truncate()).on_hover_text(label).clicked() {
        let result = app.run("prefs.set", json!({"path":path,"value":!enabled})).and_then(|_| crate::prefs_ui::save_preferences(app));
        if let Err(error) = result {
            app.ui.status = error;
            app.ui.status_error = true;
        }
    }
}

fn cutout_backend(app: &PhotocraftApp, external: bool) -> &'static str {
    match app.ui.ai.cutout_backend.as_deref() {
        Some("qwen") if app.ui.ai.available => "qwen",
        Some("external") if external => "external",
        Some("builtin") => "builtin",
        _ if app.ui.ai.available => "qwen",
        _ if external => "external",
        _ => "builtin",
    }
}

fn subject_controls(app: &mut PhotocraftApp, ui: &mut egui::Ui, external: Option<&str>) {
    let backend = cutout_backend(app, external.is_some());
    let enabled = if backend == "builtin" {
        app.session.is_enabled("select.subject")
    } else {
        app.session.is_enabled(photocraft_engine::ai_cmds::REMOVE_BACKGROUND_COMMAND)
    };
    if crate::tools::place_action_bar::subject_button(ui, enabled).clicked() {
        let params =
            json!({"backend":backend,"cfg":current_cfg(app),"steps":app.ui.ai.steps.unwrap_or(app.session.prefs().integrations.selected_settings().steps)});
        if let Err(error) = run_image_action(app, "select.subject", params) {
            crate::notices::error(app, error);
        }
    }
    let mut entries = Vec::new();
    if app.ui.ai.available {
        entries.push(Entry::new("qwen", "Qwen"));
    }
    if let Some(label) = external {
        entries.push(Entry::new("external", label.to_owned()));
    }
    entries.push(Entry::new("builtin", tl!("Basic")));
    let response = Select::new(tl!("Method"), Bind::given(backend), &entries).id_salt("cutout-backend").sizing(Sizing::Content).show(ui);
    if let Some(value) = response.events.committed() {
        app.ui.ai.cutout_backend = Some((*value).to_owned());
    }
}

fn bar_position(app: &PhotocraftApp, default: egui::Pos2) -> egui::Pos2 {
    if app.ui.ai.bar_pinned
        && let Some([x, y]) = app.ui.ai.bar_at.filter(|p| p.iter().all(|v| v.is_finite()))
    {
        return pos2(x, y);
    }
    default + vec2(app.ui.ai.bar_offset[0], app.ui.ai.bar_offset[1])
}

fn record_bar_rect(app: &mut PhotocraftApp, rect: Rect) {
    app.ui.ai.rect = Some([rect.min.x, rect.min.y, rect.max.x, rect.max.y]);
    // Availability probes can clear last frame's hit rect; pin the actual bar just drawn.
    if app.ui.ai.bar_pinned && app.ui.ai.bar_at.is_none() {
        app.ui.ai.bar_at = Some([rect.min.x, rect.min.y]);
    }
}

fn bar_handle(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let (rect, response) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::click_and_drag());
    if !ui.is_sizing_pass() && !craft::ui::runtime::measure::active(ui.ctx()) {
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tl!("Move bar")));
    }
    if response.clicked() {
        response.request_focus();
    }
    let color = crate::theme::Tokens::get(ui.ctx()).text;
    for row in [-1.0, 0.0, 1.0] {
        for column in [-0.5, 0.5] {
            ui.painter().circle_filled(rect.center() + vec2(column * 5.0, row * 5.0), 1.2, color);
        }
    }
    let response = response.on_hover_cursor(egui::CursorIcon::Grab);
    let mut d = if response.dragged() { ui.input(|i| i.pointer.delta()) } else { egui::Vec2::ZERO };
    if response.has_focus() {
        ui.input(|i| {
            if i.key_pressed(egui::Key::ArrowLeft) {
                d.x -= 8.0;
            }
            if i.key_pressed(egui::Key::ArrowRight) {
                d.x += 8.0;
            }
            if i.key_pressed(egui::Key::ArrowUp) {
                d.y -= 8.0;
            }
            if i.key_pressed(egui::Key::ArrowDown) {
                d.y += 8.0;
            }
        });
    }
    if d != egui::Vec2::ZERO {
        if app.ui.ai.bar_pinned {
            let at = app.ui.ai.bar_at.get_or_insert([response.rect.min.x, response.rect.min.y]);
            at[0] += d.x;
            at[1] += d.y;
        } else {
            app.ui.ai.bar_offset[0] += d.x;
            app.ui.ai.bar_offset[1] += d.y;
        }
    }
}

fn bar_menu(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    use craft::ui::buttons::IconButton;
    use craft::ui::contract::{PopupKind, Trigger};
    use craft::ui::menu::{Menu, MenuItem};
    let button = IconButton::new(craft::behavior::IconId::new("more")).label(tl!("More options")).popup(PopupKind::Menu).show(ui);
    Menu::new(tl!("More options")).opened_by(&button, Trigger::Click).show(ui, |ui, _| {
        if MenuItem::new(tl!("Pin bar position")).check(app.ui.ai.bar_pinned).show(ui).ran {
            app.ui.ai.bar_pinned = !app.ui.ai.bar_pinned;
            app.ui.ai.bar_at = app.ui.ai.rect.map(|r| [r[0], r[1]]);
            if !app.ui.ai.bar_pinned {
                app.ui.ai.bar_offset = [0.0; 2];
            }
        }
        if MenuItem::new(tl!("Reset bar position")).show(ui).ran {
            app.ui.ai.bar_pinned = false;
            app.ui.ai.bar_at = None;
            app.ui.ai.bar_offset = [0.0; 2];
        }
    });
}

fn external_only_controls(app: &mut PhotocraftApp, ui: &mut egui::Ui, mode: EditMode, label: &str, busy: bool, has_history: bool) -> bool {
    ui.spacing_mut().item_spacing.x = 4.0;
    ui.horizontal(|ui| {
        bar_handle(app, ui);
        let quick = ui
            .add_enabled_ui(!busy, |ui| {
                model_settings_button(app, ui);
                upscale_button(app, ui);
                let enabled = mode != EditMode::GenerativeFill || app.session.prefs().integrations.external_erase;
                let quick = craft::ui::buttons::Button::new(quick_label(mode)).enabled(enabled).show(ui).clicked();
                if mode == EditMode::GenerativeFill {
                    external_toggle(app, ui, label, 24.0, true);
                } else {
                    subject_controls(app, ui, (!label.is_empty()).then_some(label));
                }
                if has_history {
                    crate::ai_prompt_info::button(app, ui);
                }
                quick
            })
            .inner;
        bar_menu(app, ui);
        quick
    })
    .inner
}

fn offline_bar_frame(ctx: &egui::Context) -> egui::Frame {
    let tokens = crate::theme::Tokens::get(ctx);
    egui::Frame::new().fill(tokens.card).stroke(Stroke::new(1.0, tokens.card_border)).corner_radius(tokens.radius_sm).inner_margin(egui::Margin::same(8))
}

fn external_cutout_width(ui: &egui::Ui, label: &str) -> f32 {
    let text = ui.painter().layout_no_wrap(label.to_owned(), egui::TextStyle::Button.resolve(ui.style()), ui.visuals().text_color());
    (text.size().x + ui.spacing().button_padding.x * 2.0 + 8.0).max(38.0)
}

fn unload_models(app: &mut PhotocraftApp) -> Result<(), String> {
    if app.session.jobs().iter().any(|job| job.command == photocraft_engine::ai_cmds::UNLOAD_MODELS_COMMAND) {
        return Ok(());
    }
    if app.session.ai_backend.is_some() {
        app.run(photocraft_engine::ai_cmds::UNLOAD_MODELS_COMMAND, json!({}))?;
    }
    Ok(())
}

fn translation_controls(app: &mut PhotocraftApp, ui: &mut egui::Ui, document: u64) {
    if app.ui.ai.translation_models.is_empty() {
        return;
    }
    let enabled = app.session.prefs().integrations.comfyui_translate_prompt;
    let mut change = None;
    let toggle = craft::ui::buttons::ToggleButton::new(tl!("Translate prompt to English"), Bind::given(enabled))
        .icon(craft::behavior::IconId::new("languages"))
        .icon_only()
        .tooltip(tl!("Translate prompt to English"))
        .show(ui);
    if let Some(selected) = toggle.events.committed() {
        change = Some(("integrations.comfyuiTranslatePrompt", json!(selected)));
    }
    if app.ui.ai.translation_models.len() > 1 {
        let old = app.session.prefs().integrations.comfyui_translation_model;
        let entries: Vec<_> =
            app.ui.ai.translation_models.iter().map(|m| Entry::new(*m, m.label()).closed_label(m.label().trim_start_matches("Hy-MT2 "))).collect();
        let hint = format!("{} · {}", tl!("Prompt translation model"), old.filename());
        let response = Select::new(tl!("Prompt translation model"), Bind::given(old), &entries)
            .id_salt(("ai-translation-model", document))
            .sizing(Sizing::Content)
            .tooltip(hint)
            .show(ui);
        if let Some(selected) = response.events.committed().filter(|&&m| m != old) {
            change = Some(("integrations.comfyuiTranslationModel", json!(selected.name())));
        }
    }
    if let Some((path, value)) = change
        && let Err(error) = set_translation_pref(app, path, value)
    {
        app.ui.status = error;
        app.ui.status_error = true;
    }
}

fn model_ready(app: &PhotocraftApp, model: ComfyUiModel) -> bool {
    if model == ComfyUiModel::Custom && app.ui.ai.catalog.models.is_empty() {
        return app.ui.ai.available && app.ui.ai.custom_models.contains(&app.session.prefs().integrations.comfyui_custom_model);
    }
    let name = if model == ComfyUiModel::Custom { app.session.prefs().integrations.comfyui_custom_model.as_str() } else { model.filename() };
    if !app.ui.ai.catalog.models.is_empty() {
        return ai_models::ready(&app.session.prefs().integrations, &app.ui.ai.catalog, name);
    }
    // Manually enabled/mock frontends have no probe result; live probes never mark an empty list ready.
    app.ui.ai.available && (app.ui.ai.available_models.is_empty() || app.ui.ai.available_models.contains(&model))
}

fn select_model(app: &mut PhotocraftApp, model: ComfyUiModel) -> Result<(), String> {
    let changed = model != app.session.prefs().integrations.comfyui_model;
    app.run("prefs.set", json!({"path":"integrations.comfyuiModel","value":model.name()}))?;
    app.ui.ai.steps = None;
    app.ui.ai.cfg = None;
    crate::prefs_ui::save_preferences(app)?;
    if changed {
        unload_models(app)?;
    }
    Ok(())
}

fn select_custom_model(app: &mut PhotocraftApp, name: &str) -> Result<(), String> {
    let changed = app.session.prefs().integrations.comfyui_model == ComfyUiModel::Custom && app.session.prefs().integrations.comfyui_custom_model != name;
    app.run("prefs.set", json!({"path":"integrations.comfyuiCustomModel","value":name}))?;
    select_model(app, ComfyUiModel::Custom)?;
    if changed {
        unload_models(app)?;
    }
    Ok(())
}

fn model_count(app: &PhotocraftApp) -> usize {
    if !app.ui.ai.catalog.models.is_empty() {
        return app.ui.ai.catalog.models.len();
    }
    app.ui.ai.available_models.iter().filter(|model| **model != ComfyUiModel::Custom).count() + app.ui.ai.custom_models.len()
}

pub(crate) fn open_model_settings(app: &mut PhotocraftApp) {
    let config = &app.session.prefs().integrations;
    app.ui.ai.model_settings_text = config.comfyui_custom_models.clone();
    app.ui.ai.model_settings_encoders = config.comfyui_custom_encoders.clone();
    app.ui.ai.model_settings_configs = config.comfyui_model_settings.clone();
    app.ui.ai.upscale_settings = config.upscale.clone();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let slot = Arc::new(Mutex::new(None));
        let result = Arc::clone(&slot);
        let spawned = std::thread::Builder::new().name("upscale-gpu-probe".into()).spawn(move || {
            let devices = photocraft_engine::upscale::devices();
            *result.lock().unwrap_or_else(PoisonError::into_inner) = Some(devices);
        });
        if let Err(error) = spawned {
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(Err(error.to_string()));
        }
        app.ui.ai.upscale_devices = Some(slot);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.ui.ai.model_settings_port = endpoint_port(&config.comfyui_url);
    }
    app.ui.ai.model_settings_error = None;
    app.ui.ai.model_settings_open = true;
}

fn model_settings_button(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    if crate::icons::button(ui, "settings", 24.0, app.ui.ai.model_settings_open, tl!("AI model settings")).clicked() {
        open_model_settings(app);
    }
}

fn upscale_button(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    if craft::ui::buttons::Button::new(tl!("Upscale")).enabled(!photocraft_engine::upscale::catalog().is_empty()).show(ui).clicked()
        && let Err(error) = run_image_action(app, photocraft_engine::upscale::COMMAND, json!({}))
    {
        app.ui.status = error;
        app.ui.status_error = true;
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn endpoint_port(endpoint: &str) -> u32 {
    photocraft_engine::comfyui::endpoint_url(endpoint).ok().and_then(|url| url.port_or_known_default()).map_or(8188, u32::from)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn with_endpoint_port(endpoint: &str, port: u32) -> Result<String, String> {
    let port = u16::try_from(port).ok().filter(|port| *port != 0).ok_or("Port must be within 1..65535")?;
    let mut url = photocraft_engine::comfyui::endpoint_url(endpoint).map_err(|error| error.to_string())?;
    if url.port_or_known_default() == Some(port) {
        return Ok(endpoint.to_owned());
    }
    url.set_port(Some(port)).map_err(|_| "Invalid server port".to_owned())?;
    Ok(url.to_string())
}

pub(crate) fn model_settings_window(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if !app.ui.ai.model_settings_open {
        return;
    }
    let mut open = true;
    let mut save = false;
    let encoders = photocraft_engine::prefs::custom_model_names(&app.ui.ai.model_settings_encoders).unwrap_or_default();
    let custom = photocraft_engine::prefs::custom_model_names(&app.ui.ai.model_settings_text).unwrap_or_default();
    let mut remove = None;
    egui::Window::new(tl!("AI model settings")).id(egui::Id::unique("ai-model-settings")).open(&mut open).default_width(800.0).show(ctx, |ui| {
        #[cfg(not(target_arch = "wasm32"))]
        if !app.ui.ai.model_settings_upscale_tab {
            ui.horizontal(|ui| {
                ui.label(tl!("ComfyUI port"));
                crate::widgets::integer_value_field(ui, &mut app.ui.ai.model_settings_port, 1..=65535, 70.0).accessible_name(tl!("ComfyUI port"));
            });
        }
        ui.horizontal(|ui| {
            if ui.selectable_label(!app.ui.ai.model_settings_upscale_tab && !app.ui.ai.model_settings_te_tab, tl!("Models")).clicked() {
                app.ui.ai.model_settings_upscale_tab = false;
                app.ui.ai.model_settings_te_tab = false;
            }
            if ui.selectable_label(!app.ui.ai.model_settings_upscale_tab && app.ui.ai.model_settings_te_tab, tl!("Text encoders")).clicked() {
                app.ui.ai.model_settings_upscale_tab = false;
                app.ui.ai.model_settings_te_tab = true;
            }
            if ui.selectable_label(app.ui.ai.model_settings_upscale_tab, tl!("Upscale")).clicked() {
                app.ui.ai.model_settings_upscale_tab = true;
            }
        });
        ui.separator();
        if app.ui.ai.model_settings_upscale_tab {
            upscale_settings_ui(app, ui);
        } else if app.ui.ai.model_settings_te_tab {
            if ai_models::resolve_encoder(Some(ai_models::DEFAULT_ENCODER), &app.ui.ai.catalog.encoders).is_ok() {
                ui.horizontal(|ui| {
                    crate::icons::lock(ui);
                    ui.label(ai_models::DEFAULT_ENCODER);
                });
            }
            ui.label(tl!("One .safetensors filename per line. Compatibility is not checked."));
            ui.add(egui::TextEdit::multiline(&mut app.ui.ai.model_settings_encoders).desired_rows(7).desired_width(f32::INFINITY));
        } else {
            let mut names: Vec<_> = ComfyUiModel::ALL
                .into_iter()
                .filter(|m| app.ui.ai.catalog.models.contains(&m.filename().to_owned()))
                .map(|m| m.filename().to_owned())
                .collect();
            names.extend(custom.iter().filter(|name| ai_models::builtin(name).is_none()).cloned());
            egui::ScrollArea::horizontal().show(ui, |ui| {
                egui::Grid::new("ai-model-config-grid").striped(true).show(ui, |ui| {
                    for label in ["Filename", "Text encoder", "CFG", "Steps", "Sampling profile", ""] {
                        ui.label(tl!(label));
                    }
                    ui.end_row();
                    for name in names {
                        let pinned = ai_models::builtin(&name);
                        let defaults = app.session.prefs().integrations.settings_for(&name);
                        let config = app.ui.ai.model_settings_configs.entry(name.clone()).or_insert(defaults);
                        ui.horizontal(|ui| {
                            if pinned.is_some() {
                                crate::icons::lock(ui);
                            }
                            ui.add_sized(vec2(175.0, 24.0), egui::Label::new(&name).truncate()).on_hover_text(&name);
                        });
                        let mut entries = vec![Entry::new(None, "Default")];
                        entries.extend(encoders.iter().map(|name| Entry::new(Some(name.clone()), name.clone())));
                        Select::new("Text encoder", Bind::bound(&mut config.text_encoder), &entries).id_salt(("model-te", &name)).show(ui);
                        let mut cfg = config.cfg as f32;
                        let fixed = pinned == Some(ComfyUiModel::TurboInt8);
                        if fixed {
                            cfg = 1.0;
                        }
                        ui.add_enabled_ui(!fixed, |ui| {
                            ui.add_sized([48.0, 0.0], egui::DragValue::new(&mut cfg).range(1.0..=100.0).fixed_decimals(2).speed(0.01));
                        });
                        config.cfg = f64::from(cfg);
                        crate::widgets::integer_value_field(ui, &mut config.steps, 1..=1000, 48.0).accessible_name(tl!("Sampling steps"));
                        if let Some(model) = pinned {
                            config.turbo = model.is_turbo();
                            ui.label(if config.turbo { "Turbo" } else { tl!("Normal") });
                        } else {
                            ui.checkbox(&mut config.turbo, "Turbo");
                        }
                        if pinned.is_none() && crate::icons::button(ui, "trash", 20.0, false, tl!("Delete")).clicked() {
                            remove = Some(name.clone());
                        }
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            ui.label(tl!("Custom model filenames (one per line)"));
            ui.add(egui::TextEdit::multiline(&mut app.ui.ai.model_settings_text).desired_rows(3).desired_width(f32::INFINITY));
        }
        if let Some(error) = &app.ui.ai.model_settings_error {
            ui.label(error);
        }
        ui.horizontal(|ui| {
            save = ui.button(tl!("Save")).clicked();
            if app.ui.ai.model_settings_upscale_tab && ui.button(tl!("Reset to defaults")).clicked() {
                app.ui.ai.upscale_settings = photocraft_engine::upscale::Preferences::default();
                app.ui.ai.model_settings_error = None;
            }
        });
    });
    if let Some(name) = remove {
        app.ui.ai.model_settings_text = custom.into_iter().filter(|value| value != &name).collect::<Vec<_>>().join("\n");
        app.ui.ai.model_settings_configs.remove(&name);
    }
    app.ui.ai.model_settings_open = open;
    if save {
        let result = if app.ui.ai.model_settings_upscale_tab { save_upscale_settings(app) } else { save_model_settings(app) };
        match result {
            Ok(()) => {
                app.ui.ai.model_settings_open = false;
                if !app.ui.ai.model_settings_upscale_tab {
                    app.ui.ai.steps = None;
                    app.ui.ai.cfg = None;
                }
            }
            Err(error) => app.ui.ai.model_settings_error = Some(error),
        }
    }
}

fn save_model_settings(app: &mut PhotocraftApp) -> Result<(), String> {
    let models = photocraft_engine::prefs::custom_model_names(&app.ui.ai.model_settings_text)?;
    let encoders = photocraft_engine::prefs::custom_model_names(&app.ui.ai.model_settings_encoders)?;
    let mut config = app.session.prefs().integrations.clone();
    #[cfg(not(target_arch = "wasm32"))]
    {
        config.comfyui_url = with_endpoint_port(&config.comfyui_url, app.ui.ai.model_settings_port)?;
    }
    config.comfyui_custom_models = models.iter().filter(|name| ai_models::builtin(name).is_none()).cloned().collect::<Vec<_>>().join("\n");
    config.comfyui_custom_encoders = encoders.join("\n");
    config.comfyui_model_settings = app.ui.ai.model_settings_configs.clone();
    config.comfyui_model_settings.retain(|name, _| ai_models::builtin(name).is_some() || models.contains(name));
    for settings in config.comfyui_model_settings.values_mut() {
        if settings.text_encoder.as_ref().is_some_and(|name| name != ai_models::DEFAULT_ENCODER && !encoders.contains(name)) {
            settings.text_encoder = None;
        }
        settings.validate()?;
    }
    if config.comfyui_model == ComfyUiModel::Custom && !models.contains(&config.comfyui_custom_model) {
        config.comfyui_model = ComfyUiModel::QwenImage21;
        config.comfyui_custom_model.clear();
    }
    app.run("prefs.set", json!({"path":"integrations","value":config}))?;
    crate::prefs_ui::save_preferences(app)
}

fn upscale_settings_ui(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    use photocraft_engine::upscale;
    let models = upscale::catalog();
    if models.is_empty() {
        ui.label(tl!("No local upscaler installed"));
        return;
    }
    let prefs = &mut app.ui.ai.upscale_settings;
    let Some(first) = models.first() else { return };
    let mut selected = upscale::selected(prefs, &models).unwrap_or(first).id.clone();
    ui.horizontal(|ui| {
        ui.label(tl!("Model"));
        let entries: Vec<_> = models.iter().map(|m| Entry::new(m.id.clone(), m.name.clone())).collect();
        Select::new(tl!("Model"), Bind::bound(&mut selected), &entries).id_salt("upscale-model").show(ui);
    });
    prefs.model = selected;
    let Some(model) = upscale::selected(prefs, &models) else { return };
    let settings = prefs.profiles.entry(model.id.clone()).or_insert_with(|| model.defaults.clone());
    // Existing saved 1024 px profiles remain runnable, but no longer appear in the selector.
    if !model.restoration && settings.tile == 1024 {
        settings.tile = 512;
        if settings.overlap >= settings.tile {
            settings.overlap = 128;
        }
    }
    let devices =
        app.ui.ai.upscale_devices.as_ref().and_then(|s| s.lock().unwrap_or_else(PoisonError::into_inner).clone()).and_then(Result::ok).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label("GPU");
        let mut entries = vec![Entry::new(-1, tl!("Auto"))];
        for device in devices.as_array().into_iter().flatten() {
            if let (Some(id), Some(name)) =
                (device.get("id").and_then(|v| v.as_i64()).and_then(|v| i32::try_from(v).ok()), device.get("name").and_then(|v| v.as_str()))
            {
                entries.push(Entry::new(id, name.to_owned()));
            }
        }
        let fallback = format!("GPU {}", settings.gpu);
        Select::new("GPU", Bind::bound(&mut settings.gpu), &entries).id_salt("upscale-gpu").placeholder(fallback).show(ui);
    });
    if model.restoration {
        ui.horizontal(|ui| {
            ui.label(tl!("Noise reduction"));
            let names = ["None", "Low", "Medium", "High", "Highest"];
            let entries: Vec<_> = names.iter().enumerate().map(|(i, name)| Entry::new(i as i32 - 1, tl!(name))).collect();
            Select::new(tl!("Noise reduction"), Bind::bound(&mut settings.noise), &entries).id_salt("upscale-noise").placeholder(tl!("None")).show(ui);
        });
    } else {
        ui.checkbox(&mut settings.tiling, tl!("Tiling"));
    }
    ui.add_enabled_ui(settings.tiling, |ui| {
        ui.horizontal(|ui| {
            ui.label(tl!("Tile size"));
            let sizes: &[u32] = if model.restoration { &[64, 256, 400, 640] } else { &[128, 256, 512] };
            let entries: Vec<_> = sizes.iter().map(|&size| Entry::new(size, size.to_string())).collect();
            let fallback = settings.tile.to_string();
            Select::new(tl!("Tile size"), Bind::bound(&mut settings.tile), &entries)
                .id_salt("upscale-tile")
                .placeholder(fallback)
                .tooltip(if model.restoration { "400 → 384" } else { "" })
                .show(ui);
        });
        if !model.restoration {
            ui.horizontal(|ui| {
                ui.label(tl!("Overlap"));
                crate::widgets::integer_value_field(ui, &mut settings.overlap, 0..=1023, 70.0);
            });
        }
    });
    if model.restoration {
        ui.horizontal(|ui| {
            ui.label(tl!("Alpha channel"));
            let entries = [Entry::new(true, tl!("Auto")), Entry::new(false, tl!("Disable"))];
            Select::new(tl!("Alpha channel"), Bind::bound(&mut settings.alpha), &entries).id_salt("upscale-alpha").show(ui);
        });
        ui.checkbox(&mut settings.tta, "TTA");
        ui.horizontal(|ui| {
            ui.label(tl!("Batch size"));
            let entries = [1, 4, 8, 16, 32].map(|n| Entry::new(n, n.to_string()));
            Select::new(tl!("Batch size"), Bind::bound(&mut settings.batch), &entries).id_salt("upscale-batch").show(ui);
        });
    }
    ui.collapsing(tl!("Advanced"), |ui| {
        ui.horizontal(|ui| {
            ui.label("TensorRT workspace (MiB)");
            crate::widgets::integer_value_field(ui, &mut settings.workspace_mib, 512..=8192, 80.0);
        });
    });
}

fn save_upscale_settings(app: &mut PhotocraftApp) -> Result<(), String> {
    let prefs = &app.ui.ai.upscale_settings;
    let models = photocraft_engine::upscale::catalog();
    for model in &models {
        if let Some(settings) = prefs.profiles.get(&model.id) {
            settings.validate(model)?;
        }
    }
    let value = serde_json::to_value(prefs).map_err(|e| e.to_string())?;
    app.run("prefs.set", json!({"path":"integrations.upscale","value":value}))?;
    crate::prefs_ui::save_preferences(app)
}

fn current_cfg(app: &PhotocraftApp) -> f64 {
    if app.session.prefs().integrations.comfyui_model == ComfyUiModel::TurboInt8 {
        1.0
    } else {
        app.ui.ai.cfg.unwrap_or(app.session.prefs().integrations.selected_settings().cfg)
    }
}

fn cfg_controls(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let mut cfg = current_cfg(app) as f32;
    ui.add_enabled_ui(app.session.prefs().integrations.comfyui_model != ComfyUiModel::TurboInt8, |ui| {
        if ui
            .add_sized([42.0, 24.0], egui::DragValue::new(&mut cfg).range(1.0..=100.0).fixed_decimals(2).speed(0.01))
            .accessible_name("CFG")
            .on_hover_text("CFG")
            .changed()
        {
            app.ui.ai.cfg = Some(f64::from(cfg));
        }
    });
}

fn model_selector(app: &mut PhotocraftApp, ui: &mut egui::Ui, document: u64, max_width: f32) {
    if model_count(app) == 1 {
        return;
    }
    let selected_model = app.session.prefs().integrations.comfyui_model;
    let selected =
        if selected_model == ComfyUiModel::Custom { app.session.prefs().integrations.comfyui_custom_model.clone() } else { selected_model.name().to_owned() };
    let models = if app.ui.ai.catalog.models.is_empty() {
        app.ui.ai.available_models.clone()
    } else {
        ComfyUiModel::ALL.into_iter().filter(|model| app.ui.ai.catalog.models.contains(&model.filename().to_owned())).collect()
    };
    let mut entries: Vec<_> = models
        .into_iter()
        .filter(|model| *model != ComfyUiModel::Custom)
        .map(|m| Entry::new(m.name().to_owned(), m.label()).enabled(model_ready(app, m)))
        .collect();
    let custom: Vec<_> = if app.ui.ai.catalog.models.is_empty() {
        app.ui.ai.custom_models.clone()
    } else {
        app.ui.ai.catalog.models.iter().filter(|name| ai_models::builtin(name).is_none()).cloned().collect()
    };
    entries.extend(custom.iter().map(|name| Entry::new(name.clone(), name.trim_end_matches(".safetensors").to_owned())));
    let fallback = if selected_model == ComfyUiModel::Custom { selected.trim_end_matches(".safetensors") } else { selected_model.label() }.to_owned();
    let hint = if selected_model == ComfyUiModel::Custom { selected.clone() } else { selected_model.filename().to_owned() };
    let mut select = Select::new(tl!("Model"), Bind::given(selected.clone()), &entries)
        .id_salt(("ai-model", document))
        .sizing(Sizing::Content)
        .placeholder(fallback)
        .tooltip(hint);
    let size = select.measure_in(ui, craft::behavior::Proposal::Ideal);
    let (_, rect) = ui.allocate_space(vec2(size.x.min(max_width), size.y));
    let response = select.show_at(ui, rect);
    if let Some(selected) = response.events.committed().filter(|&m| m != &selected) {
        let result = match ComfyUiModel::parse(selected) {
            Some(model) => select_model(app, model),
            None => select_custom_model(app, selected),
        };
        match result {
            Ok(()) => app.ui.ai.focus = app.ui.ai.open,
            Err(error) => {
                app.ui.status = error;
                app.ui.status_error = true;
            }
        }
    }
}

fn step_controls(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let default = app.session.prefs().integrations.selected_settings().steps;
    let mut steps = app.ui.ai.steps.unwrap_or(default);
    if crate::widgets::integer_value_field(ui, &mut steps, 1..=photocraft_engine::ai_cmds::MAX_STEPS, 38.0)
        .accessible_name(tl!("Sampling steps"))
        .on_hover_text(tl!("Sampling steps"))
        .changed()
    {
        app.ui.ai.steps = Some(steps);
    }
    if crate::icons::button(ui, "rotate_cw", 16.0, false, &format!("{} ({default})", tl!("Reset steps to model default"))).clicked() {
        app.ui.ai.steps = None;
    }
}

pub fn open(app: &mut PhotocraftApp) -> Result<(), String> {
    let st = app.session.active().ok_or("no document open")?;
    supported_document(&st.doc)?;
    let mode = contextual_mode(&app.session, st);
    sync(&mut app.ui.ai, &st.doc, mode);
    app.ui.ai.open = true;
    app.ui.ai.focus = true;
    Ok(())
}

pub fn set_prompt(app: &mut PhotocraftApp, prompt: String) -> Result<(), String> {
    let st = app.session.active().ok_or("no document open")?;
    supported_document(&st.doc)?;
    let mode = contextual_mode(&app.session, st);
    sync(&mut app.ui.ai, &st.doc, mode);
    app.ui.ai.prompt = prompt;
    Ok(())
}

pub fn set_steps(app: &mut PhotocraftApp, steps: Option<u32>) -> Result<(), String> {
    let st = app.session.active().ok_or("no document open")?;
    supported_document(&st.doc)?;
    let mode = contextual_mode(&app.session, st);
    sync(&mut app.ui.ai, &st.doc, mode);
    app.ui.ai.steps = steps;
    Ok(())
}

fn sync(state: &mut AiUi, doc: &photocraft_doc::Document, mode: EditMode) {
    if state.document != Some(doc.id.0) {
        clear_document(state);
        state.document = Some(doc.id.0);
    }
    let signature = selection_signature(doc);
    state.mode = Some(mode);
    if state.signature != Some(signature) {
        state.signature = Some(signature);
        state.selection = doc.selection.clone();
    }
}

fn label(mode: EditMode) -> &'static str {
    match mode {
        EditMode::PromptGenerate => tl!("Prompt Generate"),
        EditMode::PromptEdit => tl!("Prompt Edit"),
        EditMode::GenerativeFill => tl!("Generative Fill"),
    }
}

fn quick_label(mode: EditMode) -> &'static str {
    match mode {
        EditMode::PromptGenerate => "",
        EditMode::PromptEdit => tl!("Remove Background"),
        EditMode::GenerativeFill => tl!("Remove"),
    }
}

fn run_image_action(app: &mut PhotocraftApp, command: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
    if app.ui.ai.available && params.get("backend").and_then(serde_json::Value::as_str) != Some("qwen") {
        let background = app.background_jobs;
        app.run(photocraft_engine::ai_cmds::UNLOAD_MODELS_COMMAND, json!({"then":{"command":command,"params":params,"background":background}}))
    } else {
        app.run(command, params)
    }
}

fn quick_action(app: &mut PhotocraftApp, mode: EditMode) -> Result<(), String> {
    if mode == EditMode::PromptEdit && cutout_backend(app, photocraft_engine::ai_cmds::external_cutout_label().is_some()) == "builtin" {
        run_image_action(app, "layer.removeBackground", json!({"backend":"builtin"}))?;
        app.ui.ai.open = false;
        return Ok(());
    }
    let result = match mode {
        EditMode::PromptGenerate => Err("enter a prompt to generate an image".into()),
        EditMode::PromptEdit => run_image_action(app,
            if cutout_backend(app, photocraft_engine::ai_cmds::external_cutout_label().is_some()) == "builtin" { "layer.removeBackground" } else { photocraft_engine::ai_cmds::REMOVE_BACKGROUND_COMMAND },
            json!({"backend":cutout_backend(app, photocraft_engine::ai_cmds::external_cutout_label().is_some()),"name":quick_label(mode),"cfg":current_cfg(app),"negativePrompt":app.ui.ai.negative_prompt,"steps":app.ui.ai.steps.unwrap_or(app.session.prefs().integrations.selected_settings().steps)}),
        ),
        EditMode::GenerativeFill if app.session.prefs().integrations.external_erase && photocraft_engine::ai_cmds::external_erase_label().is_some() => app.run(photocraft_engine::ai_cmds::REMOVE_SELECTION_COMMAND, json!({})),
        EditMode::GenerativeFill => app.run(
            mode.command(),
            json!({"prompt":"","name":quick_label(mode),"cfg":current_cfg(app),"negativePrompt":app.ui.ai.negative_prompt,"steps":app.ui.ai.steps.unwrap_or(app.session.prefs().integrations.selected_settings().steps)}),
        ),
    };
    result.map(|_| {
        app.ui.ai.open = false;
    })
}

/// Reserve Ctrl+Enter before global shortcuts and the multiline editor see it.
pub(crate) fn keys(app: &mut PhotocraftApp, ctx: &egui::Context) -> bool {
    if !app.ui.ai.open
        || !app.ui.ai.available
        || app.ui.ai.model_settings_open
        || app.ui.ai.rect.is_none()
        || !app.framework.dialogs.is_empty()
        || app.discard.is_some()
    {
        return false;
    }
    let Some(doc) = app.session.active() else { return false };
    let id = doc.doc.id.0;
    if app.ui.ai.document != Some(id) {
        return false;
    }
    let focused = [app.ui.ai.prompt_widget, app.ui.ai.negative_widget].into_iter().flatten().any(|id| focus::is_focused(ctx, id));
    if focused && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter)) {
        app.ui.ai.submit = Some(id);
        return true;
    }
    false
}

pub fn show(app: &mut PhotocraftApp, ui: &mut egui::Ui, index: usize, canvas: Rect, image: Rect, selection: Option<Rect>) {
    show_with_backends(
        app,
        ui,
        index,
        canvas,
        image,
        selection,
        [photocraft_engine::ai_cmds::external_cutout_label(), photocraft_engine::ai_cmds::external_erase_label()],
    );
}

#[derive(craft::ui::contract::Component)]
#[component(container, unregistered)]
struct AiBarLayer {
    #[common]
    common: Common,
    #[container]
    props: ContainerProps,
    open: Bind<'static, bool>,
}

impl Component for AiBarLayer {
    const ROLE: Role = Role::GROUP;
    const STOPS: bool = false;
    type Style = PopoverStyle;
    type Output = egui::Response;

    fn style(_: &StyleCx<'_>, _: AiBarLayerStyleKey) -> Self::Style {
        Self::Style::default()
    }

    fn sense(&self) -> craft::behavior::Sense {
        craft::behavior::Sense::SURFACE
    }

    fn finish(self, cx: Cx<'_, Self>) -> Self::Output {
        cx.response.clone()
    }
}

impl Container for AiBarLayer {
    fn open(&mut self) -> Option<BindMut<'_, bool>> {
        Some(self.open.reborrow())
    }
}

fn bar_layer(at: egui::Pos2, canvas: Rect, centered: bool) -> AiBarLayer {
    let overlay = Overlay::floating().modeless().body_scroll(false).focus(FocusPolicy::NONE).dismiss(Dismiss::new().outside(Outside::Keep)).bounds(canvas);
    let overlay =
        if centered { overlay.place(Place::anchored(Anchor::Point(at), Side::Below, Align::Center).covering_anchor()) } else { overlay.placed_at(at) };
    let props = ContainerProps::new().mount(Mount::Layer(overlay)).pad(Pad::None).sizing(Sizing::Content);
    AiBarLayer { common: Common::new(), props, open: Bind::given(true) }.label(tl!("Contextual Task Bar")).id_salt("ai-bar-layer")
}

fn prompt_field(mut field: TextField<'_>, ui: &mut egui::Ui) -> egui::Response {
    // Measure the intrinsic width first; the footer determines the content-sized layer's width.
    let width = if ui.is_sizing_pass() || craft::ui::runtime::measure::active(ui.ctx()) {
        field.measure_in(ui, craft::behavior::Proposal::Ideal).x
    } else {
        ui.available_width()
    };
    // Keep allocation/IDs identical between measurement and the visible pass.
    let height = field.measure_in(ui, craft::behavior::Proposal::Width(width)).y;
    let (_, rect) = ui.allocate_space(vec2(width, height));
    field.show_at(ui, rect).response
}

fn show_offline(app: &mut PhotocraftApp, ui: &mut egui::Ui, index: usize, canvas: Rect, image: Rect, backends: [Option<String>; 2]) {
    let Some(st) = app.session.documents().get(index) else { return };
    let doc = st.doc.clone();
    let offline_mode = (!app.ui.ai.available).then(|| contextual_mode(&app.session, st));
    let has_history = crate::ai_prompt_info::has_history(app, &doc, st.revision);
    let [cutout_label, erase_label] = backends;
    let mode = if offline_mode == Some(EditMode::GenerativeFill) && erase_label.is_some() { EditMode::GenerativeFill } else { EditMode::PromptEdit };
    let external = if mode == EditMode::GenerativeFill { erase_label.as_deref() } else { cutout_label.as_deref() };
    let busy = app.session.job_on(doc.id).is_some() || app.session.jobs().iter().any(|job| job.command == photocraft_engine::ai_cmds::UNLOAD_MODELS_COMMAND);
    let mut quick = false;
    let at = bar_position(app, pos2(image.center().x, (image.bottom() + 10.0).min(canvas.bottom() - 40.0)));
    let area = bar_layer(at, canvas, !(app.ui.ai.bar_pinned && app.ui.ai.bar_at.is_some())).show(ui, |ui, _| {
        offline_bar_frame(ui.ctx()).show(ui, |ui| {
            quick = external_only_controls(app, ui, mode, external.unwrap_or(""), busy, has_history);
        });
    });
    record_bar_rect(app, area.output.rect);
    if quick && let Err(error) = quick_action(app, mode) {
        crate::notices::error(app, error);
    }
}

fn show_with_backends(
    app: &mut PhotocraftApp,
    ui: &mut egui::Ui,
    index: usize,
    canvas: Rect,
    image: Rect,
    selection: Option<Rect>,
    backends: [Option<String>; 2],
) {
    if app.dialog_open() || app.ui.view.hides_chrome() {
        app.ui.ai.rect = None;
        return;
    }
    let submitted = app.ui.ai.submit.take();
    let Some(st) = app.session.documents().get(index) else { return };
    let doc = st.doc.clone();
    let fresh_fill = photocraft_engine::ai_cmds::harmonize::immediate(&app.session);
    if fresh_fill && !app.framework.dialogs.is_empty() {
        app.session.note_action();
    }
    let [cutout_label, erase_label] = backends;
    if !app.ui.ai.available || supported_document(&doc).is_err() {
        show_offline(app, ui, index, canvas, image, [cutout_label, erase_label]);
        return;
    }
    let Some(st) = app.session.documents().get(index) else { return };
    let classified = contextual_mode(&app.session, st);
    if !app.framework.dialogs.is_empty() || supported_document(&doc).is_err() || canvas.width() < 180.0 || canvas.height() < 100.0 {
        app.ui.ai.rect = None;
        return;
    }
    sync(&mut app.ui.ai, &doc, classified);
    let mode = app.ui.ai.mode.unwrap_or(EditMode::PromptEdit);
    let harmonize = fresh_fill && mode == EditMode::GenerativeFill && !app.ui.ai.open;
    let anchor = if mode == EditMode::GenerativeFill { selection.unwrap_or(image) } else { image };
    // Scrollbar tracks must remain reachable beneath this foreground Area.
    let canvas = canvas.shrink2(vec2(20.0, 20.0));
    let repeat = regeneration(&app.session);
    let cfg = current_cfg(app);
    let quick_caption = if harmonize { tl!("Match Surrounding Colors") } else { quick_label(mode) };
    let external_label = if mode == EditMode::GenerativeFill { erase_label } else { cutout_label };
    let external_available = !harmonize && mode != EditMode::PromptGenerate && external_label.is_some();
    let local_enabled =
        if mode == EditMode::GenerativeFill { app.session.prefs().integrations.external_erase } else { app.session.prefs().integrations.external_cutout };
    let button_height = ui.spacing().interact_size.y.max(24.0);
    let height = if app.ui.ai.open { if cfg > 1.0 { 184.0 } else { 128.0 } } else { button_height + 16.0 };
    if canvas.height() < height + 16.0 {
        app.ui.ai.rect = None;
        return;
    }
    let y = (anchor.bottom() + 10.0).clamp(canvas.top() + 8.0, (canvas.bottom() - height - 8.0).max(canvas.top() + 8.0));
    let busy = app.session.job_on(doc.id).is_some() || app.session.jobs().iter().any(|job| job.command == photocraft_engine::ai_cmds::UNLOAD_MODELS_COMMAND);
    let ready = model_ready(app, app.session.prefs().integrations.comfyui_model);
    let tokens = crate::theme::Tokens::get(ui.ctx());
    let mut generate = false;
    let mut quick = false;
    let mut close = false;
    let mut reroll = false;
    let mut match_colors = false;
    let at = bar_position(app, pos2(anchor.center().x, y));
    let area = bar_layer(at, canvas, !(app.ui.ai.bar_pinned && app.ui.ai.bar_at.is_some())).show(ui, |ui, _| {
        egui::Frame::new()
            .fill(tokens.card)
            .stroke(Stroke::new(1.0, tokens.card_border))
            .corner_radius(tokens.radius_sm)
            .inner_margin(egui::Margin::symmetric(8, if app.ui.ai.open { 8 } else { 4 }))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if !app.ui.ai.open {
                    ui.add_enabled_ui(!busy, |ui| {
                        ui.horizontal(|ui| {
                            bar_handle(app, ui);
                            model_settings_button(app, ui);
                            upscale_button(app, ui);
                            model_selector(app, ui, doc.id.0, canvas.width() * 0.2);
                            cfg_controls(app, ui);
                            step_controls(app, ui);
                            if craft::ui::buttons::Button::new(label(mode)).tooltip(label(mode)).show(ui).clicked() {
                                app.ui.ai.open = true;
                                app.ui.ai.focus = true;
                            }
                            if mode != EditMode::PromptGenerate {
                                let clicked = ui
                                    .add_enabled_ui(mode == EditMode::PromptEdit || ready || harmonize || (external_available && local_enabled), |ui| {
                                        craft::ui::buttons::Button::new(quick_caption)
                                            .tooltip(if harmonize { tl!("Adjust colors with Poisson blending") } else { quick_caption })
                                            .show(ui)
                                            .response
                                    })
                                    .inner
                                    .clicked();
                                match_colors = clicked && harmonize;
                                quick = clicked && !harmonize;
                            }
                            if mode == EditMode::PromptEdit {
                                subject_controls(app, ui, external_label.as_deref());
                            } else if external_available && let Some(label) = &external_label {
                                external_toggle(app, ui, label, button_height, true);
                            }
                            if let Some((_, model)) = repeat {
                                ui.add_enabled_ui(model_ready(app, model), |ui| {
                                    reroll =
                                        crate::icons::button(ui, "rotate_cw", 24.0, false, &format!("{} · {}", tl!("Regenerate"), model.label())).clicked();
                                });
                            }
                            crate::ai_prompt_info::button(app, ui);
                            bar_menu(app, ui);
                        });
                    });
                    return;
                }
                let hint = match mode {
                    EditMode::PromptGenerate => tl!("Describe the image to generate"),
                    EditMode::PromptEdit => tl!("Describe changes to the whole image"),
                    EditMode::GenerativeFill => tl!("Describe changes, or leave blank to remove"),
                };
                ui.horizontal(|ui| {
                    if mode == EditMode::PromptEdit {
                        ui.add_enabled_ui(!busy, |ui| crate::ai_edit_ui::reference_controls(app, ui));
                    }
                    let field = TextField::new(tl!("Prompt"), Bind::bound(&mut app.ui.ai.prompt))
                        .id_salt(("ai-prompt", doc.id.0))
                        .placeholder(hint)
                        .lines(2)
                        .max_lines(3)
                        .wraps()
                        .limit(MAX_PROMPT_BYTES)
                        .sizing(Sizing::FillWidth)
                        .enabled(!busy);
                    let field = if app.ui.ai.focus { field.request_focus(FocusRequest::Take) } else { field };
                    app.ui.ai.prompt_widget = Some(prompt_field(field, ui).id);
                });
                if cfg > 1.0 {
                    let field = TextField::new(tl!("Negative prompt"), Bind::bound(&mut app.ui.ai.negative_prompt))
                        .id_salt(("ai-negative-prompt", doc.id.0))
                        .placeholder(tl!("Negative prompt"))
                        .wraps()
                        .max_lines(3)
                        .limit(MAX_PROMPT_BYTES)
                        .sizing(Sizing::FillWidth)
                        .enabled(!busy);
                    let response = prompt_field(field, ui);
                    app.ui.ai.negative_widget = Some(response.id);
                } else {
                    app.ui.ai.negative_widget = None;
                }
                let valid = mode == EditMode::GenerativeFill || !app.ui.ai.prompt.trim().is_empty();
                let can_generate = !busy && ready && valid && app.ui.ai.prompt.len() <= MAX_PROMPT_BYTES && app.ui.ai.negative_prompt.len() <= MAX_PROMPT_BYTES;
                generate = submitted == Some(doc.id.0) && can_generate;
                ui.horizontal(|ui| {
                    bar_handle(app, ui);
                    ui.add_enabled_ui(!busy, |ui| {
                        model_settings_button(app, ui);
                        upscale_button(app, ui);
                    });
                    ui.add_enabled_ui(!busy, |ui| model_selector(app, ui, doc.id.0, canvas.width() * 0.2));
                    ui.add_enabled_ui(!busy, |ui| cfg_controls(app, ui));
                    ui.add_enabled_ui(!busy, |ui| step_controls(app, ui));
                    ui.add_enabled_ui(!busy, |ui| translation_controls(app, ui, doc.id.0));
                    if let Some((_, model)) = repeat {
                        ui.add_enabled_ui(!busy && model_ready(app, model), |ui| {
                            reroll = crate::icons::button(ui, "rotate_cw", 24.0, false, &format!("{} · {}", tl!("Regenerate"), model.label())).clicked();
                        });
                    }
                    close = craft::ui::buttons::Button::new(tl!("Cancel")).enabled(!busy).show(ui).clicked();
                    generate |= craft::ui::buttons::Button::new(tl!("Generate")).enabled(can_generate).show(ui).clicked();
                    crate::ai_prompt_info::button(app, ui);
                    bar_menu(app, ui);
                });
            });
    });
    let r = area.output.rect;
    record_bar_rect(app, r);
    // Layer measurement can discard the pass that first requested focus.
    if !ui.ctx().will_discard() && app.ui.ai.prompt_widget.is_some_and(|id| focus::is_focused(ui.ctx(), id)) {
        app.ui.ai.focus = false;
    }
    if close {
        app.ui.ai.open = false;
    }
    if match_colors && !close {
        let _ = crate::menus::invoke(app, ui.ctx(), photocraft_engine::ai_cmds::harmonize::COMMAND, json!({}));
        return;
    }
    if quick {
        let _ = quick_action(app, mode);
    }
    if reroll && !close {
        if app.run(photocraft_engine::ai_cmds::REGENERATE_COMMAND, json!({})).is_ok() {
            app.ui.ai.open = false;
        }
        return;
    }
    if generate && !close {
        let params = json!({"prompt":app.ui.ai.prompt,"name":label(mode),"cfg":current_cfg(app),"negativePrompt":app.ui.ai.negative_prompt,"steps":app.ui.ai.steps.unwrap_or(app.session.prefs().integrations.selected_settings().steps)});
        if app.run(mode.command(), params).is_ok() {
            app.ui.ai.open = false;
        }
    }
    if fresh_fill && !generate && !quick && !reroll {
        let acted = ui.input(|i| {
            i.pointer.any_click()
                || i.events.iter().any(|event| {
                    matches!(event, egui::Event::Key { pressed: true, .. } | egui::Event::MouseWheel { .. } | egui::Event::Zoom(_) | egui::Event::Text(_))
                })
        });
        if acted {
            app.session.note_action();
        }
    }
}

#[cfg(test)]
mod tests {
    use craft::settings::{Location, OpenOptions, SettingsFiles, SettingsStore};
    use photocraft_engine::prefs::SavedPrefsExt;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct SavedSettings {
        files: craft::settings::testing::MemoryFiles,
        writes: AtomicUsize,
    }

    impl SettingsFiles for SavedSettings {
        fn read_bytes(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
            self.files.read_bytes(path)
        }
        fn write(&self, path: &Path, text: &str) -> io::Result<()> {
            self.files.write(path, text)?;
            self.writes.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        fn move_aside(&self, path: &Path) -> io::Result<PathBuf> {
            self.files.move_aside(path)
        }
        fn write_backup(&self, path: &Path, text: &str) -> io::Result<()> {
            self.files.write_backup(path, text)
        }
        fn check_writable(&self, path: &Path) -> io::Result<()> {
            self.files.check_writable(path)
        }
    }

    impl SavedSettings {
        fn services(self: &Arc<Self>) -> Services {
            let options = OpenOptions::new(Location::Dir("/memory/ai".into())).files(self.clone());
            Services { settings: Some(SettingsStore::open_with(options)), ..Default::default() }
        }

        fn restore(&self) -> Session {
            let mut session = Session::new();
            let text = self.files.text(Path::new("/memory/ai/config.toml")).expect("preferences written");
            session.set_saved_prefs(toml::from_str(&text).expect("saved preferences"));
            session
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn pin_uses_current_bar_when_probe_clears_old_rect_and_anchor_moves() {
        use egui_kittest::{Harness, kittest::Queryable};
        let mut app = PhotocraftApp::new(Session::new(), Services::default());
        app.run("file.new", json!({"width":20,"height":20,"background":"white"})).unwrap();
        let image = Rect::from_min_size(pos2(100.0, 100.0), vec2(400.0, 300.0));
        let mut h = Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
            |ui, (app, image)| {
                app.ui.ai.rect = None;
                let canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
                show_with_backends(app, ui, 0, canvas, *image, None, [None, None]);
            },
            (app, image),
        );
        PhotocraftApp::setup_context(&h.ctx, crate::theme::AppTheme::pro());
        h.run_steps(4);
        h.get_by_label("More options").click();
        h.run();
        h.get_by_label("Pin bar position").click();
        h.run();
        let before = h.state().0.ui.ai.rect.unwrap();
        assert!(h.state().0.ui.ai.bar_at.is_some());
        h.state_mut().1 = h.state().1.translate(vec2(80.0, -100.0));
        h.run_steps(3);
        let after = h.state().0.ui.ai.rect.unwrap();
        assert!((before[0] - after[0]).abs() < 0.1 && (before[1] - after[1]).abs() < 0.1, "{before:?} {after:?}");
    }

    #[test]
    fn open_fill_toolbar_keeps_translation_and_actions_on_one_baseline() {
        use egui_kittest::{Harness, kittest::Queryable};
        for (width, cfg, light) in [(800.0, 1.0, false), (1100.0, 1.0, false), (1100.0, 2.0, false), (1100.0, 1.0, true)] {
            let mut app = PhotocraftApp::new(Session::new(), Services::default());
            app.run("file.new", json!({"width":800,"height":500,"background":"white"})).unwrap();
            app.run("edit.fill", json!({"contents":"gray"})).unwrap();
            app.run("select.rect", json!({"x":200,"y":100,"width":300,"height":200})).unwrap();
            app.session.edit_prefs(|p| p.integrations.comfyui_model = if cfg > 1.0 { ComfyUiModel::QwenImage21 } else { ComfyUiModel::TurboInt8 });
            app.ui.ai.available = true;
            app.ui.ai.available_models = ComfyUiModel::ALL.to_vec();
            app.ui.ai.custom_models = vec!["anime-fusal-turbo-e6-preview.safetensors".into()];
            app.ui.ai.translation_models = vec![ComfyUiTranslationModel::HyMt18Heretic, ComfyUiTranslationModel::HyMt7Abliterated];
            open(&mut app).unwrap();
            app.ui.ai.cfg = Some(cfg);
            if cfg > 1.0 {
                app.ui.ai.prompt = "Keep the original composition and refine the line art and colors. ".repeat(6);
                app.ui.ai.negative_prompt = "blur, noise, artifacts, changed composition, extra details. ".repeat(5);
            }
            let mut h = Harness::builder().with_size(vec2(width, 720.0)).build_ui_state(
                move |ui, app| {
                    if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                        return;
                    }
                    let canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 720.0));
                    let image = Rect::from_min_size(pos2(60.0, 60.0), vec2(width - 120.0, 400.0));
                    show_with_backends(app, ui, 0, canvas, image, Some(image), [Some("PS".into()), Some("W".into())]);
                },
                app,
            );
            let theme = if light { crate::theme::AppTheme::light_row()[0].clone() } else { crate::theme::AppTheme::pro() };
            let ctx = h.ctx.clone();
            PhotocraftApp::setup_context(&ctx, theme.clone());
            h.state_mut().set_theme(&ctx, theme);
            h.state_mut().framework_before_input(&ctx);
            h.run_steps(6);
            let anchor = h.get_by_label("AI model settings").rect();
            let reset = format!("{} ({})", tl!("Reset steps to model default"), h.state().session.prefs().integrations.selected_settings().steps);
            let mut previous = anchor;
            for name in [
                "Model",
                "CFG",
                "Sampling steps",
                reset.as_str(),
                "Translate prompt to English",
                "Prompt translation model",
                "Cancel",
                "Generate",
                "Prompt information",
                "More options",
            ] {
                let r = h.get_by_label(name).rect();
                assert!((r.center().y - anchor.center().y).abs() < 0.5, "width {width}: {name}: {r:?}, anchor {anchor:?}");
                if name != "Sampling steps" {
                    assert!(r.left() >= previous.right() - 0.5, "overlap at {name}: {previous:?} {r:?}");
                }
                previous = r;
            }
            let bar = h.state().ui.ai.rect.unwrap();
            assert!(
                previous.right() <= bar[2],
                "the menu stays inside the bar: width={width}, cfg={cfg}, light={light}, bar={bar:?}, menu={previous:?}, prompt={:?}",
                h.get_by_label("Prompt").rect()
            );
            assert!(bar[2] <= width, "the bar stays inside the viewport: {bar:?}");
            assert!(previous.bottom() <= bar[3] && bar[3] <= 720.0, "the footer stays inside the bar and viewport: {bar:?} {previous:?}");
            let prompt = h.get_by_label("Prompt").rect();
            assert!((prompt.right() - previous.right()).abs() < 1.0, "the prompt fills the toolbar width: {prompt:?}, menu {previous:?}");
            if cfg > 1.0 {
                let negative = h.get_by_label("Negative prompt").rect();
                assert!(
                    (negative.right() - prompt.right()).abs() < 1.0 && (negative.left() - prompt.left()).abs() < 1.0,
                    "both prompt fields fill the same width: {negative:?} {prompt:?}"
                );
            }
            assert!(((prompt.left() - bar[0]) - (bar[2] - previous.right())).abs() < 1.0, "both sides keep the same padding: {bar:?}");
            let gap = h.get_by_label("CFG").rect().left() - h.get_by_label("Model").rect().right();
            let action_gap = h.get_by_label("Cancel").rect().left() - h.get_by_label("Prompt translation model").rect().right();
            assert!((action_gap - gap).abs() < 1.0, "the actions use normal control spacing: {action_gap} vs {gap}");
            if let Some(root) = std::env::var_os("PHOTOCRAFT_AI_BAR_SCREENSHOT") {
                let mode = if light { "light" } else { "dark" };
                h.render().unwrap().save(std::path::Path::new(&root).with_file_name(format!("ai-fill-{mode}-{width}-cfg{cfg}.png"))).unwrap();
            }
        }
    }

    #[test]
    fn builtin_bar_is_visible_and_position_menu_has_no_hide_action() {
        use egui_kittest::{Harness, kittest::Queryable};
        for (name, theme) in [("dark", crate::theme::AppTheme::pro()), ("light", crate::theme::AppTheme::light_row()[0].clone())] {
            let mut app = PhotocraftApp::new(Session::new(), Services::default());
            app.run("file.new", json!({"width":20,"height":20,"background":"white"})).unwrap();
            let mut h = Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
                |ui, app| {
                    let canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
                    let image = Rect::from_min_size(pos2(100.0, 100.0), vec2(400.0, 300.0));
                    show_with_backends(app, ui, 0, canvas, image, None, [None, None]);
                },
                app,
            );
            PhotocraftApp::setup_context(&h.ctx, theme);
            h.run_steps(4);
            assert!(h.state().ui.ai.rect.is_some());
            assert!(h.query_by_label("Remove Background").is_some());
            assert!(h.query_by_label("Select Subject").is_some());
            if let Some(root) = std::env::var_os("PHOTOCRAFT_AI_BAR_SCREENSHOT") {
                h.render().unwrap().save(std::path::Path::new(&root).with_file_name(format!("ai-bar-{name}.png"))).unwrap();
            }
            h.get_by_label("More options").click();
            h.run();
            assert!(h.query_by_label("Hide bar").is_none());
            assert!(h.query_by_label("window.panel.properties").is_none());
            h.get_by_label("Pin bar position").click();
            h.run();
            assert!(h.state().ui.ai.bar_pinned);
            h.get_by_label("More options").click();
            h.run();
            h.get_by_label("Reset bar position").click();
            h.run();
            assert!(!h.state().ui.ai.bar_pinned);
        }
    }

    #[test]
    fn background_backend_defaults_to_available_models_and_respects_choice() {
        let mut app = PhotocraftApp::new(Session::new(), Services::default());
        assert_eq!(cutout_backend(&app, false), "builtin");
        assert_eq!(cutout_backend(&app, true), "external");
        app.ui.ai.available = true;
        assert_eq!(cutout_backend(&app, true), "qwen");
        app.ui.ai.cutout_backend = Some("builtin".into());
        assert_eq!(cutout_backend(&app, true), "builtin");
        app.ui.ai.cutout_backend = Some("external".into());
        assert_eq!(cutout_backend(&app, true), "external");
        assert_eq!(cutout_backend(&app, false), "qwen");
    }

    #[test]
    fn comfy_port_updates_preserve_host_path_and_default_and_reject_invalid_ports() {
        assert_eq!(endpoint_port("http://127.0.0.1:8188"), 8188);
        assert_eq!(with_endpoint_port("http://127.0.0.1:8188", 8188).unwrap(), "http://127.0.0.1:8188");
        assert_eq!(with_endpoint_port("http://localhost:8188/comfy/", 8190).unwrap(), "http://localhost:8190/comfy/");
        assert_eq!(with_endpoint_port("https://[::1]:8188/", 8190).unwrap(), "https://[::1]:8190/");
        assert!(with_endpoint_port("http://127.0.0.1:8188", 0).is_err());
        assert!(with_endpoint_port("http://127.0.0.1:8188", 65536).is_err());
    }
    #[test]
    fn prompt_translation_preferences_persist_and_detection_survives_document_reset() {
        use super::*;
        use photocraft_engine::Session;
        let saved = Arc::new(SavedSettings::default());
        let mut app = PhotocraftApp::new(Session::new(), saved.services());
        set_translation_pref(&mut app, "integrations.comfyuiTranslatePrompt", json!(true)).unwrap();
        set_translation_pref(&mut app, "integrations.comfyuiTranslationModel", json!(ComfyUiTranslationModel::HyMt7Abliterated.name())).unwrap();
        let restored = saved.restore();
        assert!(restored.prefs().integrations.comfyui_translate_prompt);
        assert_eq!(restored.prefs().integrations.comfyui_translation_model, ComfyUiTranslationModel::HyMt7Abliterated);
        app.ui.ai.translation_models = ComfyUiTranslationModel::ALL.to_vec();
        clear_document(&mut app.ui.ai);
        assert_eq!(app.ui.ai.translation_models, ComfyUiTranslationModel::ALL);
        assert!(app.session.prefs().integrations.comfyui_translate_prompt);
    }
    use super::*;

    #[test]
    fn pinned_bar_consumes_its_background_click_without_painting_the_document() {
        use egui_kittest::{Harness, kittest::Queryable};
        let mut h = Harness::builder().with_size(vec2(1200.0, 900.0)).build_eframe(|cc| {
            PhotocraftApp::setup_context(&cc.egui_ctx, crate::theme::AppTheme::pro());
            let mut app = PhotocraftApp::with_context(cc.egui_ctx.clone(), Session::new(), Services::default());
            app.run("file.new", json!({"width":800,"height":500,"background":"white"})).unwrap();
            app.ui.tool = crate::state::Tool::Brush;
            app.ui.ai.bar_pinned = true;
            app.session.ai_backend = Some(Arc::new(FakeAvailability(std::sync::atomic::AtomicBool::new(true))));
            app.ui.ai.bar_at = Some([200.0, 300.0]);
            app
        });
        h.run_steps(6);
        let before = h.state().session.active().unwrap().revision;
        let rect = h.state().ui.ai.rect.unwrap();
        let click = |h: &mut egui_kittest::Harness<'_, Box<PhotocraftApp>>, at| {
            h.event(egui::Event::PointerMoved(at));
            h.run_steps(2);
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
                h.run_steps(1);
            }
        };
        click(&mut h, pos2(rect[0] + 3.0, rect[1] + 3.0));
        h.run_steps(3);
        assert_eq!(h.state().session.active().unwrap().revision, before, "the floating surface takes its own press");
        h.query_all_by_label("Move bar")
            .find(|n| Rect::from_min_max(pos2(rect[0], rect[1]), pos2(rect[2], rect[3])).contains(n.rect().center()))
            .expect("AI bar handle")
            .click();
        h.run_steps(2);
        h.key_press(egui::Key::ArrowRight);
        h.run_steps(2);
        assert!(h.state().ui.ai.bar_at.unwrap()[0] > rect[0], "the focused grip moves by keyboard");
        assert_eq!(h.state().session.active().unwrap().revision, before);
        let at = h.state().last_canvas_rect.center() + vec2(0.0, 100.0);
        click(&mut h, at);
        h.run_steps(3);
        assert!(h.state().session.active().unwrap().revision > before, "a press outside the bar still paints");
    }
    use crate::Services;
    use photocraft_engine::Session;

    #[test]
    fn model_selectors_unload_once_on_change_but_not_on_toggle_or_reselection() {
        struct Recorder(Arc<Mutex<usize>>);
        impl photocraft_engine::ai_cmds::AiBackend for Recorder {
            fn unload_models(&self, _: &str, _: &photocraft_engine::jobs::JobCtx) -> photocraft_engine::Result<()> {
                *self.0.lock().unwrap() += 1;
                Ok(())
            }
            fn generate(
                &self,
                _: &photocraft_engine::ai_cmds::AiRequest,
                _: &photocraft_engine::jobs::JobCtx,
            ) -> photocraft_engine::Result<photocraft_raster::Rgba8Image> {
                Err(photocraft_engine::EngineError::Other("unused".into()))
            }
        }
        let calls = Arc::new(Mutex::new(0));
        let mut session = Session::new();
        session.ai_backend = Some(Arc::new(Recorder(calls.clone())));
        session.edit_prefs(|prefs| prefs.integrations.comfyui_custom_models = "first.safetensors\nsecond.safetensors".into());
        let mut app = PhotocraftApp::new(session, Services::default());
        select_model(&mut app, ComfyUiModel::QwenImage21).unwrap();
        select_model(&mut app, ComfyUiModel::TurboInt8).unwrap();
        select_model(&mut app, ComfyUiModel::TurboInt8).unwrap();
        select_custom_model(&mut app, "first.safetensors").unwrap();
        select_custom_model(&mut app, "second.safetensors").unwrap();
        select_custom_model(&mut app, "second.safetensors").unwrap();
        set_translation_pref(&mut app, "integrations.comfyuiTranslationModel", json!(ComfyUiTranslationModel::HyMt7Abliterated.name())).unwrap();
        set_translation_pref(&mut app, "integrations.comfyuiTranslatePrompt", json!(true)).unwrap();
        assert_eq!(*calls.lock().unwrap(), 4);
        assert!(app.session.execute(photocraft_engine::ai_cmds::UNLOAD_MODELS_COMMAND, json!({"unexpected":true})).is_err());
    }

    #[test]
    fn model_settings_save_profiles_encoders_and_preserve_negative_draft_on_cfg_change() {
        let saved = Arc::new(SavedSettings::default());
        let mut app = PhotocraftApp::new(Session::new(), saved.services());
        open_model_settings(&mut app);
        app.ui.ai.model_settings_text = "mine.safetensors".into();
        app.ui.ai.model_settings_encoders = "te.safetensors".into();
        app.ui
            .ai
            .model_settings_configs
            .insert("mine.safetensors".into(), ModelSettings { text_encoder: Some("te.safetensors".into()), cfg: 3.5, steps: 17, turbo: true });
        save_model_settings(&mut app).unwrap();
        select_custom_model(&mut app, "mine.safetensors").unwrap();
        assert_eq!(current_cfg(&app), 3.5);
        app.ui.ai.negative_prompt = "blur".into();
        app.ui.ai.cfg = Some(1.0);
        assert_eq!(current_cfg(&app), 1.0);
        assert_eq!(app.ui.ai.negative_prompt, "blur");
        let restored = saved.restore();
        assert_eq!(restored.prefs().integrations.selected_settings().steps, 17);
        assert_eq!(restored.prefs().integrations.selected_settings().text_encoder.as_deref(), Some("te.safetensors"));
        select_model(&mut app, ComfyUiModel::TurboInt8).unwrap();
        app.ui.ai.cfg = Some(4.0);
        assert_eq!(current_cfg(&app), 1.0);
    }

    #[test]
    fn custom_model_selection_persists_and_counts_individual_files() {
        let saved = Arc::new(SavedSettings::default());
        let mut app = PhotocraftApp::new(Session::new(), saved.services());
        set_translation_pref(&mut app, "integrations.comfyuiCustomModels", json!("first.safetensors\nsecond.safetensors")).unwrap();
        select_custom_model(&mut app, "second.safetensors").unwrap();
        app.ui.ai.available = true;
        app.ui.ai.available_models = vec![ComfyUiModel::Custom];
        app.ui.ai.custom_models = vec!["first.safetensors".into(), "second.safetensors".into()];
        assert_eq!(model_count(&app), 2);
        assert!(model_ready(&app, ComfyUiModel::Custom));
        let reopened = saved.restore();
        assert_eq!(reopened.prefs().integrations.comfyui_custom_model, "second.safetensors");
        assert_eq!(reopened.prefs().integrations.comfyui_model, ComfyUiModel::Custom);
        app.ui.ai.custom_models.pop();
        assert_eq!(model_count(&app), 1);
        assert!(!model_ready(&app, ComfyUiModel::Custom));
        clear_document(&mut app.ui.ai);
        assert_eq!(app.ui.ai.custom_models, ["first.safetensors"]);
    }

    #[test]
    fn model_choice_is_written_immediately_and_restored_in_a_new_session() {
        let saved = Arc::new(SavedSettings::default());
        let mut app = PhotocraftApp::new(Session::new(), saved.services());
        app.run("file.new", json!({"width":32,"height":32})).unwrap();
        let revision = app.session.active().unwrap().revision;
        select_model(&mut app, ComfyUiModel::TurboInt8).unwrap();
        assert_eq!(app.session.active().unwrap().revision, revision);
        let mut reopened = saved.restore();
        assert_eq!(reopened.prefs().integrations.comfyui_model, ComfyUiModel::TurboInt8);
        let mut older = Session::new();
        older.load_prefs_json(r#"{"integrations":{"comfyuiUrl":"http://127.0.0.1:8188"}}"#).unwrap();
        assert_eq!(older.prefs().integrations.comfyui_model, ComfyUiModel::QwenImage21);
        assert!(reopened.execute("prefs.set", json!({"path":"integrations.comfyuiModel","value":"arbitrary.safetensors"})).is_err());
        app.ui.ai.available = true;
        app.ui.ai.available_models = vec![ComfyUiModel::TurboInt8];
        clear_document(&mut app.ui.ai);
        assert!(model_ready(&app, ComfyUiModel::TurboInt8));
        assert!(!model_ready(&app, ComfyUiModel::QwenImage21));
    }

    struct CaptureGenerate(Arc<Mutex<Vec<bool>>>);
    impl AiBackend for CaptureGenerate {
        fn generate(
            &self,
            request: &photocraft_engine::ai_cmds::AiRequest,
            _: &photocraft_engine::jobs::JobCtx,
        ) -> photocraft_engine::Result<photocraft_raster::Rgba8Image> {
            self.0.lock().unwrap().push(request.removal);
            let mut image = request.image.clone();
            for pixel in image.pixels.as_chunks_mut::<4>().0.iter_mut() {
                pixel[3] = 255;
            }
            Ok(image)
        }
    }

    struct ModelAvailability {
        models: Mutex<Vec<ComfyUiModel>>,
        requests: Mutex<Vec<ComfyUiModel>>,
    }
    impl AiBackend for ModelAvailability {
        fn available_models(&self, _: &str) -> photocraft_engine::Result<Vec<ComfyUiModel>> {
            Ok(self.models.lock().unwrap().clone())
        }
        fn generate(
            &self,
            request: &photocraft_engine::ai_cmds::AiRequest,
            _: &photocraft_engine::jobs::JobCtx,
        ) -> photocraft_engine::Result<photocraft_raster::Rgba8Image> {
            self.requests.lock().unwrap().push(request.model);
            let mut image = request.image.clone();
            for pixel in image.pixels.as_chunks_mut::<4>().0.iter_mut() {
                pixel[3] = 255;
            }
            Ok(image)
        }
    }

    #[test]
    fn single_detected_model_overrides_saved_choice_and_no_models_hides_bar() {
        for single in ComfyUiModel::ALL {
            let other = ComfyUiModel::ALL.into_iter().find(|model| *model != single).unwrap();
            let backend = Arc::new(ModelAvailability { models: Mutex::new(vec![single]), requests: Mutex::new(Vec::new()) });
            let saved = Arc::new(SavedSettings::default());
            let mut session = Session::new();
            session.ai_backend = Some(backend.clone());
            let mut app = PhotocraftApp::new(session, saved.services());
            app.session.edit_prefs(|prefs| prefs.integrations.comfyui_model = other);
            app.run("file.new", json!({"width":20,"height":20})).unwrap();
            let revision = app.session.active().unwrap().revision;
            let ctx = egui::Context::default();
            poll_service(&mut app, &ctx);
            finish_probe(&mut app, &ctx);
            assert!(app.ui.ai.available);
            assert_eq!(app.ui.ai.available_models, vec![single]);
            assert_eq!(app.session.prefs().integrations.comfyui_model, single);
            assert_eq!(app.session.active().unwrap().revision, revision);
            let reopened = saved.restore();
            assert_eq!(reopened.prefs().integrations.comfyui_model, single);
            app.ai_probe.next_check = 0.0;
            poll_service(&mut app, &ctx);
            finish_probe(&mut app, &ctx);
            assert_eq!(saved.writes.load(Ordering::Relaxed), 1); // Repeated probes do not rewrite preferences.
            app.run("edit.promptGenerate", json!({"prompt":"blue circle"})).unwrap();
            app.run("select.rect", json!({"x":2,"y":2,"width":4,"height":4})).unwrap();
            app.run("edit.generativeFill", json!({"prompt":""})).unwrap();
            assert_eq!(*backend.requests.lock().unwrap(), vec![single, single]);

            select_model(&mut app, other).unwrap();
            *backend.models.lock().unwrap() = ComfyUiModel::ALL.to_vec();
            app.ai_probe.next_check = 0.0;
            poll_service(&mut app, &ctx);
            finish_probe(&mut app, &ctx);
            assert_eq!(app.ui.ai.available_models.len(), ComfyUiModel::ALL.len());
            assert_eq!(app.session.prefs().integrations.comfyui_model, other);
            assert_eq!(saved.writes.load(Ordering::Relaxed), 2);

            backend.models.lock().unwrap().clear();
            app.ui.ai.open = true;
            app.ui.ai.rect = Some([0.0, 0.0, 400.0, 100.0]);
            app.ai_probe.next_check = 0.0;
            poll_service(&mut app, &ctx);
            finish_probe(&mut app, &ctx);
            assert!(!app.ui.ai.available);
            assert!(!app.ui.ai.open);
            assert!(app.ui.ai.rect.is_none());
            assert_eq!(app.session.prefs().integrations.comfyui_model, other);
        }
    }

    #[test]
    fn one_click_actions_use_background_preset_and_blank_fill_without_changing_drafts() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut session = Session::new();
        session.ai_backend = Some(Arc::new(CaptureGenerate(calls.clone())));
        let mut app = PhotocraftApp::new(session, Services::default());
        app.run("file.new", json!({"width":20,"height":20})).unwrap();
        app.ui.ai.available = true;
        app.ui.ai.prompt = "saved draft".into();
        quick_action(&mut app, EditMode::PromptEdit).unwrap();
        assert_eq!(app.session.journal.last().unwrap().0, photocraft_engine::ai_cmds::REMOVE_BACKGROUND_COMMAND);
        assert!(app.session.active().unwrap().doc.layers.first().unwrap().visible);
        assert!(app.session.active().unwrap().doc.layers.first().unwrap().mask.is_some());
        assert_eq!(app.ui.ai.prompt, "saved draft");
        app.run("select.rect", json!({"x":2,"y":2,"width":5,"height":5})).unwrap();
        let old_visible: Vec<_> = app.session.active().unwrap().doc.layers.iter().map(|l| l.visible).collect();
        quick_action(&mut app, EditMode::GenerativeFill).unwrap();
        assert_eq!(app.session.journal.last().unwrap().0, "edit.generativeFill");
        assert_eq!(*calls.lock().unwrap(), vec![false, true]);
        assert_eq!(app.ui.ai.prompt, "saved draft");
        assert_eq!(app.session.active().unwrap().doc.layers.iter().take(old_visible.len()).map(|l| l.visible).collect::<Vec<_>>(), old_visible);
    }

    #[test]
    fn local_remove_is_available_and_remembers_w_without_comfyui() {
        use egui_kittest::{
            Harness,
            kittest::{NodeT, Queryable},
        };
        let mut app = PhotocraftApp::new(Session::new(), Services::default());
        app.run("file.new", json!({"width":20,"height":20})).unwrap();
        app.run("select.rect", json!({"x":2,"y":2,"width":4,"height":4})).unwrap();
        assert!(!app.ui.ai.available);
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 600.0)).build_ui_state(
            |ui, app| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                let canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
                let image = Rect::from_min_size(pos2(100.0, 100.0), vec2(400.0, 300.0));
                show_with_backends(app, ui, 0, canvas, image, None, [Some("PS".into()), Some("W".into())]);
            },
            app,
        );
        PhotocraftApp::setup_context(&h.ctx, crate::theme::AppTheme::pro());
        h.run();
        let [left, top, right, bottom] = h.state().ui.ai.rect.unwrap();
        assert!(((left + right) * 0.5 - 300.0).abs() < 2.0);
        assert!((right - left) < 400.0 && bottom - top >= 40.0);
        let card = crate::theme::Tokens::get(&h.ctx).card;
        assert!(h.output().shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.fill == card && rect.rect.contains(pos2((left + right) * 0.5, (top + bottom) * 0.5)))
        ));
        if let Some(path) = std::env::var_os("PHOTOCRAFT_OFFLINE_BAR_SCREENSHOT") {
            h.render().unwrap().save(path).unwrap();
        }
        assert!(h.get_by_label("Remove").accesskit_node().is_disabled());
        assert!(h.query_by_label("Remove Background").is_none());
        h.get_by_label("W").click();
        h.run();
        assert!(h.state().session.prefs().integrations.external_erase);
        assert!(!h.get_by_label("Remove").accesskit_node().is_disabled());
        let mut restored = Session::new();
        restored.load_prefs_json(&h.state().session.prefs_to_json()).unwrap();
        assert!(restored.prefs().integrations.external_erase);
        assert!(!restored.prefs().integrations.external_cutout);
    }

    #[test]
    fn upscale_reset_restores_defaults_and_save_persists_them() {
        use egui_kittest::{Harness, kittest::Queryable};
        let saved = Arc::new(SavedSettings::default());
        let mut session = Session::new();
        session.edit_prefs(|prefs| {
            prefs.integrations.upscale.model = "custom".into();
            prefs.integrations.upscale.profiles.insert("custom".into(), photocraft_engine::upscale::Settings { tile: 256, ..Default::default() });
        });
        let mut app = PhotocraftApp::new(session, saved.services());
        open_model_settings(&mut app);
        app.ui.ai.model_settings_upscale_tab = true;
        let mut h = Harness::builder().with_size(vec2(1000.0, 700.0)).build_ui_state(|ui, app| model_settings_window(app, ui.ctx()), app);
        PhotocraftApp::setup_context(&h.ctx, crate::theme::AppTheme::pro());
        h.run();
        h.get_by_label("Reset to defaults").click();
        h.run();
        assert_eq!(h.state().ui.ai.upscale_settings, photocraft_engine::upscale::Preferences::default());
        h.get_by_label("Save").click();
        h.run();
        let restored = saved.restore();
        assert_eq!(restored.prefs().integrations.upscale, photocraft_engine::upscale::Preferences::default());
    }

    #[test]
    fn ctrl_enter_submits_only_the_focused_prompt_and_uses_button_validation() {
        use egui_kittest::Harness;
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut session = Session::new();
        session.ai_backend = Some(Arc::new(CaptureGenerate(calls.clone())));
        let mut app = PhotocraftApp::new(session, Services::default());
        app.run("file.new", json!({"width":20,"height":20})).unwrap();
        app.ui.ai.available = true;
        open(&mut app).unwrap();
        set_prompt(&mut app, "make the sky blue".into()).unwrap();
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 600.0)).build_ui_state(
            |ui, app| {
                if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    return;
                }
                crate::shortcuts::handle(app, ui.ctx());
                let canvas = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
                let image = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(400.0, 300.0));
                show(app, ui, 0, canvas, image, None);
            },
            app,
        );
        PhotocraftApp::setup_context(&h.ctx, crate::theme::AppTheme::pro());
        crate::test_fonts::korean(&h.ctx);
        h.run_steps(4);
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
        assert!(h.state().ui.ai.prompt.contains('\n'));
        assert!(calls.lock().unwrap().is_empty());
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Enter);
        h.run_steps(4);
        assert_eq!(*calls.lock().unwrap(), vec![false]);
        assert_eq!(h.state().session.active().unwrap().doc.layers.len(), 2);
        open(h.state_mut()).unwrap();
        set_prompt(h.state_mut(), "".into()).unwrap();
        h.run_steps(4);
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Enter);
        h.run_steps(4);
        assert_eq!(calls.lock().unwrap().len(), 1); // Empty whole-image prompt is disabled.
        h.state_mut().run("select.rect", json!({"x":2,"y":2,"width":5,"height":5})).unwrap();
        open(h.state_mut()).unwrap();
        h.run_steps(4);
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Enter);
        h.run_steps(4);
        assert_eq!(*calls.lock().unwrap(), vec![false, true]); // Empty fill still removes.
        assert_eq!(h.state().session.active().unwrap().doc.layers.len(), 3);
        open(h.state_mut()).unwrap();
        h.run_steps(4);
        use egui_kittest::kittest::Queryable;
        h.get_by_label("Sampling steps").click();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Enter);
        h.run_steps(4);
        assert_eq!(calls.lock().unwrap().len(), 2);
    }

    struct FakeAvailability(std::sync::atomic::AtomicBool);
    impl AiBackend for FakeAvailability {
        fn check_available(&self, _: &str) -> photocraft_engine::Result<()> {
            if self.0.load(std::sync::atomic::Ordering::Relaxed) { Ok(()) } else { Err(photocraft_engine::EngineError::Other("missing model".into())) }
        }
        fn generate(
            &self,
            _: &photocraft_engine::ai_cmds::AiRequest,
            _: &photocraft_engine::jobs::JobCtx,
        ) -> photocraft_engine::Result<photocraft_raster::Rgba8Image> {
            panic!("availability must not generate")
        }
    }

    fn finish_probe(app: &mut PhotocraftApp, ctx: &egui::Context) {
        for _ in 0..200 {
            poll_service(app, ctx);
            if !app.ui.ai.checking {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("availability check did not finish");
    }

    #[test]
    fn readiness_survives_document_changes_and_falls_back_to_builtin_bar_on_failure() {
        let backend = Arc::new(FakeAvailability(std::sync::atomic::AtomicBool::new(true)));
        let mut session = Session::new();
        session.ai_backend = Some(backend.clone());
        let mut app = PhotocraftApp::new(session, Services::default());
        let ctx = egui::Context::default();
        poll_service(&mut app, &ctx);
        assert!(!app.ui.ai.available);
        assert!(app.ui.ai.checking);
        finish_probe(&mut app, &ctx);
        assert!(app.ui.ai.available);
        clear_document(&mut app.ui.ai);
        assert!(app.ui.ai.available);
        app.run("file.new", json!({"width":20,"height":20})).unwrap();
        open(&mut app).unwrap();
        assert!(app.ui.ai.available);
        app.run("file.new", json!({"width":30,"height":30})).unwrap();
        open(&mut app).unwrap();
        assert!(app.ui.ai.available);
        backend.0.store(false, std::sync::atomic::Ordering::Relaxed);
        app.ai_probe.next_check = 0.0;
        poll_service(&mut app, &ctx);
        finish_probe(&mut app, &ctx);
        assert!(!app.ui.ai.available);
        assert!(!app.ui.ai.open);
        assert_eq!(app.ui.ai.availability_error.as_deref(), Some("missing model"));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
            show(&mut app, ui, 0, rect, rect, None);
        });
        output.textures_delta.clear();
        assert!(app.ui.ai.rect.is_some(), "the built-in bar remains available without Qwen");
        backend.0.store(true, std::sync::atomic::Ordering::Relaxed);
        app.session.edit_prefs(|p| p.integrations.comfyui_url = "http://127.0.0.1:8189".into());
        poll_service(&mut app, &ctx);
        assert!(!app.ui.ai.available);
        finish_probe(&mut app, &ctx);
        assert!(app.ui.ai.available);
        app.session.ai_backend = None;
        poll_service(&mut app, &ctx);
        assert!(!app.ui.ai.available);
        assert!(!app.ui.ai.checking);
    }

    #[test]
    fn mode_tracks_selection_and_open_does_not_mutate_document() {
        let mut app = PhotocraftApp::new(Session::new(), Services::default());
        assert!(open(&mut app).is_err());
        app.run("file.new", json!({"width":20,"height":20})).unwrap();
        let revision = app.session.active().unwrap().revision;
        open(&mut app).unwrap();
        assert_eq!(app.ui.ai.mode, Some(EditMode::PromptGenerate));
        assert_eq!(app.session.active().unwrap().revision, revision);
        app.run("select.rect", json!({"x":2,"y":2,"width":4,"height":4})).unwrap();
        open(&mut app).unwrap();
        assert_eq!(app.ui.ai.mode, Some(EditMode::GenerativeFill));
        app.run("select.all", json!({})).unwrap();
        open(&mut app).unwrap();
        assert_eq!(app.ui.ai.mode, Some(EditMode::PromptGenerate));
    }

    #[test]
    fn model_changes_restore_sampling_defaults_without_touching_prompt() {
        let mut app = PhotocraftApp::new(Session::new(), Services::default());
        app.ui.ai.prompt = "unchanged user prompt".into();
        app.ui.ai.steps = Some(13);
        select_model(&mut app, ComfyUiModel::TurboInt8).unwrap();
        assert!(app.ui.ai.steps.is_none());
        assert_eq!(app.session.prefs().integrations.selected_settings().steps, 8);
        app.ui.ai.steps = Some(6);
        select_model(&mut app, ComfyUiModel::QwenImage21).unwrap();
        assert!(app.ui.ai.steps.is_none());
        assert_eq!(app.session.prefs().integrations.selected_settings().steps, 25);
        assert_eq!(app.ui.ai.prompt, "unchanged user prompt");
    }

    #[test]
    fn closed_bar_stays_single_row_in_english_and_korean() {
        use egui_kittest::{Harness, kittest::Queryable};
        for lang in [crate::i18n::Lang::EN, crate::i18n::Lang::from_pref("ko")] {
            for mode in [EditMode::PromptGenerate, EditMode::PromptEdit, EditMode::GenerativeFill] {
                for width in [800.0, 480.0] {
                    let mut app = PhotocraftApp::new(Session::new(), Services::default());
                    app.run("file.new", json!({"width":20,"height":20,"background":"white"})).unwrap();
                    if mode != EditMode::PromptGenerate {
                        app.run("edit.fill", json!({"contents":"gray"})).unwrap();
                    }
                    if mode == EditMode::GenerativeFill {
                        app.run("select.rect", json!({"x":2,"y":2,"width":5,"height":5})).unwrap();
                    }
                    app.ui.ai.available = true;
                    app.ui.ai.available_models = ComfyUiModel::ALL.to_vec();
                    let mut h = Harness::builder().with_size(vec2(width, 600.0)).build_ui_state(
                        move |ui, app| {
                            if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                                return;
                            }
                            crate::i18n::with_language(lang, || {
                                let canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 600.0));
                                let image = Rect::from_min_size(pos2(60.0, 60.0), vec2(width - 120.0, 300.0));
                                show(app, ui, 0, canvas, image, Some(image));
                            });
                        },
                        app,
                    );
                    PhotocraftApp::setup_context(&h.ctx, crate::theme::AppTheme::pro());
                    crate::test_fonts::korean(&h.ctx);
                    h.run_steps(4);
                    let rect = h.state().ui.ai.rect.unwrap();
                    assert!(rect[3] - rect[1] <= 44.0, "{lang:?} {mode:?} width {width}: {rect:?}");
                    if lang == crate::i18n::Lang::EN && mode == EditMode::PromptEdit && width == 800.0 {
                        if let Some(path) = std::env::var_os("PHOTOCRAFT_AI_BAR_SCREENSHOT") {
                            h.render().unwrap().save(path).unwrap();
                        }
                        assert!(h.query_by_label("Select Subject").is_some());
                        let field = h.get_by_label("Sampling steps").rect();
                        let settings = h.get_by_label("AI model settings").rect();
                        assert!((field.center().y - settings.center().y).abs() < 0.5, "{field:?} {settings:?}");
                        let backend = h.get_by_label("Method").rect();
                        let model = h.get_by_label("Model").rect();
                        assert!(backend.width() < model.width(), "{backend:?} {model:?}");
                        let reset = format!("{} ({})", tl!("Reset steps to model default"), h.state().session.prefs().integrations.selected_settings().steps);
                        for name in ["CFG", "Prompt Edit", "Remove Background", "Select Subject", "Method", reset.as_str()] {
                            let r = h.get_by_label(name).rect();
                            assert!((r.center().y - settings.center().y).abs() < 0.5, "{name}: {r:?} {settings:?}");
                            assert!((r.height() - settings.height()).abs() < 1.0, "{name}: {r:?} {settings:?}");
                        }
                    }
                    let primary = h.get_by_label(crate::i18n::with_language(lang, || label(mode))).rect();
                    assert!(primary.height() <= 28.0, "{lang:?} {mode:?}: {primary:?}");
                    if mode != EditMode::PromptGenerate {
                        let quick = h.get_by_label(crate::i18n::with_language(lang, || quick_label(mode))).rect();
                        assert!(quick.height() <= 28.0, "{lang:?} {mode:?}: {quick:?}");
                    }
                }
            }
        }
    }
}
