use super::{session::Event, wire::Wire};
use anyhow::{Result, anyhow, ensure};
use phistudio_core::room_assets::{BLOCK, Bundle, Manifest};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::mpsc,
};

pub(super) fn serve(wire: &mut Wire, bundle: &Bundle) -> Result<()> {
    wire.send(&bundle.manifest)?;
    let offsets: Vec<u64> = wire.receive()?;
    if offsets.is_empty() {
        return Ok(());
    }
    ensure!(
        offsets.len() == bundle.manifest.files.len(),
        "Invalid resource request"
    );
    for (i, (offset, file)) in offsets.into_iter().zip(&bundle.manifest.files).enumerate() {
        ensure!(offset <= file.size, "Invalid resource offset");
        let mut input = bundle.open(i)?;
        input.seek(SeekFrom::Start(offset))?;
        let mut left = file.size - offset;
        while left > 0 {
            let mut chunk = vec![0; BLOCK.min(left as usize)];
            input.read_exact(&mut chunk)?;
            left -= chunk.len() as u64;
            wire.send_bytes(chunk)?;
        }
    }
    Ok(())
}

pub(super) fn receive(
    wire: &mut Wire,
    root: &Path,
    tx: Option<&mpsc::Sender<Event>>,
    installed: Option<&Path>,
) -> Result<Manifest> {
    let manifest: Manifest = wire.receive()?;
    let total = manifest.total()?;

    if let Some(assets) = installed
        && manifest.matches_installed(assets)?
    {
        wire.send(&Vec::<u64>::new())?;
        return Ok(manifest);
    }
    let mut offsets = Vec::new();
    for file in &manifest.files {
        let path = file.cache_path(root)?;
        let size = fs::metadata(&path).map_or(0, |m| m.len());
        let offset = if size >= file.size && !file.verified(&path)? {
            0
        } else {
            size
        };
        offsets.push(offset);
    }
    wire.send(&offsets)?;
    let mut done = offsets.iter().sum::<u64>();
    for (file, offset) in manifest.files.iter().zip(offsets) {
        let path = file.cache_path(root)?;
        let mut out = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)?;
        out.set_len(offset)?;
        out.seek(SeekFrom::Start(offset))?;
        let mut left = file.size - offset;
        while left > 0 {
            let bytes = wire.receive_bytes(BLOCK + 16)?;
            ensure!(
                bytes.len() == BLOCK.min(left as usize),
                "Invalid resource block"
            );
            out.write_all(&bytes)?;
            done += bytes.len() as u64;
            left -= bytes.len() as u64;
            if let Some(tx) = tx {
                tx.send(Event::Progress(done, total))
                    .map_err(|_| anyhow!("Room closed"))?;
            }
        }
        out.flush()?;
        // A verified cache hit counts as recent use even if no blocks were sent.
        if offset == file.size {
            let _ = out.set_modified(std::time::SystemTime::now());
        }
        if !file.verified(&path)? {
            out.set_len(0)?;
            anyhow::bail!("Resource checksum mismatch")
        }
    }
    if let Some(assets) = installed {
        manifest.refresh(root, assets)?;
        if let Some(tx) = tx {
            let _ = tx.send(Event::Refreshed);
        }
    }
    Ok(manifest)
}
