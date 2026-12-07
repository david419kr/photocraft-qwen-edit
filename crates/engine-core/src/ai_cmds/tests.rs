use super::*;

mod local_after_unload {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    struct Backend {
        calls: AtomicUsize,
        released: AtomicBool,
        fail: bool,
        started: mpsc::Sender<()>,
    }

    impl AiBackend for Backend {
        fn unload_models(&self, _: &str, ctx: &JobCtx) -> Result<()> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let _ = self.started.send(());
            while !self.released.load(Ordering::SeqCst) {
                ctx.check()?;
                std::thread::sleep(Duration::from_millis(1));
            }
            if self.fail { Err(EngineError::Other("unload failed".into())) } else { Ok(()) }
        }

        fn generate(&self, _: &AiRequest, _: &JobCtx) -> Result<Rgba8Image> {
            Err(EngineError::Other("unexpected Qwen generation".into()))
        }
    }

    fn fixture(fail: bool) -> (Session, Arc<Backend>, mpsc::Receiver<()>) {
        let (tx, rx) = mpsc::channel();
        let backend = Arc::new(Backend { calls: AtomicUsize::new(0), released: AtomicBool::new(false), fail, started: tx });
        let mut s = crate::session();
        s.ai_backend = Some(backend.clone());
        s.execute("file.new", json!({"width":40,"height":40,"background":"white"})).unwrap();
        let doc = Arc::make_mut(s.active_mut().unwrap().doc_mut());
        let id = doc.layers[0].id;
        let surface = crate::pixels_mut(doc.layer_mut(id).unwrap()).unwrap();
        let mut black = vec![0.0; 16 * 24 * surface.channels()];
        for pixel in black.chunks_exact_mut(surface.channels()) {
            if surface.format().alpha {
                *pixel.last_mut().unwrap() = 1.0;
            }
        }
        surface.write_region(Rect::new(12, 8, 28, 32), &black);
        (s, backend, rx)
    }

    fn params(command: &str) -> Value {
        json!({"then":{"command":command,"params":{"backend":"builtin"},"background":true}})
    }

    #[test]
    fn local_work_waits_for_one_completed_unload_and_keeps_background_jobs() {
        for command in ["select.subject", "layer.removeBackground"] {
            let (mut s, backend, started) = fixture(false);
            let crate::jobs::Started::Job(job) = s.start(UNLOAD_MODELS_COMMAND, params(command)).unwrap() else { panic!("expected unload worker") };
            started.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(s.active().unwrap().doc.selection.is_none());
            assert!(s.active().unwrap().doc.layers[0].mask.is_none());
            assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
            backend.released.store(true, Ordering::SeqCst);
            let result = s.wait_job(job).unwrap();
            if let Some(id) = result.get("job").and_then(Value::as_u64) {
                s.wait_job(crate::jobs::JobId(id)).unwrap();
            }
            if command == "select.subject" {
                assert!(s.active().unwrap().doc.selection.is_some());
            } else {
                assert!(s.active().unwrap().doc.layers[0].mask.is_some());
            }
            assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
            s.execute("edit.undo", json!({})).unwrap();
            assert!(s.active().unwrap().doc.selection.is_none());
            assert!(s.active().unwrap().doc.layers[0].mask.is_none(), "one undo removes the local result");
        }
    }

    #[test]
    fn failed_or_cancelled_unload_does_not_start_the_local_operation() {
        for fail in [false, true] {
            let (mut s, backend, started) = fixture(fail);
            let before = s.active().unwrap().revision;
            let crate::jobs::Started::Job(job) = s.start(UNLOAD_MODELS_COMMAND, params("select.subject")).unwrap() else { panic!("expected unload worker") };
            started.recv_timeout(Duration::from_secs(5)).unwrap();
            if fail {
                backend.released.store(true, Ordering::SeqCst);
            } else {
                assert!(s.cancel_job(job));
            }
            assert!(s.wait_job(job).is_err());
            assert!(s.active().unwrap().doc.selection.is_none());
            assert_eq!(s.active().unwrap().revision, before);
            assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
        }
    }

    #[test]
    fn unload_followup_refuses_other_commands_before_releasing_models() {
        let (mut s, backend, _) = fixture(false);
        assert!(s.execute(UNLOAD_MODELS_COMMAND, params("file.close")).is_err());
        assert!(s.execute(UNLOAD_MODELS_COMMAND, json!({"then":{"command":"select.subject","params":{"backend":"qwen"}}})).is_err());
        assert_eq!(backend.calls.load(Ordering::SeqCst), 0);
        assert!(s.active().is_some());
    }
}
use crate::prefs::SavedPrefsExt;

#[test]
fn external_cutout_preference_round_trips() {
    let mut s = crate::session();
    assert!(!s.prefs().integrations.external_cutout);
    s.execute("prefs.set", json!({"path":"integrations.externalCutout","value":true})).unwrap();
    let saved = s.prefs_to_json();
    let mut reopened = crate::session();
    reopened.load_prefs_json(&saved).unwrap();
    assert!(reopened.prefs().integrations.external_cutout);
}
use photocraft_color::SampleType;
use std::sync::Arc;

pub(super) struct Solid;

