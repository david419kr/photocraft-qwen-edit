//! Behavioural checks for switching languages in a running shell.

use super::*;
use crate::paint_test_support::drawn_text;
use crate::prefs_ui::{apply_window, open_preferences, set_draft, window_open};
use crate::{PhotocraftApp, Services};
use craft::settings::testing::MemoryFiles;
use craft::settings::{Location, OpenOptions, SettingsStore};
use craft::ui::patterns::preferences::PrefValue;
use photocraft_engine::prefs::SavedPrefsExt;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

/// The folder of the scratch settings store; its file lives in memory.
const DIR: &str = "/memory/photocraft";

/// Services whose preferences store reads and writes `files`. A zero debounce makes the first frame after a
/// change write it.
fn services_on(files: &Arc<MemoryFiles>) -> Services {
    let options = OpenOptions::new(Location::Dir(DIR.into())).debounce(Duration::ZERO).files(files.clone());
    Services { settings: Some(SettingsStore::<photocraft_engine::prefs::SavedPrefs>::open_with(options)), ..Default::default() }
}

/// The saved `interface.language`.
fn saved_language(files: &MemoryFiles) -> Value {
    let text = files.text(&std::path::Path::new(DIR).join("config.toml")).expect("the shell saved preferences");
    toml::from_str::<Value>(&text).expect("saved TOML")["interface"]["language"].clone()
}

/// The File menu's translated title in `lang`, as a bare menu bar draws it (its first text). The app's own bar may
/// follow it with the English access key where the language shows one ("ファイル(F)", #5863), so the tests look for
/// a drawn text that starts with it.
fn file_title(lang: Lang) -> String {
    with_language(lang, || {
        let app = PhotocraftApp::new(photocraft_engine::Session::new(), Services::default());
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1200.0, 80.0))
            .with_context(app.ctx().clone())
            .build_ui_state(|ui, app: &mut Box<PhotocraftApp>| crate::menus::menu_bar(app, ui), app);
        h.run_steps(2);
        drawn_text(&h).into_iter().next().expect("the bar's first title")
    })
}

fn lang(code: &str) -> Lang {
    Lang::from_code(code).expect("registered language")
}

/// Regional locale tags (`fr-CA`, `ko-KR`, `bs-BA` …) resolve to their registered catalog, as
/// a preference and as a system tag.
#[test]
fn requested_languages_resolve_regional_preferences() {
    if !needs_catalogs() {
        return;
    }
    for (tag, code) in [
        ("en-US", "en"),
        ("zh-CN", "zh-hans"),
        ("ja-JP", "ja"),
        ("ko-KR", "ko"),
        ("ru-RU", "ru"),
        ("uk-UA", "uk"),
        ("fr-CA", "fr"),
        ("id-ID", "id"),
        ("vi-VN", "vi"),
        ("sr-RS", "sr-latn"),
        ("az-Latn-AZ", "az"),
        ("bs-BA", "bs"),
        ("he-IL", "he"),
        ("iw-IL", "he"),
    ] {
        assert_eq!(Lang::from_pref(tag), lang(code), "{tag}");
    }
    assert_eq!(lang_from_tag("ko_KR.UTF-8"), Some(lang("ko")));
    assert_eq!(lang_from_tag("FR-fr"), Some(lang("fr")));
    assert_eq!(lang_from_tag("ko"), Some(lang("ko")));
}

/// Switching redraws the menu and persists through the settings store on restart.
#[test]
fn azerbaijani_draw_after_switching_and_restore_after_restart() {
    if !needs_catalogs() {
        return;
    }
    let code = "az";
    let file = "Fayl";
    with_language(Lang::EN, || {
        let files = Arc::new(MemoryFiles::new());
        let mut h = harness_with_services(services_on(&files));
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": code})).expect("choose language");
        h.run_steps(4);
        assert_eq!(current(), lang(code));
        assert_eq!(tr(current(), "File"), file);
        assert!(drawn_text(&h).iter().any(|text| text.starts_with(&file_title(lang(code)))));
        assert_eq!(saved_language(&files), code);
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": "en"})).expect("switch back");
        h.run_steps(4);
        assert_eq!(current(), Lang::EN);
        assert_eq!(saved_language(&files), "en");
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": code})).expect("choose language again");
        h.run_steps(4);
        assert_eq!(saved_language(&files), code);
        drop(h);
        // The restarted shell, not the old one's drawing language, must bring Azerbaijani back.
        set_current(Lang::EN);
        let restarted = harness_with_services(services_on(&files));
        assert_eq!(restarted.state().session.prefs().interface.language, code);
        assert_eq!(current(), lang(code));
        assert!(drawn_text(&restarted).iter().any(|text| text.starts_with(&file_title(lang(code)))));
    });
}

