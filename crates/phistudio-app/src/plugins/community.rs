//! Reviewed community listings. Network and Markdown work stay off the UI thread.
mod source;
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
pub(crate) use source::module_digest;
#[cfg(test)]
mod tests;
use super::*;
use phistudio_sdk::{Backend, Manifest};
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

type Listings = Vec<Arc<Listing>>;

pub(crate) struct Listing {
    official: bool,
    pub manifest: Manifest,
    pub category: String,
    pub repository: String,
    pub url: String,
    pub doc: crate::markdown::Document,
    pub search: String,
    sha256: String,
}

impl Listing {
    pub fn upgrades(&self, installed: &Manifest) -> bool {
        matches!(installed.backend, Backend::Wasm { .. })
            && installed.id == self.manifest.id
            && (installed.version < self.manifest.version
                || (self.official
                    && installed.version == self.manifest.version
                    && (installed.minimum_editor != self.manifest.minimum_editor
                        || installed.capabilities != self.manifest.capabilities)))
    }
}

enum ResultData {
    Cache(Option<Listings>),
    Index(Option<Listings>),
    Package(Arc<Listing>, Option<Box<Manifest>>, Option<Vec<u8>>),
}

#[derive(Default)]
pub(crate) struct Community {
    pub(crate) entries: Listings,
    #[cfg(test)]
    pub(crate) fixture_downloads: bool,
    job: Option<Receiver<ResultData>>,
    last_check: Option<Instant>,
    checked_cache: bool,
    pub(super) offline: bool,
    pub(super) downloading: Option<String>,
}

impl Community {
    pub(super) fn find(&self, id: &str) -> Option<Arc<Listing>> {
        self.entries.iter().find(|e| e.manifest.id == id).cloned()
    }

    pub(super) fn busy(&self) -> bool {
        self.job.is_some()
    }

    fn start(&mut self, work: impl FnOnce() -> ResultData + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        // A failed spawn disconnects the channel and follows the worker failure path.
        let _ = std::thread::Builder::new()
            .name("community-catalog".into())
            .spawn(move || {
                let _ = tx.send(work());
            });
    }

    #[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
    pub(crate) fn load_snapshot(&mut self, bytes: &[u8]) -> bool {
        let Some(entries) = source::parse(bytes) else {
            return false;
        };
        self.entries = entries;
        self.checked_cache = true;
        self.last_check = Some(Instant::now());
        true
    }

    pub(super) fn check(
        &mut self,
        root: Option<&std::path::Path>,
        catalog_open: bool,
        force: bool,
    ) {
        if self.busy() {
            return;
        }
        let path = || root.map(|p| p.join("community-catalog.json"));
        if !self.checked_cache {
            self.checked_cache = true;
            if !force && let Some(cache) = path() {
                self.start(move || ResultData::Cache(source::cached(&cache)));
                return;
            }
        }
        if force
            || (catalog_open
                && self
                    .last_check
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(600)))
        {
            self.last_check = Some(Instant::now());
            let path = path();
            self.start(move || ResultData::Index(source::refresh(path.as_deref())));
        }
    }

    pub(super) fn download(&mut self, entry: Arc<Listing>, old: Option<&Manifest>) {
        if self.busy() {
            return;
        }
        let previous = old.cloned().map(Box::new);
        self.downloading = Some(entry.manifest.id.clone());
        #[cfg(test)]
        if self.fixture_downloads {
            self.start(move || {
                let bytes = catalog::entries()
                    .iter()
                    .find(|p| {
                        p.manifest.id == entry.manifest.id
                            && source::verified(&p.module, &entry.sha256)
                    })
                    .map(|p| p.module.to_vec());
                ResultData::Package(entry, previous, bytes)
            });
            return;
        }
        self.start(move || {
            let bytes = source::module(&entry);
            ResultData::Package(entry, previous, bytes)
        });
    }
}

impl Workbench {
    pub(super) fn poll_community(&mut self) {
        let community = &mut self.plugins.community;
        let Some(job) = &community.job else { return };
        let result = job.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            return;
        }
        community.job = None;
        let downloading = community.downloading.take();
        match result {
            Ok(ResultData::Cache(entries)) => community.entries = entries.unwrap_or_default(),
            Ok(ResultData::Index(Some(entries))) => {
                community.entries = entries;
                community.offline = false;
            }
            Ok(ResultData::Package(entry, previous, Some(bytes))) => {
                let info = self
                    .plugins
                    .registry
                    .plugins
                    .iter()
                    .find(|p| p.manifest.id == entry.manifest.id)
                    .cloned();
                if previous.as_deref() != info.as_ref().map(|p| &p.manifest)
                    || info.as_ref().is_some_and(|p| !entry.upgrades(&p.manifest))
                    || self.plugins.busy()
                {
                    self.error = Some("Plugin state changed. Try again.".into());
                    return;
                }
                self.install_catalog_package(&entry.manifest, bytes.into(), info.as_ref());
            }
            _ if downloading.is_some() => {
                self.error = Some("Could not download or verify the plugin.".into());
            }
            _ => community.offline = true,
        }
    }
}