#[test]
fn negative_translation_history_and_regeneration_capture_the_resolved_model_settings() {
    use std::sync::Mutex;
    struct Backend(Mutex<Vec<AiRequest>>);
    impl AiBackend for Backend {
        fn available_translation_models(&self, _: &str) -> Result<Vec<crate::prefs::ComfyUiTranslationModel>> {
            Ok(vec![crate::prefs::ComfyUiTranslationModel::HyMt18Heretic])
        }
        fn translate(&self, _: &str, _: crate::prefs::ComfyUiTranslationModel, value: &str, _: &JobCtx) -> Result<String> {
            Ok(if value == "흐림" { "blur" } else { "a cat" }.into())
        }
        fn generate(&self, request: &AiRequest, ctx: &JobCtx) -> Result<Rgba8Image> {
            self.0.lock().unwrap().push(request.clone());
            Solid.generate(request, ctx)
        }
    }
    let backend = Arc::new(Backend(Mutex::new(Vec::new())));
    let mut s = crate::session();
    s.ai_backend = Some(backend.clone());
    s.execute("file.new", json!({"width":32,"height":32,"background":"transparent"})).unwrap();
    s.execute("prefs.set", json!({"path":"integrations.comfyuiTranslatePrompt","value":true})).unwrap();
    s.execute("prefs.set", json!({"path":"integrations.comfyuiCustomEncoders","value":"custom_te.safetensors"})).unwrap();
    let file = crate::prefs::ComfyUiModel::QwenImage21.filename();
    s.execute("prefs.set", json!({"path":"integrations.comfyuiModelSettings","value":{(file):{"textEncoder":"custom_te.safetensors","cfg":3.5,"steps":19}}}))
        .unwrap();
    s.execute("edit.promptGenerate", json!({"prompt":"고양이","negativePrompt":"흐림"})).unwrap();
    let records = crate::ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap();
    assert_eq!(records[0].negative_original.as_deref(), Some("흐림"));
    assert_eq!(records[0].negative_translated.as_deref(), Some("blur"));
    s.execute("prefs.set", json!({"path":"integrations.comfyuiModelSettings","value":{}})).unwrap();
    s.execute(REGENERATE_COMMAND, json!({})).unwrap();
    let requests = backend.0.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for request in requests.iter() {
        assert_eq!(request.cfg, 3.5);
        assert_eq!(request.steps, 19);
        assert_eq!(request.text_encoder, "custom_te.safetensors");
        assert_eq!(request.negative_prompt, "blur");
    }
    assert_ne!(requests[0].seed, requests[1].seed);
    drop(requests);
    assert_eq!(crate::ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap(), records);
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(crate::ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap(), records);
    s.execute("edit.promptEdit", json!({"prompt":"blue","cfg":1.0,"negativePrompt":"ignored"})).unwrap();
    assert!(backend.0.lock().unwrap().last().unwrap().negative_prompt.is_empty());
    let entries = crate::ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap();
    assert!(entries.last().unwrap().negative_original.is_none());
}
impl AiBackend for Solid {
    fn generate(&self, request: &AiRequest, ctx: &JobCtx) -> Result<Rgba8Image> {
        ctx.check()?;
        let mut image = request.image.clone();
        for pixel in image.pixels.as_chunks_mut::<4>().0.iter_mut() {
            pixel.copy_from_slice(&[40, 180, 90, 255]);
        }
        Ok(image)
    }
}

#[test]
fn prompt_history_tracks_all_modes_translation_undo_redo_and_saved_files() {
    use crate::ai_prompts::{self, Region};
    struct Translated;
    impl AiBackend for Translated {
        fn available_translation_models(&self, _: &str) -> Result<Vec<crate::prefs::ComfyUiTranslationModel>> {
            Ok(vec![crate::prefs::ComfyUiTranslationModel::HyMt18Heretic])
        }
        fn translate(&self, _: &str, _: crate::prefs::ComfyUiTranslationModel, prompt: &str, _: &JobCtx) -> Result<String> {
            Ok(if prompt == "언덕 위에 소녀" { "A girl on a hill" } else { "Draw the moon in the sky" }.into())
        }
        fn generate(&self, request: &AiRequest, ctx: &JobCtx) -> Result<Rgba8Image> {
            Solid.generate(request, ctx)
        }
    }
    let mut s = crate::session();
    s.execute("file.new", json!({"width":96,"height":96,"background":"white"})).unwrap();
    s.ai_backend = Some(Arc::new(Translated));
    s.execute("prefs.set", json!({"path":"integrations.comfyuiTranslatePrompt","value":true})).unwrap();
    s.execute("edit.promptGenerate", json!({"prompt":"언덕 위에 소녀"})).unwrap();
    s.execute("edit.promptEdit", json!({"prompt":"하늘에 달을 그려줘"})).unwrap();
    s.execute("prefs.set", json!({"path":"integrations.comfyuiTranslatePrompt","value":false})).unwrap();
    s.execute("select.rect", json!({"x":2,"y":2,"width":12,"height":12})).unwrap();
    s.execute("edit.generativeFill", json!({"prompt":"Draw the sun"})).unwrap();
    s.execute("select.rect", json!({"x":78,"y":78,"width":12,"height":12})).unwrap();
    s.execute("edit.generativeFill", json!({"prompt":"Draw a cow"})).unwrap();
    let entries = ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap();
    assert_eq!(entries.len(), 4);
    assert_eq!(
        entries.iter().map(|e| e.mode).collect::<Vec<_>>(),
        vec![EditMode::PromptGenerate, EditMode::PromptEdit, EditMode::GenerativeFill, EditMode::GenerativeFill]
    );
    assert_eq!(entries[0].original, "언덕 위에 소녀");
    assert_eq!(entries[0].translated.as_deref(), Some("A girl on a hill"));
    assert_eq!(entries[2].regions, vec![Region::TopLeft]);
    assert_eq!(entries[3].regions, vec![Region::BottomRight]);
    assert!(entries[2].translated.is_none());
    let info = s.execute("document.aiPrompts", json!({})).unwrap();
    assert_eq!(info["entries"].as_array().unwrap().len(), 4);
    assert!(info["entries"][0].get("seed").is_none());
    // Regeneration is intentionally allowed only while its result revision is unchanged.
    s.execute(REGENERATE_COMMAND, json!({})).unwrap();
    assert_eq!(ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap(), entries);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap(), entries);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap(), entries);
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap().len(), 3);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap(), entries);
    let import = |name: &str, bytes: &[u8]| {
        let memory = photocraft_io::memory::MemorySnapshot { available_ram: Some(8 << 30), swap_free: None, commit_headroom: None };
        photocraft_io::memory::with_mock_memory(memory, || photocraft_io::import(name, bytes)).unwrap().document
    };
    for name in ["out.png", "out.jpg", "out.webp", "out.tif", "out.psd", "out.pcraft", "out.avif"] {
        if name.ends_with("avif") && (!photocraft_codecs::Format::Avif.caps().write || !photocraft_codecs::Format::Avif.caps().read) {
            continue;
        }
        for xmp in [photocraft_io::XmpEmbed::All, photocraft_io::XmpEmbed::None] {
            let options = photocraft_io::ExportOptions { xmp, ..Default::default() };
            let file = photocraft_io::export(&s.active().unwrap().doc, name, &options).unwrap_or_else(|e| panic!("{name}: {e}"));
            let restored = import(name, &file.bytes);
            let expected = if xmp == photocraft_io::XmpEmbed::All { entries.clone() } else { Vec::new() };
            assert_eq!(ai_prompts::read(restored.metadata.xmp.as_deref()).unwrap(), expected, "{name}");
        }
    }
    let options = photocraft_io::ExportOptions { tiff_layers: true, xmp: photocraft_io::XmpEmbed::None, ..Default::default() };
    let file = photocraft_io::export(&s.active().unwrap().doc, "layered.tif", &options).unwrap();
    let restored = import("layered.tif", &file.bytes);
    assert!(ai_prompts::read(restored.metadata.xmp.as_deref()).unwrap().is_empty(), "metadata None removes layered TIFF prompts");
    assert_eq!(restored.layers.len(), s.active().unwrap().doc.layers.len());
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("select.rect", json!({"x":40,"y":40,"width":12,"height":12})).unwrap();
    s.execute("edit.generativeFill", json!({"prompt":""})).unwrap();
    let branched = ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap();
    assert_eq!(branched.len(), 4);
    assert_eq!(branched[3].regions, vec![Region::Center]);
    assert!(branched[3].original.is_empty());
    s.execute("select.all", json!({})).unwrap();
    s.execute(REMOVE_BACKGROUND_COMMAND, json!({})).unwrap();
    assert_eq!(ai_prompts::read(s.active().unwrap().doc.metadata.xmp.as_deref()).unwrap().len(), 5);
}