/// Preferences draw the catalog terms verbatim and the bundled UI font covers their letters.
#[test]
fn azerbaijani_preferences_draw_terms_and_glyphs() {
    if !needs_catalogs() {
        return;
    }
    let code = "az";
    let interface = "İnterfeys";
    let light = "Açıq mövzu";
    with_language(Lang::EN, || {
        let mut h = harness();
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": code})).expect("choose language");
        crate::prefs_ui::open_preferences(h.state_mut(), "interface");
        h.run_steps(4);
        let text = drawn_text(&h);
        assert_eq!(tr(lang(code), "Light Theme"), light);
        for expected in [interface, tr(lang(code), "UI Language"), tr(lang(code), "UI Font Size"), tr(lang(code), "UI Scaling")] {
            assert!(text.iter().any(|text| text == expected), "{code}: missing {expected:?}");
            h.ctx.fonts_mut(|fonts| {
                for c in expected.chars().chain("ƏəĞğIıİiÖöŞşÜüÇç".chars()).filter(|c| c.is_alphabetic()) {
                    assert!(fonts.has_glyph(&egui::FontId::proportional(12.0), c), "{code}: missing glyph {c}");
                }
            });
        }
    });
}

#[test]
fn ukrainian_native_app_menu_keeps_product_and_language_names() {
    if !needs_catalogs() {
        return;
    }
    with_language(Lang::EN, || {
        use craft::menu::CommandRef;
        let mut h = harness();
        let ctx = h.ctx.clone();
        h.state_mut().run("prefs.set", json!({"path":"interface.language","value":"uk"})).unwrap();
        h.run_steps(3);
        let layout = crate::native_menu::laid_out(h.state_mut(), &ctx);
        for (id, label) in [("help.about", "Про PhotoCraft"), (craft::menu::Builtin::Hide.id(), "Приховати PhotoCraft"), ("file.exit", "Вийти з PhotoCraft")]
        {
            assert_eq!(layout.bar.find(&CommandRef::new(id)).map(|item| item.label.as_str()), Some(label), "{id}");
        }
        let ukrainian = CommandRef::with_params("app.language", json!({"lang":"uk"}));
        assert_eq!(layout.bar.find(&ukrainian).map(|item| (item.label.as_str(), item.kind.checked())), Some(("Українська", Some(true))));
    });
}

#[test]
fn ukrainian_color_picker_titles_draw_in_the_selected_language() {
    if !needs_catalogs() {
        return;
    }
    with_language(Lang::EN, || {
        for (target, expected) in [("foreground", "Вибір кольору (основний колір)"), ("background", "Вибір кольору (колір тла)")]
        {
            let mut h = harness();
            h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": "uk"})).unwrap();
            crate::color_picker_ui::open(h.state_mut(), target);
            h.run_steps(4);
            let text = drawn_text(&h);
            assert!(text.iter().any(|text| text == expected), "missing title {expected}");
            assert!(!text.iter().any(|text| text.starts_with("Color Picker")), "no English picker title");
        }
        assert_eq!(tr(lang("uk"), "Color Picker (Custom Canvas Color)"), "Вибір кольору (власний колір полотна)");
    });
}

