//! Decoded music, actual touch widgets, local model work, and native audition.
use super::*;
use crate::runtime::ModalInput;
use macroquad::miniquad::{EventHandler, TouchPhase};
use phistudio_audio::stems::Profile;
use phistudio_core::StemSeparation;
use serde_json::{Value, json};
use std::{fs, path::Path};

struct Session<'a> {
    gui: &'a mut Gui,
    app: &'a mut Workbench,
    preview: &'a mut Preview,
    modal: ModalInput,
}

impl Session<'_> {
    async fn frame(&mut self, target: &str) -> Result<(Rect, f32)> {
        if self.modal.update(self.app) {
            self.gui.cancel_input();
        }
        self.app.audio_guide.update_preview(
            self.preview,
            self.app.session,
            self.app.asset_revision,
            self.app.project_options.music.as_deref(),
            &self.app.options.audio_guide,
        );
        let mut hit = (Rect::NOTHING, 1.);
        paint_observed(self.gui, self.app, self.preview, 220., |ctx| {
            hit.0 = ctx
                .data_mut(|data| data.get_temp(Id::unique(target)))
                .unwrap_or(Rect::NOTHING);
            hit.1 = ctx.pixels_per_point();
            if !ctx.viewport_rect().contains_rect(hit.0) {
                hit.0 = Rect::NOTHING;
            }
        })?;
        next_frame().await;
        Ok(hit)
    }

    async fn tap(&mut self, name: &str) -> Result<()> {
        let (mut rect, mut scale) = self.frame(name).await?;
        for _ in 0..4 {
            (rect, scale) = self.frame(name).await?;
        }
        ensure!(
            rect.is_positive(),
            "Stem control {name} is offscreen at {scale}×"
        );
        let point = rect.center();
        for phase in [TouchPhase::Started, TouchPhase::Ended] {
            EventHandler::touch_event(
                self.gui,
                unsafe { get_internal_gl() }.quad_context,
                phase,
                1,
                point.x * scale,
                point.y * scale,
                get_time(),
            );
            self.frame(name).await?;
        }
        Ok(())
    }

    async fn choice(&mut self, menu: &str, name: &str) -> Result<()> {
        self.tap(menu).await?;
        self.tap(name).await
    }

    fn report(&self) -> Value {
        self.app.audio_guide.probe_report()
    }

    async fn wait(&mut self, accepted: impl Fn(&Value) -> bool) -> Result<Value> {
        let deadline = get_time() + 90.;
        loop {
            self.frame("").await?;
            let report = self.report();
            ensure!(
                report["stem_separation"]["error"].is_null(),
                "Stem workflow failed: {}",
                report["stem_separation"]
            );
            if accepted(&report) {
                return Ok(report);
            }
            ensure!(
                get_time() < deadline,
                "Timed out waiting for stem workflow: {}",
                report["stem_separation"]
            );
        }
    }
}