#[test]
fn prompt_history_query_is_read_only_and_rejects_invalid_params_without_a_backend() {
    let mut s = crate::session();
    assert!(s.execute("document.aiPrompts", json!({})).is_err());
    s.execute("file.new", json!({"width":8,"height":8})).unwrap();
    let revision = s.active().unwrap().revision;
    assert!(s.execute("document.aiPrompts", Value::Null).is_err());
    assert_eq!(s.execute("document.aiPrompts", json!({})).unwrap(), json!({"entries":[]}));
    assert_eq!(s.active().unwrap().revision, revision);
    assert!(!s.active().unwrap().history.can_undo());
}

pub(super) fn session(depth: u32) -> Session {
    let mut s = crate::session();
    s.execute("file.new", json!({"width":17,"height":13,"depth":depth,"background":"white"})).unwrap();
    s.ai_backend = Some(Arc::new(Solid));
    s
}

#[test]
fn prompt_translation_precedes_mask_shaping_and_reroll_reuses_result() {
    use crate::prefs::ComfyUiTranslationModel;
    use std::sync::Mutex;
    #[derive(Default)]
    struct Translator {
        models: Mutex<Vec<ComfyUiTranslationModel>>,
        prompts: Mutex<Vec<String>>,
        requests: Mutex<Vec<String>>,
    }
    impl AiBackend for Translator {
        fn available_translation_models(&self, _: &str) -> Result<Vec<ComfyUiTranslationModel>> {
            Ok(self.models.lock().unwrap().clone())
        }
        fn translate(&self, _: &str, model: ComfyUiTranslationModel, prompt: &str, _: &JobCtx) -> Result<String> {
            assert_eq!(model, ComfyUiTranslationModel::HyMt7Abliterated);
            self.prompts.lock().unwrap().push(prompt.to_owned());
            if prompt == "번역 오류" {
                return Err(EngineError::Other("translation failed".into()));
            }
            Ok("a red teapot".into())
        }
        fn generate(&self, request: &AiRequest, ctx: &JobCtx) -> Result<Rgba8Image> {
            self.requests.lock().unwrap().push(request.prompt.clone());
            Solid.generate(request, ctx)
        }
    }
    let backend = Arc::new(Translator::default());
    *backend.models.lock().unwrap() = vec![ComfyUiTranslationModel::HyMt7Abliterated];
    let mut s = session(8);
    s.ai_backend = Some(backend.clone());
    s.execute("prefs.set", json!({"path":"integrations.comfyuiTranslatePrompt","value":true})).unwrap();
    s.execute("edit.promptGenerate", json!({"prompt":"빨간 주전자"})).unwrap();
    s.execute(REGENERATE_COMMAND, json!({})).unwrap();
    assert_eq!(backend.prompts.lock().unwrap().len(), 1);
    assert_eq!(*backend.requests.lock().unwrap(), vec!["a red teapot", "a red teapot"]);
    s.execute("select.rect", json!({"x":2,"y":2,"width":5,"height":5})).unwrap();
    s.execute("edit.generativeFill", json!({"prompt":"빨간 주전자"})).unwrap();
    assert_eq!(backend.requests.lock().unwrap().last().unwrap(), &shaped_prompt(EditMode::GenerativeFill, "a red teapot"));
    s.execute("edit.generativeFill", json!({"prompt":""})).unwrap();
    assert_eq!(backend.prompts.lock().unwrap().len(), 2);
    s.execute("select.all", json!({})).unwrap();
    s.execute(REMOVE_BACKGROUND_COMMAND, json!({})).unwrap();
    assert_eq!(backend.prompts.lock().unwrap().len(), 2);
    let layers = s.active().unwrap().doc.layers.len();
    assert!(s.execute("edit.promptEdit", json!({"prompt":"번역 오류"})).is_err());
    assert_eq!(s.active().unwrap().doc.layers.len(), layers);
    backend.models.lock().unwrap().clear();
    s.execute("edit.promptEdit", json!({"prompt":"모델 없는 원문"})).unwrap();
    assert_eq!(backend.requests.lock().unwrap().last().unwrap(), "모델 없는 원문");
}