#[test]
fn ukrainian_rasterize_prompts_explain_the_loss_of_editable_content() {
    use crate::rasterize_prompt::Kind;

    for kind in Kind::ALL {
        let translated = tr(lang("uk"), kind.message());
        assert_ne!(translated, kind.message(), "{kind:?}: the warning must be translated");
        assert!(translated.contains("більше не можна буде редагувати"), "{kind:?}: explain the loss of editability");
    }
    with_language(Lang::EN, || {
        let mut h = harness();
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": "uk"})).unwrap();
        h.step();
        h.state_mut().run("type.create", json!({"text": "Editable text"})).unwrap();
        let layer = h.state().session.active().unwrap().active_layer.unwrap();
        crate::rasterize_prompt::open(h.state_mut(), Kind::Type, layer, crate::state::Tool::Brush, [10.0, 10.0, 1.0]);
        h.run_steps(4);
        let expected = tr(lang("uk"), Kind::Type.message());
        let text = drawn_text(&h);
        assert!(text.iter().any(|text| text == expected), "the actual dialog draws the Ukrainian warning: {text:?}");
        assert!(!text.iter().any(|text| text == Kind::Type.message()));
    });
}

#[test]
fn french_and_korean_plural_messages_keep_placeholders() {
    for (n, expected) in [(0, "0 élément"), (1, "1 élément"), (2, "2 éléments"), (21, "21 éléments")] {
        assert_eq!(trn(lang("fr"), n, "{n} item", "{n} items"), expected);
    }
    for n in [0, 1, 2, 21, u64::MAX] {
        assert_eq!(trn(lang("ko"), n, "{n} item", "{n} items"), format!("항목 {n}개"));
    }
    assert_eq!(fmt(tr(lang("ko"), "Version {version}"), &[("version", "0.2.0")]), "버전 0.2.0");
    assert_eq!(tr(lang("fr"), "unknown translation"), "unknown translation");
}

#[test]
fn scoped_preview_restores_language_even_after_a_panic() {
    if !needs_catalogs() {
        return;
    }
    with_language(Lang::EN, || {
        with_language(lang("fr"), || {
            assert_eq!(t("Layer"), "Calque");
            with_language(lang("ko"), || assert_eq!(t("Layer"), "레이어"));
            assert_eq!(t("Layer"), "Calque");
        });
        let result = std::panic::catch_unwind(|| with_language(lang("ja"), || panic!("test unwind")));
        assert!(result.is_err());
        assert_eq!(current(), Lang::EN);
    });
}

#[test]
fn drawing_languages_are_isolated_between_threads() {
    if !needs_catalogs() {
        return;
    }
    with_language(lang("fr"), || {
        let thread = std::thread::spawn(|| {
            assert_eq!(current(), Lang::EN);
            with_language(lang("ko"), || assert_eq!(t("Layer"), "레이어"));
        });
        thread.join().expect("language thread");
        assert_eq!(t("Layer"), "Calque");
    });
}

#[test]
fn dynamic_brush_sections_have_translations_and_draw_in_the_selected_language() {
    for language in Lang::all().filter(|language| language.complete_menus()) {
        for (name, _) in crate::brush_panel::SECTIONS {
            crate::i18n::check_coverage("dialog-labels", language, "", [name]);
        }
    }
    with_language(Lang::EN, || {
        let mut h = harness();
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": "zh-hans"})).expect("language");
        crate::panels::panel_docking::show_panel(h.state_mut(), "brushSettings", Some(true)).unwrap();
        h.run_steps(4);
        let text = drawn_text(&h);
        // The section row is the only place the name is drawn: the options pane has no heading (#3477).
        assert_eq!(text.iter().filter(|text| text.as_str() == "画笔笔尖形状").count(), 1, "the section row must be translated");
        assert!(!text.iter().any(|text| text == "Brush Tip Shape"));
    });
}

#[test]
fn fill_dialog_and_contour_choices_have_translations_and_draw_in_the_selected_language() {
    let labels = ["Contents:", "Color:", "Custom Pattern:", "Mode:", "Opacity:", "{size} (was {old})"];
    for language in Lang::all().filter(|language| language.complete_menus()) {
        let contents = crate::fill_ui::CONTENTS.iter().map(|(_, label)| *label);
        let contours = photocraft_engine::layer_style::CONTOURS.iter().map(|(name, _)| *name);
        for text in labels.into_iter().chain(contents).chain(contours) {
            crate::i18n::check_coverage("dialog-labels", language, "", [text]);
        }
    }
    with_language(Lang::EN, || {
        let mut h = harness();
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": "pt-br"})).expect("language");
        h.step();
        let ctx = h.ctx.clone();
        crate::menus::invoke(h.state_mut(), &ctx, crate::fill_ui::COMMAND, json!({})).expect("fill dialog");
        h.run_steps(4);
        let text = drawn_text(&h);
        let dialog = &text[text.iter().rposition(|label| label == "Preenchimento").expect("Fill dialog title") + 1..];
        for want in ["Conteúdo", "Modo", "Opacidade"] {
            assert!(dialog.windows(2).any(|parts| parts[0] == want && parts[1] == ":"), "missing {want}: in {dialog:?}");
        }
        assert!(dialog.iter().any(|label| label == "Cor de primeiro plano"), "{dialog:?}");
        assert!(!dialog.iter().any(|label| matches!(label.as_str(), "Contents" | "Contents:" | "Foreground Color")));
    });
}

