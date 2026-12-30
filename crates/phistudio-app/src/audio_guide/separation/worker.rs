use super::super::worker::Source;
use crate::media::MediaFile;
use anyhow::{Context, Result, ensure};
use phistudio_audio::{
    Control,
    stems::{self, Checkpoint, Profile, SAMPLE_RATE, spectrum},
};
use phistudio_prpr::{ResourceAudioClip, ResourceAudioFrame};
use std::{
    fs::{self, File},
    future::Future,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::Duration,
};

pub(super) struct ResultSet {
    pub profile: Profile,
    pub tracks: Vec<Arc<Track>>,
}

pub(super) struct Track {
    file: File,
    frames: usize,
}
pub(in crate::audio_guide) struct Spectrum {
    pub step: f64,
    pub rows: Vec<spectrum::Row>,
}

pub(super) enum Task {
    Separate {
        source: Source,
        profile: Profile,
        root: PathBuf,
        preparing: Arc<AtomicBool>,
    },
    Import {
        file: MediaFile,
        duration: f64,
    },
    Mix {
        tracks: Vec<Arc<Track>>,
        frames: usize,
    },
    Spectra {
        tracks: Vec<Arc<Track>>,
    },
}

pub(super) enum Outcome {
    Separated(Arc<ResultSet>),
    Imported(String, Arc<Track>),
    Mixed(ResourceAudioClip),
    Spectra(Vec<Spectrum>),
}

pub(super) struct Request {
    pub serial: u64,
    pub control: Control,
    pub task: Task,
}

pub(super) struct Worker {
    pub requests: SyncSender<Request>,
    pub replies: Receiver<(u64, Result<Outcome>)>,
}

