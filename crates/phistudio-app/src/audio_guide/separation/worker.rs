use super::super::worker::Source;
use anyhow::{Context, Result, ensure};
use phistudio_audio::{
    Control,
    stems::{self, Checkpoint, Profile, SAMPLE_RATE, Stem},
};
use phistudio_prpr::{ResourceAudioClip, ResourceAudioFrame};
use std::{
    fs::{self, File},
    future::Future,
    io::{BufWriter, Read, Seek, Write},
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
    files: Vec<File>,
    frames: usize,
}

pub(super) enum Task {
    Separate {
        source: Source,
        profile: Profile,
        root: PathBuf,
        preparing: Arc<AtomicBool>,
    },
    Open {
        result: Arc<ResultSet>,
        stem: Stem,
    },
}

pub(super) enum Outcome {
    Separated(Arc<ResultSet>),
    Opened(Stem, ResourceAudioClip),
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
                    Ok(file)
                })
                .collect::<Result<_>>()?;
            control.check()?;
            Ok(Outcome::Separated(Arc::new(ResultSet {
                profile,
                files,
                frames,
            })))
        }
        Task::Open { result, stem } => Ok(Outcome::Opened(stem, result.open(stem, control)?)),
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
    let mut pending = tempfile::NamedTempFile::new_in(directory)?;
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

impl ResultSet {
    fn open(&self, stem: Stem, control: &Control) -> Result<ResourceAudioClip> {
        let index = self
            .profile
            .stems()
            .iter()
            .position(|&entry| entry == stem)
            .context("Missing separated audio")?;
        let mut file = self.files[index].try_clone()?;
        file.rewind()?;
        let mut frames = Vec::new();
        frames
            .try_reserve_exact(self.frames)
            .context("Not enough memory to audition this stem")?;
        let mut buffer = [0; 32 * 1024];
        while frames.len() < self.frames {
            control.check()?;
            let count = (self.frames - frames.len()).min(buffer.len() / 8);
            file.read_exact(&mut buffer[..count * 8])?;
            for &[a, b, c, d, e, f, g, h] in buffer[..count * 8].as_chunks::<8>().0 {
                let left = f32::from_le_bytes([a, b, c, d]);
                let right = f32::from_le_bytes([e, f, g, h]);
                frames.push(ResourceAudioFrame(left, right));
            }
        }
        Ok(ResourceAudioClip::from_raw(frames, SAMPLE_RATE))
    }
}