#[test]
fn english_prompts_skip_translation_and_rerolls_preserve_history_in_all_modes() {
    struct NoTranslation;
    impl AiBackend for NoTranslation {
        fn available_translation_models(&self, _: &str) -> Result<Vec<crate::prefs::ComfyUiTranslationModel>> {
            Err(EngineError::Other("English prompt must not probe translation models".into()))
        }
        fn generate(&self, request: &AiRequest, ctx: &JobCtx) -> Result<Rgba8Image> {
            Solid.generate(request, ctx)
        }
    }
    for command in ["edit.promptGenerate", "edit.promptEdit", "edit.generativeFill"] {
        for prompt in ["Draw a red teapot — please! (3:2) 😀", "…?! 123 [] ()"] {
            let mut s = session(8);
            s.ai_backend = Some(Arc::new(NoTranslation));
            s.execute("prefs.set", json!({"path":"integrations.comfyuiTranslatePrompt","value":true})).unwrap();
            if command == "edit.generativeFill" {
                s.execute("select.rect", json!({"x":2,"y":3,"width":5,"height":5})).unwrap();
            }
            s.execute(command, json!({"prompt":prompt})).unwrap();
            let before = s.active().unwrap().doc.metadata.xmp.clone();
            let history = crate::ai_prompts::read(before.as_deref()).unwrap();
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].original, prompt);
            assert!(history[0].translated.is_none());
            for _ in 0..2 {
                s.execute(REGENERATE_COMMAND, json!({})).unwrap();
                assert_eq!(s.active().unwrap().doc.metadata.xmp, before);
                assert_eq!(s.active().unwrap().doc.layers.len(), 2);
            }
            s.execute("edit.undo", json!({})).unwrap();
            assert_eq!(s.active().unwrap().doc.metadata.xmp, before);
            s.execute("edit.redo", json!({})).unwrap();
            assert_eq!(s.active().unwrap().doc.metadata.xmp, before);
        }
    }
    for prompt in ["Draw 달", "月を追加", "画一只猫", "café", "Привет"] {
        assert!(needs_translation(prompt), "{prompt}");
    }
    assert!(!needs_translation(" \n\t"));
}

#[test]
fn t2i_only_for_transparent_or_pure_white_without_partial_selection() {
    for depth in [8, 16, 32] {
        let mut s = session(depth);
        assert_eq!(contextual_mode(&s, s.active().unwrap()), EditMode::PromptGenerate);
        s.execute("select.all", json!({})).unwrap();
        assert_eq!(contextual_mode(&s, s.active().unwrap()), EditMode::PromptGenerate);
        s.execute("select.rect", json!({"x":2,"y":2,"width":5,"height":5})).unwrap();
        assert_eq!(contextual_mode(&s, s.active().unwrap()), EditMode::GenerativeFill);
        assert!(s.execute("edit.promptGenerate", json!({"prompt":"blue"})).is_err());
        s.execute("select.deselect", json!({})).unwrap();
        s.edit("one pixel", |doc, _| {
            doc.layers.first_mut().unwrap().surface_mut().unwrap().write_pixel(16, 12, &[0.0, 0.0, 0.0, 1.0]);
            Ok(())
        })
        .unwrap();
        assert_eq!(contextual_mode(&s, s.active().unwrap()), EditMode::PromptEdit);
    }
    for bg in ["transparent", "black"] {
        let mut s = crate::session();
        s.execute("file.new", json!({"width":17,"height":13,"background":bg})).unwrap();
        assert_eq!(blank_canvas(&s.active().unwrap().doc), bg == "transparent");
    }
    let mut s = session(32);
    s.edit("almost white", |doc, _| {
        let bounds = doc.bounds();
        doc.layers.first_mut().unwrap().surface_mut().unwrap().fill_rect(bounds, &[0.999, 0.999, 0.999, 1.0]);
        Ok(())
    })
    .unwrap();
    assert!(!blank_canvas(&s.active().unwrap().doc));
}

#[test]
fn t2i_canvas_size_is_exact_after_padding_and_is_not_edit_resolution_limited() {
    let mut s = session(8);
    s.execute("file.new", json!({"width":1601,"height":97,"background":"transparent"})).unwrap();
    let result = s.execute("edit.promptGenerate", json!({"prompt":"blue","seed":25})).unwrap();
    assert_eq!(result["workingSize"], json!([1632, 128]));
    let doc = &s.active().unwrap().doc;
    assert_eq!([doc.size.width, doc.size.height], [1601, 97]);
    let bounds = doc.layers.last().unwrap().surface().unwrap().content_bounds();
    assert_eq!(bounds, doc.bounds());
    assert!(s.execute("edit.promptGenerate", json!({"prompt":""})).is_err());
    s.execute("file.new", json!({"width":1,"height":20000,"background":"transparent"})).unwrap();
    assert!(s.execute("edit.promptGenerate", json!({"prompt":"blue"})).is_err());
}