#[test]
fn file_info_camera_data_has_translations_and_draws_read_only() {
    for language in Lang::all().filter(|language| language.complete_menus()) {
        super::check_coverage("camera", language, "", ["Camera Data"]);
        super::check_coverage("camera", language, "cameraData", photocraft_engine::file_cmds::CAMERA_FIELDS.iter().map(|(_, label)| label));
    }
    with_language(Lang::EN, || {
        let mut h = harness();
        let exif = photocraft_algo::exif::build(&photocraft_algo::exif::CameraInfo {
            make: Some("SONY".into()),
            exposure_time: Some(1.0 / 250.0),
            f_number: Some(8.0),
            ..Default::default()
        });
        h.state_mut()
            .session
            .edit("exif", |doc, _| {
                doc.metadata.exif = Some(std::sync::Arc::new(exif));
                Ok(())
            })
            .expect("exif");
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": "de"})).expect("language");
        // File Info snapshots translated EXIF labels when it opens. Apply the preference frame first.
        h.run_steps(1);
        let ctx = h.ctx.clone();
        let dialog = crate::file_info_ui::open(h.state_mut()).unwrap();
        let opened = h.state().framework.dialogs.open_dialogs().into_iter().find(|d| d.id == dialog).unwrap();
        assert_eq!(opened.fields.unwrap()["camera"]["exposure"], "1/250 s");
        h.state_mut().framework.dialogs.set_json_field(&ctx, dialog, "category", json!("cameraData")).unwrap();
        h.run_steps(4);
        let text = drawn_text(&h);
        for want in ["Kameradaten", "Hersteller", "SONY", "Belichtungszeit", "1/250 s", "Blende", "f/8"] {
            assert!(text.iter().any(|text| text == want), "missing {want}: {text:?}");
        }
        // Read-only: confirming submits only the editable fields.
        crate::dialogs::confirm(h.state_mut(), &ctx, dialog).expect("confirm");
        h.run_steps(3);
        assert_eq!(h.state_mut().run("file.fileInfo", json!({})).expect("info")["camera"]["make"], "SONY");
    });
}

