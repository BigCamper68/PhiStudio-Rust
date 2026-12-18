//! Anonymous, size-limited reads from the moderator-controlled mirror.
use super::{Listing, Listings};
use crate::plugins::catalog;
use phistudio_sdk::{Backend, Manifest};
use ring::digest::{SHA256, digest};
use serde::Deserialize;
use std::{
    collections::HashSet,
    io::{Read, Write},
    path::Path,
    sync::Arc,
    time::Duration,
};

const ROOT: &str = "https://raw.githubusercontent.com/BigCamper68/PhiStudio-Plugins/main/catalog";
const MAX_INDEX: usize = 4 * 1024 * 1024;
const MAX_MODULE: usize = 16 * 1024 * 1024;

#[derive(Deserialize)]
struct Index {
    format: u32,
    plugins: Vec<Item>,
    #[serde(default)]
    official: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    repository: String,
    revision: String,
    directory: String,
    category: String,
    sha256: String,
    manifest: serde_json::Value,
    readme: String,
}

fn component(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && !matches!(s, "." | "..")
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

fn hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub(super) fn parse(bytes: &[u8]) -> Option<Listings> {
    if bytes.len() > MAX_INDEX {
        return None;
    }
    let index: Index = serde_json::from_slice(bytes).ok()?;
    if index.format != 1 || index.plugins.len() + index.official.len() > 256 {
        return None;
    }
    let mut ids = HashSet::new();
    let mut entries = vec![];
    let community = index.plugins.into_iter().map(|item| (item, false));
    let official = index.official.into_iter().map(|item| (item, true));
    for (item, official) in community.chain(official) {
        let id = item.manifest.get("id")?.as_str()?;
        if !official && catalog::instructions(id).is_some()
            || (official && item.repository != "BigCamper68/PhiStudio-Rust")
            || !ids.insert(id.to_owned())
            || !hex(&item.sha256, 64)
            || !hex(&item.revision, 40)
            || item.repository.split('/').count() != 2
            || !item.repository.split('/').all(component)
            || (!item.directory.is_empty() && !item.directory.split('/').all(component))
            || !matches!(
                item.category.as_str(),
                "Analysis" | "Generation" | "Maintenance" | "Other"
            )
            || item.readme.len() > 64 * 1024
            || item.readme.trim().is_empty()
            || item.manifest["backend"]["kind"] != "wasm"
            || item.manifest["backend"]["entry"] != "plugin.wasm"
        {
            return None;
        }
        // A newer API or editor requirement must not hide the rest of the catalog.
        let Ok(manifest) = serde_json::from_value::<Manifest>(item.manifest) else {
            continue;
        };
        if manifest.validate().is_err() || !matches!(manifest.backend, Backend::Wasm { .. }) {
            continue;
        }
        let url = format!(
            "https://github.com/{}/tree/{}/{}",
            item.repository, item.revision, item.directory
        );
        // Indexing the shared Studio Tools README would match every tool by every other tool's name.
        let description = if official && item.directory == "plugins/studio-tools" {
            catalog::instructions(&manifest.id).unwrap_or_default()
        } else {
            &item.readme
        };
        let search = format!(
            "{}\n{}\n{}",
            item.repository,
            manifest.authors.join(" "),
            description
        )
        .to_lowercase();
        entries.push(Arc::new(Listing {
            official,
            manifest,
            category: item.category,
            sha256: item.sha256,
            repository: item.repository,
            url,
            doc: crate::markdown::Document::parse(&item.readme),
            search,
        }));
    }
    Some(entries)
}

fn fetch(file: &str, limit: usize) -> Option<Vec<u8>> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?
        .block_on(async {
            let client = reqwest::Client::builder()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(6))
                .timeout(Duration::from_secs(30))
                .user_agent("PhiStudio-Catalog")
                .build()
                .ok()?;
            let mut response = client.get(format!("{ROOT}/{file}")).send().await.ok()?;
            if response.status() != reqwest::StatusCode::OK
                || response
                    .content_length()
                    .is_some_and(|len| len > limit as u64)
            {
                return None;
            }
            let mut bytes = vec![];
            while let Some(chunk) = response.chunk().await.ok()? {
                if chunk.len() > limit - bytes.len() {
                    return None;
                }
                bytes.extend_from_slice(&chunk);
            }
            Some(bytes)
        })
}

pub(super) fn cached(path: &Path) -> Option<Listings> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_INDEX as u64 {
        return None;
    }
    let mut bytes = vec![];
    std::fs::File::open(path)
        .ok()?
        .take(MAX_INDEX as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    parse(&bytes)
}

fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    tmp.write_all(bytes)?;
    tmp.persist(path)?;
    Ok(())
}

pub(super) fn refresh(path: Option<&Path>) -> Option<Listings> {
    let bytes = fetch("index.json", MAX_INDEX)?;
    let entries = parse(&bytes)?;
    if let Some(path) = path {
        // A read-only library should still be able to browse the live catalog.
        let _ = save(path, &bytes);
    }
    Some(entries)
}

pub(crate) fn module_digest(bytes: &[u8]) -> String {
    digest(&SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(super) fn verified(bytes: &[u8], expected: &str) -> bool {
    !bytes.is_empty() && bytes.len() <= MAX_MODULE && module_digest(bytes) == expected
}

pub(super) fn module(entry: &Listing) -> Option<Vec<u8>> {
    let bytes = fetch(&format!("modules/{}.wasm", entry.sha256), MAX_MODULE)?;
    verified(&bytes, &entry.sha256).then_some(bytes)
}