#[test]
fn regeneration_keeps_source_prompt_model_mask_and_replaces_one_layer_with_undo() {
    struct Capture(Arc<std::sync::Mutex<Vec<AiRequest>>>);
    impl AiBackend for Capture {
        fn generate(&self, request: &AiRequest, _: &JobCtx) -> Result<Rgba8Image> {
            let mut calls = self.0.lock().unwrap();
            calls.push(request.clone());
            let value = if calls.len() % 2 == 1 { 35 } else { 185 };
            let mut image = request.image.clone();
            for pixel in image.pixels.as_chunks_mut::<4>().0.iter_mut() {
                pixel.copy_from_slice(&[value, 80, 120, 255]);
            }
            Ok(image)
        }
    }
    for mode in [EditMode::PromptGenerate, EditMode::PromptEdit, EditMode::GenerativeFill] {
        let mut s = session(8);
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        s.ai_backend = Some(Arc::new(Capture(calls.clone())));
        if mode == EditMode::GenerativeFill {
            s.execute("select.rect", json!({"x":2,"y":2,"width":5,"height":5})).unwrap();
        }
        s.execute("prefs.set", json!({"path":"integrations.comfyuiModel","value":"turboInt8"})).unwrap();
        let result = s.execute(mode.command(), json!({"prompt":"blue","seed":42,"steps":13})).unwrap();
        let before = s.active().unwrap().doc.clone();
        s.execute("prefs.set", json!({"path":"integrations.comfyuiModel","value":"qwenImage21"})).unwrap();
        let rerolled = s.execute(REGENERATE_COMMAND, json!({})).unwrap();
        assert_eq!(rerolled["layer"], result["layer"]);
        assert_ne!(rerolled["seed"], result["seed"]);
        assert_eq!(s.active().unwrap().doc.layers.len(), before.layers.len());
        let received = calls.lock().unwrap();
        assert_eq!(received.len(), 2);
        assert_eq!(received[0].image.pixels, received[1].image.pixels);
        assert_eq!(received[0].prompt, received[1].prompt);
        assert_eq!(received[0].steps, 13);
        assert_eq!(received[1].steps, 13);
        assert_eq!(received[1].model, crate::prefs::ComfyUiModel::TurboInt8);
        assert_eq!(received[0].mode, received[1].mode);
        drop(received);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(
            s.active().unwrap().doc.layers.last().unwrap().surface().unwrap().sample_channel(0, 0, 0),
            before.layers.last().unwrap().surface().unwrap().sample_channel(0, 0, 0)
        );
        s.execute("edit.redo", json!({})).unwrap();
        assert!(s.execute(REGENERATE_COMMAND, json!({"seed":42})).is_err());
        s.execute("select.rect", json!({"x":1,"y":1,"width":2,"height":2})).unwrap();
        assert!(s.execute(REGENERATE_COMMAND, json!({})).is_err());
    }
}

#[test]
fn sampling_steps_default_by_model_and_reject_invalid_values() {
    for model in crate::prefs::ComfyUiModel::ALL {
        let mut s = session(8);
        s.execute("prefs.set", json!({"path":"integrations.comfyuiModel","value":model.name()})).unwrap();
        for steps in [json!(0), json!(1001), json!(-1), json!(1.5), json!("8"), Value::Null] {
            assert!(s.execute("edit.promptEdit", json!({"prompt":"test","steps":steps})).is_err());
        }
        let output = s.execute("edit.promptEdit", json!({"prompt":"test"})).unwrap();
        assert_eq!(output["steps"], model.default_steps());
        let custom = s.execute("edit.promptEdit", json!({"prompt":"test","steps":6})).unwrap();
        assert_eq!(custom["steps"], 6);
    }
}

#[test]
fn regenerate_failure_preserves_previous_result_and_closed_document_drops_snapshot() {
    let mut s = session(8);
    assert!(s.execute(REGENERATE_COMMAND, json!({})).is_err());
    s.execute("edit.promptEdit", json!({"prompt":"blue"})).unwrap();
    let before = s.active().unwrap().doc.clone();
    s.ai_backend = Some(Arc::new(Fail));
    assert!(s.execute(REGENERATE_COMMAND, json!({})).is_err());
    assert!(Arc::ptr_eq(&before, &s.active().unwrap().doc));
    assert!(regeneration(&s).is_some());
    s.close(0);
    assert!(s.ai_runs.is_empty());
}

#[test]
fn preference_selects_models_for_edit_fill_and_background_removal() {
    struct Capture(Arc<std::sync::Mutex<Vec<crate::prefs::ComfyUiModel>>>);
    impl AiBackend for Capture {
        fn generate(&self, request: &AiRequest, _: &JobCtx) -> Result<Rgba8Image> {
            self.0.lock().unwrap().push(request.model);
            Ok(request.image.clone())
        }
    }
    let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut s = session(8);
    s.ai_backend = Some(Arc::new(Capture(calls.clone())));
    s.execute("prefs.set", json!({"path":"integrations.comfyuiModel","value":"turboInt8"})).unwrap();
    s.execute("edit.promptEdit", json!({"prompt":"blue"})).unwrap();
    s.execute(REMOVE_BACKGROUND_COMMAND, json!({})).unwrap();
    s.execute("select.rect", json!({"x":2,"y":2,"width":5,"height":5})).unwrap();
    s.execute("edit.generativeFill", json!({"prompt":""})).unwrap();
    s.execute("select.deselect", json!({})).unwrap();
    s.execute("prefs.set", json!({"path":"integrations.comfyuiModel","value":"qwenImage21"})).unwrap();
    s.execute("edit.promptEdit", json!({"prompt":"red"})).unwrap();
    assert_eq!(
        *calls.lock().unwrap(),
        vec![
            crate::prefs::ComfyUiModel::TurboInt8,
            crate::prefs::ComfyUiModel::TurboInt8,
            crate::prefs::ComfyUiModel::TurboInt8,
            crate::prefs::ComfyUiModel::QwenImage21
        ]
    );
}

