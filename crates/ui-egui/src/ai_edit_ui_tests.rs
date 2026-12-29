use super::*;
use photocraft_engine::ai_cmds::{AiBackend, AiRequest, reference};
use photocraft_engine::jobs::JobCtx;
use photocraft_raster::Rgba8Image;
use std::sync::Arc;

pub(crate) struct Echo;
impl AiBackend for Echo {
    fn generate(&self, r: &AiRequest, ctx: &JobCtx) -> photocraft_engine::Result<Rgba8Image> {
        ctx.check()?;
        Ok(r.image.clone())
    }
}
fn app() -> Box<PhotocraftApp> {
    app_with(Default::default())
}
fn app_with(services: crate::Services) -> Box<PhotocraftApp> {
    let mut s = photocraft_engine::Session::new();
    s.ai_backend = Some(Arc::new(Echo));
    let mut app = PhotocraftApp::new(s, services);
    app.run("file.new", json!({"width":3000,"height":1800,"background":"#809090"})).unwrap();
    app
}

#[test]
fn resize_dialog_cancel_confirm_and_stale_document_are_automatable() {
    let mut app = app();
    let old = app.session.active().unwrap().doc.size;
    let reply = app.run("edit.promptEdit", json!({"prompt":"change","steps":4})).unwrap();
    let id = app.framework.dialogs.stack().top().unwrap();
    assert_eq!(reply["dialog"], json!(id.value()));
    assert_eq!(app.session.active().unwrap().doc.size, old);
    crate::dialogs::testing::cancel(&mut app, id).unwrap();
    assert!(app.ui.ai.open);
    assert!(!app.session.active().unwrap().history.can_undo());
    let reply = app.run("edit.promptEdit", json!({"prompt":"change","steps":4})).unwrap();
    let id = app.framework.dialogs.stack().top().unwrap();
    assert_eq!(reply["dialog"], json!(id.value()));
    crate::dialogs::testing::confirm(&mut app, id).unwrap();
    assert!(app.session.active().unwrap().doc.size.width < old.width);
    app.run("edit.undo", json!({})).unwrap();
    assert_eq!(app.session.active().unwrap().doc.size, old);
    let reply = app.run("edit.promptEdit", json!({"prompt":"change"})).unwrap();
    app.run("file.new", json!({"width":64,"height":64})).unwrap();
    let id = app.framework.dialogs.stack().top().unwrap();
    assert_eq!(reply["dialog"], json!(id.value()));
    let result = crate::dialogs::testing::confirm(&mut app, id);
    assert!(result.is_err() || app.ui.status_error);
    assert_eq!(app.session.active().unwrap().doc.layers.len(), 1);
}

#[test]
fn existing_file_picker_attaches_reference_without_opening_a_document() {
    let mut reference_doc = photocraft_engine::Session::new();
    reference_doc.execute("file.new", json!({"width":32,"height":32,"background":"#c08030"})).unwrap();
    let png = photocraft_io::export(&reference_doc.active().unwrap().doc, "ref.png", &Default::default()).unwrap().bytes;
    let files = Arc::new(craft::host::ScriptedFiles::answering([craft::host::Picked::Contents(vec![("ref.png".into(), png)])]));
    let mut app = app_with(crate::Services { files: Some(files.clone()), ..Default::default() });
    let count = app.session.documents().len();
    let revision = app.session.active().unwrap().revision;
    app.run(reference::SET, json!({})).unwrap();
    app.poll_file_dialog();
    app.poll_file_dialog();
    let requests = files.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].kind, craft::host::PickKind::Open);
    assert!(requests[0].filters.iter().any(|f| f.extensions.iter().any(|ext| ext == "avif")));
    crate::ai_edit_ui::sync_reference(&mut app);
    assert_eq!(app.session.documents().len(), count);
    assert_eq!(app.session.active().unwrap().revision, revision);
    assert_eq!(app.ui.ai.reference.as_ref().unwrap()["name"], "ref.png");
    app.run(reference::CLEAR, json!({})).unwrap();
    crate::ai_edit_ui::sync_reference(&mut app);
    assert!(app.ui.ai.reference.is_none());
}

#[test]
fn avif_reference_uses_existing_decoder_and_preserves_alpha() {
    if !photocraft_codecs::caps(photocraft_codecs::Format::Avif).read {
        return;
    }
    let bytes = include_bytes!("../../codecs/tests/data/avif/rgba.avif").to_vec();
    let files = Arc::new(craft::host::ScriptedFiles::answering([craft::host::Picked::Contents(vec![("reference.avif".into(), bytes)])]));
    let mut app = app_with(crate::Services { files: Some(files), ..Default::default() });
    app.run(reference::SET, json!({})).unwrap();
    app.poll_file_dialog();
    app.poll_file_dialog();
    let reference = reference::current(&app.session).unwrap();
    assert_eq!(reference.name, "reference.avif");
    assert_eq!(reference.content, [32, 16]);
    let alpha = |x: usize| reference.image.pixels[(8 * reference.image.width as usize + x) * 4 + 3];
    assert_eq!(alpha(8), 255);
    assert!((126..=130).contains(&alpha(24)));
}