pub(super) async fn run(
    gui: &mut Gui,
    app: &mut Workbench,
    preview: &mut Preview,
    out: &Path,
) -> Result<()> {
    let root = tempfile::tempdir()?;
    let model_source = PathBuf::from(
        std::env::var_os("PHISTUDIO_STEM_MODEL_DIR")
            .ok_or_else(|| anyhow::anyhow!("Missing model fixture directory"))?,
    );
    let download = std::env::var_os("PHISTUDIO_STEM_TEST_DOWNLOAD").is_some();
    let cache = root.path().join("audio-stems-v1/open-unmix");
    fs::create_dir_all(&cache)?;
    for profile in [Profile::Vocals, Profile::FourStems] {
        if download && profile == Profile::Vocals {
            continue;
        }
        for model in profile.checkpoints() {
            fs::copy(model_source.join(model.file), cache.join(model.file))?;
        }
    }
    let music = if let Some(path) = std::env::var_os("PHISTUDIO_STEM_TEST_AUDIO") {
        let path = PathBuf::from(path);
        let suffix = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("wav");
        let name = format!("music.{suffix}");
        fs::copy(path, root.path().join(&name))?;
        name
    } else {
        fs::write(root.path().join("music.wav"), super::audio::wav())?;
        "music.wav".to_owned()
    };
    let chart = root.path().join("chart.json");
    let document = app.editor.document().clone();
    phistudio_core::save_chart(&document, &chart)?;
    fs::write(
        root.path().join("info.yml"),
        format!("chart: chart.json\nmusic: {music}\n"),
    )?;
    app.replace_document(document.clone(), Some(chart), Some(root.path().to_owned()));
    app.audio_guide
        .set_storage_root(Some(root.path().to_owned()));
    preview
        .replace_chart(
            app.editor.document(),
            app.asset_root(),
            &app.project_options,
        )
        .await?;
    app.options.language = Language::Russian;
    app.options.audio_guide.waveform = true;
    app.options.audio_guide.attacks = true;
    app.audio_guide.show = true;
    let revision = app.editor.revision();
    let frames = preview
        .analysis_music()
        .ok_or_else(|| anyhow::anyhow!("Missing native music"))?
        .frame_count();
    let mut session = Session {
        gui,
        app,
        preview,
        modal: ModalInput::default(),
    };
    session.wait(|report| report["ready"] == true).await?;
    session
        .choice("stem-model", "UMX · Vocals and accompaniment")
        .await?;
    ensure!(session.app.options.audio_guide.separation == StemSeparation::Vocals);
    session.tap("stem-separate").await?;
    session.tap("stem-cancel").await?;
    ensure!(session.report()["stem_separation"]["canceled"] == true);
    session.tap("stem-separate").await?;
    session
        .wait(|report| report["stem_separation"]["available"] == 2)
        .await?;
    let model = &Profile::Vocals.checkpoints()[0];
    model.read(fs::File::open(cache.join(model.file))?)?;

    session.choice("stem-source", "Vocals").await?;
    let vocals = session
        .wait(|report| report["stem_separation"]["selected"] == "Vocals" && report["ready"] == true)
        .await?;
    ensure!(vocals["waveform_bytes"].as_u64().unwrap_or_default() > 0);
    ensure!(
        vocals["markers"]
            .as_array()
            .is_some_and(|notes| !notes.is_empty())
    );
    let audio_available = session.preview.playback_report()["audio_available"] == true;
    if audio_available {
        session.preview.set_playback_rate(0.25)?;
        session.preview.set_playback(0.5, true, true)?;
        let state = session.preview.playback_report();
        ensure!(state["stem_audition"] == true && state["playing"] == true);
        session.preview.set_playback(0.5, false, true)?;
    }
    paint(session.gui, session.app, session.preview, 220.)?;
    super::read_framebuffer().export_png(out.join("vocals-mobile.png").to_str().unwrap());
    session.choice("stem-source", "Original music").await?;
    session.frame("").await?;
    ensure!(session.preview.playback_report()["stem_audition"] == false);

    session.choice("stem-model", "UMX-HQ · Four stems").await?;
    session.tap("stem-separate").await?;
    session
        .wait(|report| report["stem_separation"]["available"] == 4)
        .await?;
    session.choice("stem-source", "Drums").await?;
    let drums = session
        .wait(|report| report["stem_separation"]["selected"] == "Drums" && report["ready"] == true)
        .await?;
    ensure!(drums["markers"] != vocals["markers"]);
    session.choice("stem-model", "Separation off").await?;
    session.frame("").await?;
    ensure!(session.preview.playback_report()["stem_audition"] == false);
    ensure!(session.report()["stem_separation"]["available"] == 0);
    ensure!(session.preview.analysis_music().unwrap().frame_count() == frames);
    ensure!(
        session.app.editor.revision() == revision
            && session.app.editor.document().as_json() == document.as_json()
    );
    fs::write(
        out.join("stem-result.json"),
        serde_json::to_vec_pretty(&json!({
            "pass": true, "touch": true, "download": download, "cancellation": true,
            "native_audition": audio_available, "original_music_preserved": true,
            "chart_unchanged": true, "vocals_attacks": vocals["markers"].as_array().unwrap().len(),
            "drum_attacks": drums["markers"].as_array().unwrap().len(),
            "framebuffer": [screen_width(), screen_height()],
        }))?,
    )?;
    Ok(())
}
