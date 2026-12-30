//! Reclaim only owned worktrees whose complete contents can be rebuilt from
//! reachable, verified objects. A published worktree can be the saved project.
use super::*;
use crate::{package, storage_cleanup::generated, versions::objects};

const DRAFTS: &str = ".phistudio-vcs-drafts";
const DESCRIPTION: &str = ".phistudio-workspace.json";

fn metadata(path: &Path) -> Result<Value, ChartError> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.len() <= 8 * 1024 * 1024 => {
            Ok(crate::json_io::read(fs::File::open(path)?)?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        _ => Err(invalid("Cannot verify project metadata")),
    }
}

fn references(value: &Value, name: &str) -> bool {
    match value {
        Value::String(s) => s.split(['/', '\\']).any(|s| s.eq_ignore_ascii_case(name)),
        Value::Array(values) => values.iter().any(|v| references(v, name)),
        Value::Object(map) => map.values().any(|v| references(v, name)),
        _ => false,
    }
}

pub(crate) fn candidates(
    root: &Path,
    workspace: &Path,
    protected: &[PathBuf],
) -> Result<Vec<PathBuf>, ChartError> {
    let parent = workspace.join(DRAFTS);
    if !parent.symlink_metadata().is_ok_and(|m| m.is_dir())
        || !package::private_vcs_path(&parent)
        || workspace.parent() != Some(root.join("projects").as_path())
        || workspace.canonicalize()? != workspace
    {
        return Ok(vec![]);
    }
    let id = workspace
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| invalid("Invalid project folder"))?;
    let folder = root.join("versions").join(id);
    if !folder.join("repository.json").is_file()
        || folder.canonicalize()? != folder
        || folder.join("branches.pending.json").try_exists()?
    {
        return Ok(vec![]);
    }
    let repo = Repository::open_inner(root, workspace, None)?;
    if repo.state.pending.is_some() {
        return Ok(vec![]);
    }
    let refs = [
        metadata(&workspace.join(DESCRIPTION))?,
        metadata(&root.join("library").join(format!("{id}.json")))?,
        metadata(&root.join("last-project.json"))?,
        metadata(&root.join("recovery/session.json"))?,
    ];
    let versions = repo.reachable()?;
    let mut checked = BTreeSet::new();
    let mut unused = vec![];
    for entry in fs::read_dir(&parent)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !entry.file_type()?.is_dir()
            || !generated(name, "generation-")
            || !package::private_vcs_path(&path.join(".phistudio-vcs-draft-owner"))
            || protected.iter().any(|p| p.starts_with(&path))
            || refs.iter().any(|v| references(v, name))
        {
            continue;
        }
        if reproducible(&repo, &path, &versions, &mut checked)? {
            unused.push(path);
        }
    }
    Ok(unused)
}

fn reproducible(
    repo: &Repository,
    path: &Path,
    versions: &BTreeMap<String, Version>,
    checked: &mut BTreeSet<String>,
) -> Result<bool, ChartError> {
    let description = metadata(&path.join(DESCRIPTION))?;
    if description.is_null() {
        return Ok(false);
    }
    let folders = objects::folders(path)?;
    let mut hashes = BTreeMap::new();
    for file in package::inventory(path)? {
        if file == Path::new(DESCRIPTION) {
            continue;
        }
        let key = file.to_string_lossy().replace('\\', "/");
        let (_, hash) = objects::fingerprint(&mut fs::File::open(path.join(&file))?)?;
        if hashes.insert(key, hash).is_some() {
            return Ok(false);
        }
    }
    for v in versions
        .values()
        .filter(|v| v.version == 2 && v.folders == folders && repo.visible(v))
    {
        let count = v.blobs.len() - usize::from(v.blobs.contains_key(DESCRIPTION));
        if hashes.len() != count || hashes.iter().any(|(name, h)| v.blobs.get(name) != Some(h)) {
            continue;
        }
        let original = if v.blobs.contains_key(DESCRIPTION) {
            serde_json::from_slice(&objects::read_file(
                &repo.root,
                &repo.workspace,
                v,
                DESCRIPTION,
            )?)?
        } else {
            Value::Null
        };
        if package::projected_description(original, &v.chart, &v.assets, v.options.clone())?
            != description
        {
            continue;
        }
        for hash in hashes.values() {
            if checked.insert(hash.clone()) {
                let object = objects::object_path(&repo.root, &repo.workspace, hash)?;
                if objects::fingerprint(&mut fs::File::open(object)?)?.1 != *hash {
                    return Err(invalid("Version object checksum mismatch"));
                }
            }
        }
        return Ok(true);
    }
    Ok(false)
}