#[test]
fn cjk_font_order_follows_the_selected_language() {
    if !needs_catalogs() {
        return;
    }
    for (code, han) in [("zh-hans", "Simplified"), ("ja", "Japanese"), ("ko", "Korean")] {
        with_language(lang(code), || {
            // The font stack takes the Han preference from the UI language, whatever the OS locale.
            let preferred = craft::ui::fonts::han_for_locale(crate::i18n::current().code(), crate::cjk_fonts::os_locale());
            assert_eq!(format!("{preferred:?}"), format!("Some({han})"), "{code}");
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn korean_glyphs_remain_available_after_repeated_language_switches() {
    if !needs_catalogs() {
        return;
    }
    use photocraft_text::cjk::{self, CjkChar, CjkScript};
    #[cfg(target_os = "linux")]
    assert!(crate::cjk_fonts::wait_for_fontconfig_cjk_scan(), "Fontconfig CJK lookup did not finish within 10 seconds");
    if !cjk::font_files(CjkScript::Korean).iter().any(|font| font.path.is_file()) {
        eprintln!("skipping: no installed Korean font");
        return;
    }
    with_language(Lang::EN, || {
        let mut h = harness();
        let glyphs: std::collections::BTreeSet<_> =
            lang("ko").catalog_texts().flat_map(str::chars).filter(|c| cjk::classify(*c) == Some(CjkChar::Hangul)).collect();
        for code in ["zh-hans", "ja", "ko", "fr", "ko"] {
            h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": code})).expect("language");
            h.run_steps(12);
            if code == "ko" {
                h.ctx.fonts_mut(|fonts| {
                    for family in [egui::FontFamily::Proportional, egui::FontFamily::Name("medium".into()), egui::FontFamily::Name("semibold".into())] {
                        let font = egui::FontId::new(12.0, family);
                        for c in &glyphs {
                            assert!(fonts.has_glyph(&font, *c), "missing Korean glyph {c} after a hot language change");
                        }
                    }
                });
            }
        }
    });
}

fn harness() -> egui_kittest::Harness<'static, Box<PhotocraftApp>> {
    harness_with_services(Services::default())
}

fn harness_with_services(services: Services) -> egui_kittest::Harness<'static, Box<PhotocraftApp>> {
    let mut harness = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_max_steps(64).build_eframe(move |cc| {
        PhotocraftApp::setup_context(&cc.egui_ctx, Default::default());
        let mut app = PhotocraftApp::with_context(cc.egui_ctx.clone(), photocraft_engine::Session::new(), services);
        app.run("file.new", json!({"name": "User layer name", "width": 64, "height": 64})).expect("new document");
        app
    });
    harness.run_steps(4);
    harness
}

/// Auto draws the detected system language on first launch while keeping the Auto preference; no or
/// unsupported system languages draw English. Which language a tag picks is plain logic, checked for
/// every case; drawing differs only by script, so one app each draws Latin, CJK and Cyrillic.
#[test]
fn first_launch_renders_the_system_language_without_overwriting_auto() {
    if !needs_catalogs() {
        return;
    }
    let cases: [(&[&str], &str); 16] = [
        (&["en-US"], "en"),
        (&["zh-CN"], "zh-hans"),
        (&["ja-JP"], "ja"),
        (&["ko-KR"], "ko"),
        (&["ru-RU"], "ru"),
        (&["uk-UA"], "uk"),
        (&["fr-CA"], "fr"),
        (&["sv-SE"], "sv"),
        (&["fi-FI"], "fi"),
        (&["da-DK"], "da"),
        (&["nb-NO"], "nb"),
        (&["az-AZ"], "az"),
        (&["he-IL"], "he"),
        (&["iw-IL"], "he"),
        (&[], "en"),
        (&["sw-KE", "is-IS"], "en"),
    ];
    for (tags, code) in cases {
        assert_eq!(with_system_tags(tags, || Lang::from_pref("auto")), lang(code), "{tags:?}");
    }
    let drawn: [(&[&str], &str); 3] = [(&["fr-CA"], "fr"), (&["ja-JP"], "ja"), (&["ru-RU"], "ru")];
    for (tags, code) in drawn {
        with_system_tags(tags, || {
            with_language(Lang::EN, || {
                let h = harness();
                assert_eq!(h.state().session.prefs().interface.language, "auto");
                assert_eq!(current(), lang(code), "{tags:?}");
                assert!(drawn_text(&h).iter().any(|text| text.starts_with(&file_title(lang(code)))), "first-launch menu: {tags:?}");
            });
        });
    }
}

#[test]
fn an_explicit_language_survives_restart_on_a_different_system_language() {
    if !needs_catalogs() {
        return;
    }
    let files = Arc::new(MemoryFiles::new());
    with_system_tags(&["ja-JP"], || {
        with_language(Lang::EN, || {
            let mut h = harness_with_services(services_on(&files));
            assert_eq!(current(), lang("ja"));
            h.state_mut().run("prefs.set", json!({"path":"interface.language","value":"ko"})).expect("choose language");
            h.step();
            assert_eq!(current(), lang("ko"));
            h.step();
            assert_eq!(saved_language(&files), "ko");
        })
    });
    with_system_tags(&["fr-FR"], || {
        with_language(Lang::EN, || {
            let h = harness_with_services(services_on(&files));
            assert_eq!(h.state().session.prefs().interface.language, "ko");
            assert_eq!(current(), lang("ko"));
            assert!(drawn_text(&h).iter().any(|text| text.starts_with(&file_title(lang("ko")))));
        });
    });
}

#[test]
fn a_control_request_changes_the_drawing_language_in_the_same_frame() {
    if !needs_catalogs() {
        return;
    }
    with_language(Lang::EN, || {
        let mut h = harness();
        let document = h.state().session.active().expect("document").doc.clone();
        for code in ["zh-hans", "ja", "ko", "ru", "uk", "fr", "id", "en"] {
            let (tx, rx) = std::sync::mpsc::channel();
            h.state_mut().control = Some(craft::automation::ControlChannel::new(rx));
            let (request, reply) =
                crate::control::ControlRequest::new("engine.execute", json!({"command": "prefs.set", "params": {"path": "interface.language", "value": code}}));
            tx.send(request).expect("request");
            h.step();
            assert_eq!(reply.try_recv().expect("response")["ok"], true);
            assert_eq!(current(), lang(code));
            assert!(drawn_text(&h).iter().any(|text| text.starts_with(&file_title(lang(code)))), "the menu must change in this frame: {code}");
            assert!(std::sync::Arc::ptr_eq(&document, &h.state().session.active().expect("document").doc), "switching language must preserve the document");
        }
        assert!(h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": []})).is_err());
        h.step();
        assert_eq!(current(), Lang::EN);
    });
}

#[test]
fn tool_rail_tooltip_and_flyout_follow_the_selected_language() {
    if !needs_catalogs() {
        return;
    }
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT, Queryable};

    with_language(Lang::EN, || {
        let mut h = harness();
        h.state_mut().ui.tool = crate::state::Tool::RectMarquee;
        // The plain label is what this test reads; Rich Tooltips (on by default, #17389) would show the tool's card.
        h.state_mut().run("prefs.set", json!({"path": "notifications.richTooltips", "value": false})).unwrap();
        // A slot whose flyout is open under the pointer shows no tooltip (#28430).
        h.state_mut().run("prefs.set", json!({"path": "tools.showToolGroupsOnHoverInToolbar", "value": false})).unwrap();
        for code in ["en", "ja", "zh-hans", "en"] {
            h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": code})).unwrap();
            h.run_steps(3);

            let locale = lang(code);
            let rectangular = tr(locale, "Rectangular Marquee Tool");
            let elliptical = tr(locale, "Elliptical Marquee Tool");
            if code != "en" {
                assert_ne!(rectangular, "Rectangular Marquee Tool");
                assert_ne!(elliptical, "Elliptical Marquee Tool");
            }
            let slot = h
                .query_all_by_label(rectangular)
                .rfind(|node| node.rect().width() >= 16.0)
                .unwrap_or_else(|| panic!("{code}: the toolbar slot must use the selected language"));
            let at = slot.rect().center();
            h.hover_at(at);
            h.run_steps(45);
            assert!(
                h.query_all_by_role(Role::Tooltip)
                    .any(|node| node.accesskit_node().label().is_some_and(|label| label.starts_with(rectangular) && label.ends_with("(M)"))),
                "{code}: the toolbar tooltip must show the translated name and keep its shortcut"
            );

            for pressed in [true, false] {
                h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
                h.step();
            }
            h.run_steps(4);
            assert!(
                h.query_all_by_role(Role::MenuItemCheckBox).any(|node| node.accesskit_node().label().as_deref() == Some(elliptical)),
                "{code}: the flyout must translate the other tools"
            );
            h.key_press(egui::Key::Escape);
            h.run_steps(3);
            assert_eq!(h.state().ui.tool, crate::state::Tool::RectMarquee);
        }
    });
}

/// The draft language previews inside the Preferences window only; OK commits it.
#[test]
fn preferences_preview_does_not_commit_until_applied_and_survives_reload() {
    if !needs_catalogs() {
        return;
    }
    use egui_kittest::kittest::Queryable;
    with_language(Lang::EN, || {
        let mut h = harness();
        open_preferences(h.state_mut(), "interface");
        assert!(set_draft(h.state_mut(), "interface.language", PrefValue::Choice("fr".into())), "the window took the draft language");
        h.run_steps(3);
        let text = drawn_text(&h);
        assert!(text.iter().any(|text| text == "Apparence"), "the draft language must translate the visible dialog");
        assert!(text.iter().any(|text| text == "Annuler"), "the dialog buttons must preview the language too");
        let fr = lang("fr");
        assert!(text.iter().any(|text| text == tr(fr, "Appearance")), "the draft language must translate the visible window");
        assert!(text.iter().any(|text| text == tr(fr, "Cancel")), "the window buttons must preview the language too");
        assert!(text.iter().any(|text| text == tr(fr, "OK")), "OK must use the draft language without committing it");
        assert!(text.iter().any(|text| text == "File"), "the main window keeps its committed language");
        assert_eq!(h.state().session.prefs().interface.language, "auto");
        assert_eq!(current(), Lang::EN, "preview must not leak to the main window");
        // Cancel drops the draft and the preview.
        h.get_by_label(tr(fr, "Cancel")).click();
        h.run_steps(3);
        assert!(!window_open(h.state()));
        assert_eq!(h.state().session.prefs().interface.language, "auto");
        assert_eq!(current(), Lang::EN);
        open_preferences(h.state_mut(), "interface");
        assert!(set_draft(h.state_mut(), "interface.language", PrefValue::Choice("ko".into())));
        apply_window(h.state_mut()).expect("apply");
        assert_eq!(h.state().session.prefs().interface.language, "ko", "Apply commits the selected language");
        h.step();
        assert_eq!(current(), lang("ko"));
        let saved = h.state().session.prefs_to_json();
        let mut restored = photocraft_engine::Session::new();
        restored.load_prefs_json(&saved).expect("reload preferences");
        assert_eq!(restored.prefs().interface.language, "ko");
    });
}

#[test]
fn keyboard_shortcuts_list_commands_in_the_selected_language() {
    if !needs_catalogs() {
        return;
    }
    with_language(Lang::EN, || {
        let mut h = harness();
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": "pt-br"})).expect("language");
        h.step();
        let ctx = h.ctx.clone();
        crate::menus::invoke(h.state_mut(), &ctx, "edit.keyboardShortcuts", json!({})).expect("dialog");
        h.run_steps(3);
        // Search matches the translated label and the English one.
        for filter in ["salvar como", "save as"] {
            use egui_kittest::kittest::Queryable;
            h.query_all_by_role(egui::accesskit::Role::TextInput).next().expect("shortcut search").click();
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.event(egui::Event::Text(filter.to_owned()));
            h.run_steps(3);
            let text = drawn_text(&h);
            assert!(text.iter().any(|text| text == "Arquivo"), "{filter}: the menu heading must be translated");
            assert!(text.iter().any(|text| text.trim() == "Salvar como…"), "{filter}: the command must be translated: {text:?}");
            assert!(!text.iter().any(|text| text.trim() == "Save As…"), "{filter}: no English command labels");
        }
    });
}

#[test]
fn czech_status_notices_and_navigator_draw_translated_text() {
    if !needs_catalogs() {
        return;
    }
    with_language(Lang::EN, || {
        let mut h = harness();
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": "cs"})).expect("language");
        crate::panels::panel_docking::show_panel(h.state_mut(), "navigator", Some(true)).unwrap();
        h.run_steps(4);
        with_language(lang("cs"), || {
            h.state_mut().open_failed("English file.psd", "disk full");
            crate::notices::post(
                h.state_mut(),
                "Preferences can't be saved",
                vec!["PhotoCraft keeps retrying; until a save succeeds, preference changes are lost when it closes.".into()],
                crate::notices::Tone::Bad,
                None,
            );
            let info = crate::gpu_canvas::GpuInfo { driver: "Mesa 25.0".into(), ..Default::default() };
            assert!(info.lines().iter().any(|line| line == "Ovladač: Mesa 25.0"));
        });
        h.run_steps(4);
        let text = drawn_text(&h);
        // The Navigator's own text is its tab title now: its zoom row has no label (#4840).
        for want in ["Navigátor", "Soubor English file.psd se nepodařilo otevřít: disk full", "Předvolby nelze uložit"] {
            assert!(text.iter().any(|text| text == want), "missing {want}: {text:?}");
        }
        // Czech text must be drawable by the bundled fonts, including the new notices.
        let chars: std::collections::BTreeSet<_> = text.iter().flat_map(|s| s.chars()).filter(|c| !c.is_whitespace()).collect();
        h.ctx.fonts_mut(|fonts| {
            let font = egui::FontId::proportional(12.0);
            for c in chars {
                assert!(fonts.has_glyph(&font, c), "missing glyph {c}");
            }
        });
    });
}

#[test]
fn czech_shortcut_conflicts_keep_warning_state_and_shortcut_codes() {
    if !needs_catalogs() {
        return;
    }
    with_language(Lang::EN, || {
        let mut h = harness();
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": "cs"})).expect("language");
        h.step();
        let ctx = h.ctx.clone();
        use egui_kittest::kittest::Queryable;
        crate::menus::invoke(h.state_mut(), &ctx, "edit.keyboardShortcuts", json!({})).unwrap();
        h.run_steps(4);
        // The shortcut list virtualizes rows; search for the command before recording its key.
        let words = h.state().framework.host().words().set::<craft::menu::shortcuts::ShortcutWords>();
        h.get_by_role_and_label(egui::accesskit::Role::TextInput, words.search.as_str()).click();
        h.event(egui::Event::Text("Nový".to_owned()));
        h.run_steps(3);
        h.get_by_label_contains("Nový…:").click();
        h.run_steps(2);
        let mods = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        h.key_press_modifiers(mods, egui::Key::O);
        h.run_steps(4);
        let text = drawn_text(&h);
        assert!(text.iter().any(|s| s.contains("používá") && s.contains('O')), "Czech conflict for Ctrl+O: {text:?}");
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
        let shortcuts = h.state().prefs_rt.shortcuts.as_ref().unwrap();
        let bindings = shortcuts.keymap.bindings(&craft::menu::CommandRef::new("file.new"));
        assert!(bindings.contains(&craft::keymap::Binding::parse("Cmd+O").unwrap()));
    });
}

/// The catalog stays in logical order: egui puts a right-to-left label into display order itself,
/// so the first word of an Arabic label lands to the right of its last, and a Latin brand name at
/// the end of the sentence lands at the left.
#[test]
fn arabic_labels_are_laid_out_right_to_left() {
    if !needs_catalogs() {
        return;
    }
    with_language(Lang::EN, || {
        let mut h = harness();
        h.state_mut().run("prefs.set", json!({"path": "interface.language", "value": "ar"})).unwrap();
        h.run_steps(4);
        let x_of = |text: &str, c: char| {
            let galley = h.ctx.fonts_mut(|f| f.layout_no_wrap(text.to_string(), egui::FontId::proportional(13.0), egui::Color32::WHITE));
            galley.rows.iter().flat_map(|r| r.glyphs.iter()).find(|g| g.chr == c).map(|g| g.pos.x).expect("glyph")
        };
        let label = tr(lang("ar"), "No properties");
        assert_eq!(label, "لا توجد خصائص");
        assert!(x_of(label, 'ل') > x_of(label, 'ص'), "{label}: first word at the right");
        let join = tr(lang("ar"), "Join us on Discord");
        assert!(x_of(join, 'D') < x_of(join, 'ن'), "{join}: Discord at the left");
    });
}

/// #5159 on egui 0.37: user names are handed to egui as typed, and egui orders the words. An
/// Arabic layer name reads from the right; the title line keeps "— PhotoCraft" at the right of a
/// right-to-left document name.
#[test]
fn arabic_names_are_laid_out_right_to_left() {
    with_language(Lang::EN, || {
        let h = harness();
        let font = egui::FontId::proportional(13.0);
        let x_in = |galley: &egui::Galley, c: char| galley.rows.iter().flat_map(|r| r.glyphs.iter()).find(|g| g.chr == c).map(|g| g.pos.x).expect("glyph");
        let name = "لاشي مكتوب هنا";
        let galley = h.ctx.fonts_mut(|f| f.layout_no_wrap(name.to_string(), font.clone(), egui::Color32::WHITE));
        assert!(x_in(&galley, 'ل') > x_in(&galley, 'ه'), "{name}: first word at the right");
        let title = crate::channel_titles::drawn_title("PhotoCraft", Some(("لاشي مكتوب.png", false)), true, true, "");
        let galley = h.ctx.fonts_mut(|f| f.layout_no_wrap(title.to_owned(), font, egui::Color32::WHITE));
        assert!(x_in(&galley, 'ل') > x_in(&galley, 'م'), "{title}: the name's first word right of its second");
        assert!(x_in(&galley, 'P') > x_in(&galley, 'ل'), "{title}: PhotoCraft stays at the right");
    });
}