#[test]
fn prompt_edit_adds_top_layer_preserves_original_and_undo_redo() {
    for depth in [8, 16, 32] {
        let mut s = session(depth);
        let before = s.active().unwrap().doc.clone();
        let result = s.execute("edit.promptEdit", json!({"prompt":"  배경을 파란색으로 바꿔 주세요  ","seed":7})).unwrap();
        let doc = &s.active().unwrap().doc;
        assert_eq!(doc.size, before.size);
        assert_eq!(doc.depth, before.depth);
        assert_eq!(doc.layers.len(), before.layers.len() + 1);
        assert_eq!(doc.layers.last().unwrap().id.0, result["layer"]);
        assert_eq!(doc.layers.first().unwrap().id, before.layers.first().unwrap().id);
        assert!(!doc.layers.first().unwrap().visible);
        assert!(doc.layers.last().unwrap().visible);
        assert!(doc.layers.last().unwrap().mask.is_none());
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(s.active().unwrap().doc.layers.len(), before.layers.len());
        assert!(s.active().unwrap().doc.layers.first().unwrap().visible);
        s.execute("edit.redo", json!({})).unwrap();
        assert_eq!(s.active().unwrap().doc.layers.len(), before.layers.len() + 1);
        assert!(!s.active().unwrap().doc.layers.first().unwrap().visible);
    }
}

#[test]
fn ring_is_not_all_and_fill_preserves_holes_and_feather_once() {
    let mut s = session(16);
    s.edit("Selection", |doc, _| {
        let mut mask = Surface::with_default(PixelFormat::GRAY8, &[1.0]);
        mask.write_pixel(8, 6, &[0.0]);
        mask.write_pixel(7, 6, &[0.5]);
        doc.selection = Some(mask);
        Ok(())
    })
    .unwrap();
    assert_eq!(edit_mode(&s.active().unwrap().doc), EditMode::GenerativeFill);
    let source = s.active().unwrap().doc.clone();
    s.execute("edit.generativeFill", json!({"prompt":""})).unwrap();
    let doc = &s.active().unwrap().doc;
    let layer = doc.layers.last().unwrap();
    let mask = layer.mask.as_ref().unwrap();
    assert_eq!(mask.surface.sample_channel(8, 6, 0), 0.0);
    assert_eq!(mask.surface.sample_channel(7, 6, 0), source.selection.as_ref().unwrap().sample_channel(7, 6, 0));
    assert_eq!(layer.surface().unwrap().sample_channel(7, 6, 3), 1.0);
    assert_eq!(doc.selection.as_ref().unwrap().sample_channel(8, 6, 0), 0.0);
    assert_eq!(doc.selection.as_ref().unwrap().sample_channel(7, 6, 0), source.selection.as_ref().unwrap().sample_channel(7, 6, 0));
}

#[test]
fn explicit_all_uses_prompt_edit_and_empty_prompt_removes_only_in_fill() {
    let mut s = session(8);
    s.execute("select.all", json!({})).unwrap();
    assert_eq!(edit_mode(&s.active().unwrap().doc), EditMode::PromptEdit);
    assert_eq!(shaped_prompt(EditMode::PromptEdit, "  unchanged\n "), "  unchanged\n ");
    let removal = shaped_prompt(EditMode::GenerativeFill, " \n\t");
    assert!(removal.contains("<image1> as the original image"));
    assert!(removal.contains("white region indicated by <image2>"));
    assert!(removal.contains("translucent overlays"));
    assert!(!removal.contains("bright-green"));
    assert!(shaped_prompt(EditMode::GenerativeFill, "달을 추가").contains("달을 추가"));
    assert!(s.execute("edit.generativeFill", json!({"prompt":""})).is_err());
}

#[test]
fn padding_keeps_rgb_under_transparent_mask_and_restores_original_size() {
    let mut s = session(8);
    s.execute("select.rect", json!({"x":2,"y":3,"width":4,"height":5})).unwrap();
    let prepared = prepare(&s.active().unwrap().doc, EditMode::GenerativeFill, &JobCtx::new()).unwrap();
    assert_eq!(prepared.region.content_size, [17, 13]);
    assert_eq!([prepared.image.width, prepared.image.height], [32, 32]);
    let px = |x: usize, y: usize| &prepared.image.pixels[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4];
    assert_eq!(px(3, 4), [255, 255, 255, 0]);
    assert_eq!(px(0, 0), [255, 255, 255, 255]);
    assert_eq!(px(31, 31)[3], 255);
    s.execute("edit.generativeFill", json!({"prompt":""})).unwrap();
    assert_eq!(s.active().unwrap().doc.size.width, 17);
}

#[test]
fn selection_identity_survives_a_pixel_edit_and_detects_selection_change() {
    let mut s = session(8);
    s.execute("select.rect", json!({"x":0,"y":0,"width":5,"height":5})).unwrap();
    let signature = selection_signature(&s.active().unwrap().doc);
    let retained = s.active().unwrap().doc.selection.clone();
    s.execute("layer.new.layer", json!({})).unwrap();
    assert_eq!(signature, selection_signature(&s.active().unwrap().doc));
    s.execute("select.rect", json!({"x":0,"y":0,"width":6,"height":5})).unwrap();
    assert_ne!(signature, selection_signature(&s.active().unwrap().doc));
    drop(retained);
}

#[test]
fn malformed_requests_do_not_edit_or_call_a_server() {
    let mut s = session(8);
    let revision = s.active().unwrap().revision;
    for params in [
        Value::Null,
        json!([]),
        json!({}),
        json!({"prompt":3}),
        json!({"prompt":""}),
        json!({"prompt":"x","seed":-1}),
        json!({"prompt":"x","name":false}),
        json!({"prompt":"x".repeat(MAX_PROMPT_BYTES+1)}),
    ] {
        assert!(s.execute("edit.promptEdit", params).is_err());
        assert_eq!(s.active().unwrap().revision, revision);
    }
    s.ai_backend = None;
    assert!(s.execute("edit.promptEdit", json!({"prompt":"x"})).is_err());
    assert_eq!(s.active().unwrap().revision, revision);
}