impl Worker {
    pub fn spawn() -> Result<Self> {
        let (requests, queue) = mpsc::sync_channel::<Request>(1);
        let (results, replies) = mpsc::channel();
        std::thread::Builder::new()
            .name("stem-separation".into())
            .spawn(move || {
                while let Ok(request) = queue.recv() {
                    let result = run(request.task, &request.control);
                    if results.send((request.serial, result)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self { requests, replies })
    }
}

fn run(task: Task, control: &Control) -> Result<Outcome> {
    control.check()?;
    match task {
        Task::Separate {
            source,
            profile,
            root,
            preparing,
        } => {
            let frames = stems::output_frames(&source)?;
            fs::create_dir_all(&root)?;
            let _lease = phistudio_core::storage_cleanup::Session::open(
                root.parent().context("Missing model workspace")?,
            )?;
            let model_dir = root.join("open-unmix");
            fs::create_dir_all(&model_dir)?;
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(prepare_models(&model_dir, profile, control))?;
            control.progress.store(0, Ordering::Relaxed);
            preparing.store(false, Ordering::Release);
            let mut files = (0..profile.stems().len())
                .map(|_| tempfile::tempfile_in(&root).map(BufWriter::new))
                .collect::<std::io::Result<Vec<_>>>()?;
            let mut bytes = Vec::new();
            stems::separate(&source, profile, &model_dir, control, |block| {
                for (writer, samples) in files.iter_mut().zip(block) {
                    control.check()?;
                    bytes.clear();
                    for [left, right] in samples {
                        bytes.extend_from_slice(&left.to_le_bytes());
                        bytes.extend_from_slice(&right.to_le_bytes());
                    }
                    writer.write_all(&bytes)?;
                }
                Ok(())
            })?;
            let files = files
                .into_iter()
                .map(|writer| {
                    let file = writer.into_inner().map_err(|error| error.into_error())?;
                    ensure!(
                        file.metadata()?.len() == frames as u64 * 8,
                        "Incomplete separated audio"
                    );
                    Ok(Arc::new(Track { file, frames }))
                })
                .collect::<Result<_>>()?;
            control.check()?;
            Ok(Outcome::Separated(Arc::new(ResultSet {
                profile,
                tracks: files,
            })))
        }
        Task::Import { file, duration } => {
            let clip = phistudio_prpr::inspect_media(file.path(), file.name())?
                .audio
                .context("Choose an audio file")?;
            let frames = frames_for(duration.min(clip.length()));
            let mut writer = BufWriter::new(tempfile::tempfile()?);
            for index in 0..frames {
                if index % 4096 == 0 {
                    control.check()?;
                }
                let ResourceAudioFrame(left, right) = clip
                    .sample(index as f64 / f64::from(SAMPLE_RATE))
                    .unwrap_or(ResourceAudioFrame(0., 0.));
                ensure!(
                    left.is_finite() && right.is_finite(),
                    "Invalid stem samples"
                );
                writer.write_all(&left.to_le_bytes())?;
                writer.write_all(&right.to_le_bytes())?;
            }
            let track = Track {
                file: writer.into_inner().map_err(|error| error.into_error())?,
                frames,
            };
            Ok(Outcome::Imported(file.name().to_owned(), Arc::new(track)))
        }
        Task::Mix { tracks, frames } => Ok(Outcome::Mixed(mix(&tracks, frames, control)?)),
        Task::Spectra { tracks } => {
            let mut sampler = spectrum::SpectrumSampler::default();
            let spectra = tracks
                .iter()
                .map(|track| track.spectrum(&mut sampler, control))
                .collect::<Result<_>>()?;
            Ok(Outcome::Spectra(spectra))
        }
    }
}

async fn prepare_models(directory: &Path, profile: Profile, control: &Control) -> Result<()> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .user_agent(concat!(
            "PhiStudio-Rust/",
            env!("CARGO_PKG_VERSION"),
            " (+https://github.com/BigCamper68/PhiStudio-Rust)"
        ))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(300))
        .build()?;
    let specs = profile.checkpoints();
    for (i, spec) in specs.iter().enumerate() {
        control.check()?;
        let path = directory.join(spec.file);
        if File::open(&path)
            .ok()
            .is_some_and(|file| spec.read(file).is_ok())
        {
            control
                .progress
                .store(((i + 1) * 1000 / specs.len()) as u32, Ordering::Relaxed);
            continue;
        }
        download(&client, directory, spec, control, (i, specs.len())).await?;
    }
    Ok(())
}

async fn download(
    client: &reqwest::Client,
    directory: &Path,
    spec: &Checkpoint,
    control: &Control,
    position: (usize, usize),
) -> Result<()> {
    let mut response = while_current(client.get(spec.url).send(), control)
        .await
        .and_then(|response| response.error_for_status().map_err(Into::into))
        .context("Could not download separation model")?;
    ensure!(
        response
            .content_length()
            .is_none_or(|bytes| bytes == spec.bytes as u64),
        "Unexpected model download size"
    );
    let mut pending = tempfile::Builder::new()
        .prefix(".phistudio-download-")
        .tempfile_in(directory)?;
    let mut received = 0;
    while let Some(chunk) = while_current(response.chunk(), control).await? {
        control.check()?;
        received += chunk.len();
        ensure!(received <= spec.bytes, "Unexpected model download size");
        pending.write_all(&chunk)?;
        let percent = (position.0 * 1000 + (received as u64 * 1000 / spec.bytes as u64) as usize)
            / position.1;
        control.progress.store(percent as u32, Ordering::Relaxed);
    }
    pending.rewind()?;
    spec.read(&mut pending)?;
    control.check()?;
    pending.as_file().sync_all()?;
    pending.persist(directory.join(spec.file))?;
    Ok(())
}

async fn while_current<T>(
    operation: impl Future<Output = reqwest::Result<T>>,
    control: &Control,
) -> Result<T> {
    let mut operation = std::pin::pin!(operation);
    loop {
        control.check()?;
        if let Ok(result) =
            tokio::time::timeout(Duration::from_millis(100), operation.as_mut()).await
        {
            return Ok(result?);
        }
    }
}

pub(super) fn frames_for(duration: f64) -> usize {
    (duration * f64::from(SAMPLE_RATE)).round().max(1.) as usize
}

impl Track {
    fn spectrum(
        &self,
        sampler: &mut spectrum::SpectrumSampler,
        control: &Control,
    ) -> Result<Spectrum> {
        let mut file = self.file.try_clone()?;
        let step = (spectrum::WINDOW / 2).max(self.frames.div_ceil(spectrum::MAX_ROWS));
        let mut rows = Vec::with_capacity(self.frames.div_ceil(step));
        let mut buffer = [0; spectrum::WINDOW * 8];
        let mut pcm = [[0.; 2]; spectrum::WINDOW];
        for start in (0..self.frames).step_by(step) {
            control.check()?;
            let count = (self.frames - start).min(spectrum::WINDOW);
            file.seek(SeekFrom::Start(start as u64 * 8))?;
            file.read_exact(&mut buffer[..count * 8])?;
            for (frame, &[a, b, c, d, e, f, g, h]) in pcm.iter_mut().zip(buffer.as_chunks::<8>().0)
            {
                *frame = [
                    f32::from_le_bytes([a, b, c, d]),
                    f32::from_le_bytes([e, f, g, h]),
                ];
            }
            rows.push(sampler.row(&pcm[..count]));
        }
        Ok(Spectrum {
            step: step as f64 / f64::from(SAMPLE_RATE),
            rows,
        })
    }
}

fn mix(tracks: &[Arc<Track>], count: usize, control: &Control) -> Result<ResourceAudioClip> {
    let mut frames = Vec::new();
    frames
        .try_reserve_exact(count)
        .context("Not enough memory to audition stems")?;
    frames.resize(count, ResourceAudioFrame(0., 0.));
    let mut buffer = [0; 32 * 1024];
    for track in tracks {
        let mut file = track.file.try_clone()?;
        file.rewind()?;
        for output in frames[..track.frames.min(count)].chunks_mut(buffer.len() / 8) {
            control.check()?;
            file.read_exact(&mut buffer[..output.len() * 8])?;
            for (frame, &[a, b, c, d, e, f, g, h]) in
                output.iter_mut().zip(buffer.as_chunks::<8>().0)
            {
                frame.0 += f32::from_le_bytes([a, b, c, d]);
                frame.1 += f32::from_le_bytes([e, f, g, h]);
            }
        }
    }
    let mut peak = 1_f32;
    for block in frames.chunks(8192) {
        control.check()?;
        for frame in block {
            peak = peak.max(frame.0.abs()).max(frame.1.abs());
        }
    }
    if peak > 1. {
        for block in frames.chunks_mut(8192) {
            control.check()?;
            for frame in block {
                frame.0 /= peak;
                frame.1 /= peak;
            }
        }
    }
    Ok(ResourceAudioClip::from_raw(frames, SAMPLE_RATE))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stem(samples: &[[f32; 2]]) -> Arc<Track> {
        let mut file = tempfile::tempfile().unwrap();
        for sample in samples.iter().flatten() {
            file.write_all(&sample.to_le_bytes()).unwrap();
        }
        Arc::new(Track {
            file,
            frames: samples.len(),
        })
    }

    #[test]
    fn mixes_from_zero_with_silence_padding_and_a_fixed_song_length() {
        let drums = stem(&[[0.25, -0.5], [0.25, -0.5], [0.5, 0.]]);
        let vocals = stem(&[[0.5, 0.25]]);
        let mix = mix(&[drums, vocals], 4, &Control::default()).unwrap();
        let values: Vec<_> = mix.frames().iter().map(|f| [f.0, f.1]).collect();
        assert_eq!(values, [[0.75, -0.25], [0.25, -0.5], [0.5, 0.], [0., 0.]]);
        assert_eq!(mix.sample_rate(), SAMPLE_RATE);
    }

    #[test]
    fn imports_a_short_mono_wav_as_a_stereo_spectrum_source() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), crate::media::tests::wav_bytes()).unwrap();
        let source = MediaFile::new(file.path().to_owned(), "stem.wav".into(), false);
        let Outcome::Imported(_, track) = run(
            Task::Import {
                file: source,
                duration: 1.,
            },
            &Control::default(),
        )
        .unwrap() else {
            panic!("Expected an imported stem")
        };
        assert_eq!(track.frames, frames_for(0.01));
        let spectra = track
            .spectrum(
                &mut spectrum::SpectrumSampler::default(),
                &Control::default(),
            )
            .unwrap();
        assert_eq!(spectra.rows, vec![[0; spectrum::BANDS]]);
    }
}
