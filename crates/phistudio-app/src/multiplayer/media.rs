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
    let preview = bundle
        .cover_path()
        .and_then(|path| phistudio_prpr::load_project_cover(&path).ok())
        .map(|cover| cover.rgba)
        .unwrap_or_default();
    wire.send_bytes(preview)?;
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
    root: Option<&Path>,
    tx: &mpsc::Sender<Event>,
    approved: &mut Option<ring::digest::Digest>,
    installed: Option<&Path>,
) -> Result<Manifest> {
    let manifest: Manifest = wire.receive()?;
    let total = manifest.total()?;
    let preview = wire.receive_bytes(168 * 104 * 4 + 16)?;
    let Some(root) = root else {
        wire.send(&Vec::<u64>::new())?;
        return Ok(manifest);
    };
    let fingerprint = ring::digest::digest(&ring::digest::SHA256, &serde_json::to_vec(&manifest)?);
    if let Some(assets) = installed
        && manifest.matches_installed(assets)?
        && approved
            .as_ref()
            .is_none_or(|old| old.as_ref() == fingerprint.as_ref())
    {
        wire.send(&Vec::<u64>::new())?;
        *approved = Some(fingerprint);
        return Ok(manifest);
    }
    if approved
        .as_ref()
        .is_none_or(|old| old.as_ref() != fingerprint.as_ref())
    {
        let (reply, rx) = mpsc::channel();
        tx.send(Event::Offer(manifest.title.clone(), total, preview, reply))
            .map_err(|_| anyhow!("Room closed"))?;
        rx.recv()?;
        *approved = Some(fingerprint);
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
            tx.send(Event::Progress(done, total))
                .map_err(|_| anyhow!("Room closed"))?;
        }
        out.flush()?;
        if !file.verified(&path)? {
            out.set_len(0)?;
            anyhow::bail!("Resource checksum mismatch")
        }
    }
    if let Some(assets) = installed {
        manifest.refresh(root, assets)?;
        let _ = tx.send(Event::Refreshed(Box::new(manifest.options.clone())));
    }
    Ok(manifest)
}