#[test]
fn gray_cmyk_and_lab_keep_their_depth_and_document_profile() {
    for mode in [ColorMode::Grayscale, ColorMode::Cmyk, ColorMode::Lab] {
        for depth in [SampleType::U8, SampleType::U16, SampleType::F32] {
            let mut s = session(8);
            s.edit("Mode", |doc, _| {
                doc.mode = mode;
                doc.depth = depth;
                Ok(())
            })
            .unwrap();
            s.execute("edit.promptEdit", json!({"prompt":"a change"})).unwrap();
            let doc = &s.active().unwrap().doc;
            assert_eq!(doc.mode, mode);
            assert_eq!(doc.depth, depth);
            assert_eq!(doc.layers.last().unwrap().surface().unwrap().format(), PixelFormat::new(mode, depth, true));
            s.execute("select.rect", json!({"x":2,"y":2,"width":5,"height":5})).unwrap();
            s.execute("edit.generativeFill", json!({"prompt":"a change"})).unwrap();
            let doc = &s.active().unwrap().doc;
            assert_eq!(doc.mode, mode);
            assert_eq!(doc.depth, depth);
            assert_eq!(doc.layers.last().unwrap().surface().unwrap().format(), PixelFormat::new(mode, depth, true));
        }
    }
}

pub(super) struct Fail;
impl AiBackend for Fail {
    fn generate(&self, _: &AiRequest, _: &JobCtx) -> Result<Rgba8Image> {
        Err(EngineError::Other("mock failure".into()))
    }
}

struct Transparent;
impl AiBackend for Transparent {
    fn generate(&self, request: &AiRequest, _: &JobCtx) -> Result<Rgba8Image> {
        assert_eq!(request.image.pixels.get(..4), Some([255, 255, 255, 255].as_slice()));
        assert_eq!(request.prompt, REMOVE_BACKGROUND_PROMPT);
        assert_eq!(request.mode, EditMode::PromptEdit);
        assert!(!request.removal);
        let mut image = request.image.clone();
        for p in image.pixels.as_chunks_mut::<4>().0.iter_mut() {
            p.copy_from_slice(&[60, 120, 180, 0]);
        }
        Ok(image)
    }
}

#[test]
fn empty_background_mask_preserves_all_source_roots() {
    for depth in [8, 16, 32] {
        let mut s = session(depth);
        s.execute("layer.new.layer", json!({"name":"Visible overlay"})).unwrap();
        s.execute("layer.new.layer", json!({"name":"Already hidden"})).unwrap();
        s.edit("Hide", |d, _| {
            d.layers.last_mut().unwrap().visible = false;
            Ok(())
        })
        .unwrap();
        let before = s.active().unwrap().doc.clone();
        let visibility: Vec<_> = before.layers.iter().map(|l| l.visible).collect();
        s.ai_backend = Some(Arc::new(Transparent));
        assert!(s.execute(REMOVE_BACKGROUND_COMMAND, json!({})).is_err());
        let doc = &s.active().unwrap().doc;
        assert_eq!(doc.layers.len(), before.layers.len());
        assert_eq!(doc.layers.iter().map(|l| l.visible).collect::<Vec<_>>(), visibility);
        assert_eq!(doc.layers.first().unwrap().surface().unwrap().pixel(0, 0), before.layers.first().unwrap().surface().unwrap().pixel(0, 0));
        assert!(doc.layers.last().unwrap().mask.is_none());
    }
}

#[test]
fn failed_background_removal_does_not_hide_sources() {
    let mut s = session(8);
    s.ai_backend = Some(Arc::new(Fail));
    for p in [Value::Null, json!({"seed":-1}), json!({})] {
        assert!(s.execute(REMOVE_BACKGROUND_COMMAND, p).is_err());
        assert!(s.active().unwrap().doc.layers.first().unwrap().visible);
        assert_eq!(s.active().unwrap().doc.layers.len(), 1);
    }
}

struct CheckRemovalIntent(bool);
impl AiBackend for CheckRemovalIntent {
    fn generate(&self, request: &AiRequest, ctx: &JobCtx) -> Result<Rgba8Image> {
        assert_eq!(request.removal, self.0);
        if self.0 {
            assert!(request.prompt.contains("remove the existing content only in the white region indicated by <image2>"));
        } else if request.mode == EditMode::GenerativeFill {
            assert!(request.prompt.contains("white region indicated by <image2>"));
        }
        Solid.generate(request, ctx)
    }
}

#[test]
fn only_empty_fill_prompts_choose_the_removal_instruction() {
    let mut s = session(8);
    s.execute("select.rect", json!({"x":2,"y":3,"width":4,"height":5})).unwrap();
    for prompt in ["", " \n\t", "달을 추가"] {
        s.ai_backend = Some(Arc::new(CheckRemovalIntent(prompt.trim().is_empty())));
        s.execute("edit.generativeFill", json!({"prompt":prompt})).unwrap();
    }
    s.execute("select.deselect", json!({})).unwrap();
    s.ai_backend = Some(Arc::new(CheckRemovalIntent(false)));
    s.execute("edit.promptEdit", json!({"prompt":"change the image"})).unwrap();
}

#[test]
fn backend_failure_leaves_document_and_selection_unchanged() {
    let mut s = session(8);
    s.ai_backend = Some(Arc::new(Fail));
    let revision = s.active().unwrap().revision;
    assert!(s.execute("edit.promptEdit", json!({"prompt":"change"})).is_err());
    assert_eq!(revision, s.active().unwrap().revision);
    assert_eq!(s.active().unwrap().doc.layers.len(), 1);
    assert!(s.active().unwrap().doc.layers.first().unwrap().visible);
}

#[test]
fn background_completion_returns_to_the_original_document() {
    let mut s = session(8);
    let original = s.active().unwrap().doc.id;
    let crate::jobs::Started::Job(job) = s.start("edit.promptEdit", json!({"prompt":"change"})).unwrap() else { panic!("expected background job") };
    assert!(s.execute("edit.fill", json!({"color":"#ff0000"})).is_err());
    s.execute("file.new", json!({"width":3,"height":3})).unwrap();
    let other = s.active().unwrap().doc.id;
    s.wait_job(job).unwrap();
    assert_eq!(s.active().unwrap().doc.id, other);
    assert_eq!(s.documents().iter().find(|d| d.doc.id == original).unwrap().doc.layers.len(), 2);
    assert_eq!(s.active().unwrap().doc.layers.len(), 1);
}

