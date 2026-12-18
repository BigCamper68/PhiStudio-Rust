//! Local inputs for headless tests and the desktop GPU probe only.
use super::*;
use std::{fs, path::Path, sync::Arc};

pub(crate) struct Package {
    pub manifest: Manifest,
    pub module: Arc<[u8]>,
    category: String,
}

pub(crate) fn packages() -> anyhow::Result<Vec<Package>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let assets = root.join("assets/plugin-catalog");
    let tools: Arc<[u8]> = fs::read(assets.join("tools.wasm"))?.into();
    let mut entries = vec![Package {
        category: "Maintenance".into(),
        manifest: serde_json::from_slice(&fs::read(
            root.join("plugins/chart-linter/manifest.json"),
        )?)?,
        module: fs::read(assets.join("linter.wasm"))?.into(),
    }];
    let list: Vec<Value> = serde_json::from_slice(&fs::read(assets.join("index.json"))?)?;
    for item in list {
        entries.push(Package {
            category: serde_json::from_value(item["category"].clone())?,
            manifest: serde_json::from_value(item["manifest"].clone())?,
            module: tools.clone(),
        });
    }
    Ok(entries)
}

#[cfg(test)]
pub(crate) fn entries() -> &'static [Package] {
    static DATA: std::sync::OnceLock<Vec<Package>> = std::sync::OnceLock::new();
    DATA.get_or_init(|| packages().unwrap())
}

pub(crate) fn snapshot(packages: &[Package], mut index: Value) -> anyhow::Result<Vec<u8>> {
    let mut official = vec![];
    for package in packages {
        let directory = if package.manifest.id == "phistudio.chart-linter" {
            "plugins/chart-linter"
        } else {
            "plugins/studio-tools"
        };
        let readme = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(directory)
            .join("README.md");
        official.push(json!({
            "manifest": package.manifest, "category": package.category, "repository": "BigCamper68/PhiStudio-Rust",
            "directory": directory, "revision": "0".repeat(40),
            "sha256": community::module_digest(&package.module),
            "readme": fs::read_to_string(readme)?,
        }));
    }
    index["official"] = Value::Array(official);
    Ok(serde_json::to_vec(&index)?)
}

#[cfg(test)]
pub(crate) fn seed(app: &mut Workbench) {
    let bytes = snapshot(entries(), json!({"format":1,"plugins":[]})).unwrap();
    assert!(app.plugins.community.load_snapshot(&bytes));
    app.plugins.community.fixture_downloads = true;
}