#[test]
fn cancelling_a_background_edit_never_applies_its_layer() {
    let mut s = session(8);
    let crate::jobs::Started::Job(job) = s.start("edit.promptEdit", json!({"prompt":"change"})).unwrap() else { panic!("expected background job") };
    assert!(s.cancel_job(job));
    for _ in 0..10 {
        s.poll_jobs();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(s.active().unwrap().doc.layers.len(), 1);
    assert!(!s.active().unwrap().history.can_undo());
}

#[test]
fn empty_selection_is_equivalent_to_no_selection() {
    let mut s = session(8);
    s.edit("Empty selection", |d, _| {
        d.selection = Some(Surface::new(PixelFormat::GRAY8));
        Ok(())
    })
    .unwrap();
    assert_eq!(edit_mode(&s.active().unwrap().doc), EditMode::PromptEdit);
}

struct DriftRemoval;
impl AiBackend for DriftRemoval {
    fn generate(&self, request: &AiRequest, ctx: &JobCtx) -> Result<Rgba8Image> {
        ctx.check()?;
        let mut image = request.image.clone();
        for pixel in image.pixels.as_chunks_mut::<4>().0.iter_mut() {
            pixel.copy_from_slice(&[96, 128, 160, 255]);
        }
        // A new texture detail must survive result application.
        let offset = (6 * image.width as usize + 6) * 4;
        image.pixels.get_mut(offset..offset + 4).unwrap().copy_from_slice(&[104, 128, 160, 255]);
        Ok(image)
    }
}

#[test]
fn fill_preserves_generated_rgb_and_texture_without_photometric_correction() {
    for depth in [8, 16, 32] {
        for (x, y) in [(2, 2), (0, 0)] {
            let mut s = crate::session();
            s.execute("file.new", json!({"width":64,"height":64,"depth":depth,"background":"#406080"})).unwrap();
            s.execute("select.rect", json!({"x":x,"y":y,"width":10,"height":8})).unwrap();
            s.edit("white selection fixture", |doc, _| {
                let bounds = doc.selection.as_ref().unwrap().content_bounds();
                doc.layers[0].surface_mut().unwrap().fill_rect(bounds, &[1.0; 4]);
                Ok(())
            })
            .unwrap();
            let before = s.active().unwrap().doc.clone();
            s.ai_backend = Some(Arc::new(DriftRemoval));
            s.execute("edit.generativeFill", json!({"prompt":""})).unwrap();
            let doc = &s.active().unwrap().doc;
            let rendered = photocraft_compose::render(doc, doc.bounds());
            let background = rendered.px[5 * 64 + 5];
            let texture = rendered.px[6 * 64 + 6];
            for (actual, expected) in background.iter().take(3).zip([96.0, 128.0, 160.0]) {
                assert!((*actual - expected / 255.0).abs() < 2.0 / 255.0, "{depth}: {background:?}");
            }
            assert!((texture[0] - background[0] - 8.0 / 255.0).abs() < 2.0 / 255.0);
            let outside = Rect::new(50, 50, 64, 64);
            assert_eq!(photocraft_compose::render(doc, outside).px, photocraft_compose::render(&before, outside).px);
            assert_eq!(doc.layers.first().unwrap().surface().unwrap().pixel(5, 5), before.layers.first().unwrap().surface().unwrap().pixel(5, 5));
            s.execute("edit.undo", json!({})).unwrap();
            assert_eq!(s.active().unwrap().doc.layers.len(), before.layers.len());
        }
    }
}

#[test]
fn fill_result_rejects_invalid_geometry_buffers_and_cancel() {
    let mut s = session(8);
    s.execute("select.all", json!({})).unwrap();
    let input = prepare(&s.active().unwrap().doc, EditMode::GenerativeFill, &JobCtx::new()).unwrap();
    let generated = Solid
        .generate(
            &AiRequest {
                image: input.image.clone(),
                reference: None,
                guide: None,
                alpha_sampling: None,
                prompt: "".into(),
                mode: EditMode::GenerativeFill,
                removal: true,
                endpoint: "".into(),
                seed: 1,
                model: crate::prefs::ComfyUiModel::default(),
                custom_model: None,
                text_encoder: crate::ai_models::DEFAULT_ENCODER.into(),
                cfg: 1.0,
                negative_prompt: String::new(),
                turbo: false,
                steps: 25,
            },
            &JobCtx::new(),
        )
        .unwrap();
    let doc = &s.active().unwrap().doc;
    let apply = |image: &Rgba8Image, region: &EditRegion, ctx: &JobCtx| result_layer(doc, image, region, "test", EditMode::GenerativeFill, ctx);
    let layer = apply(&generated, &input.region, &JobCtx::new()).unwrap();
    assert!((layer.surface().unwrap().sample_channel(0, 0, 0) - 40.0 / 255.0).abs() < 1e-6);
    let mut invalid = input.region.clone();
    invalid.content_size = [0, 13];
    assert!(apply(&generated, &invalid, &JobCtx::new()).is_err());
    invalid = input.region.clone();
    invalid.mask = None;
    assert!(apply(&generated, &invalid, &JobCtx::new()).is_err());
    let mut malformed = generated.clone();
    malformed.pixels.pop();
    assert!(apply(&malformed, &input.region, &JobCtx::new()).is_err());
    let absurd = Rgba8Image { width: u32::MAX, height: u32::MAX, pixels: Vec::new() };
    assert!(apply(&absurd, &input.region, &JobCtx::new()).is_err());
    let ctx = JobCtx::new();
    ctx.cancel();
    assert!(matches!(apply(&generated, &input.region, &ctx), Err(EngineError::Cancelled)));
}
