use scene_ph_rust::{
    Error, Result,
    animation::{Animator, Clip},
    layout::{Layout, Record},
    manifest, read_json,
};
use std::{env, io, path::Path};

const USAGE: &str = "scene-ph-rust
  layout <scene.json> <width> <height>
  svg <scene.json> <width> <height> [root-name]
  sample <clip.json> <seconds> [bindings.json scene.json file#id]
  frame <scene.json> <width> <height> <clip.json> <seconds> <bindings.json> <animator-file#id> <clip-file#id>
  asset <key> [asset-directory]
  manifest";

fn number(s: &str) -> Result<f64> {
    s.parse()
        .map_err(|_| Error::new(format!("invalid number: {s}")))
}

fn json(v: &impl serde::Serialize) -> Result<()> {
    serde_json::to_writer_pretty(io::stdout().lock(), v).map_err(|e| Error::new(e.to_string()))?;
    println!();
    Ok(())
}

fn object_id(s: &str) -> Result<scene_ph_rust::layout::ObjectId> {
    let (file, id) = s
        .rsplit_once('#')
        .ok_or_else(|| Error::new("expected a file#id key"))?;
    let id = id.parse().map_err(|_| Error::new("invalid object ID"))?;
    Ok(scene_ph_rust::layout::ObjectId {
        file: file.to_owned(),
        id,
    })
}
fn run() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let a: Vec<_> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["layout", file, w, h] => {
            let r: Vec<Record> = read_json(file)?;
            json(&Layout::solve(&r, [number(w)?, number(h)?])?)
        }
        ["svg", file, w, h] | ["svg", file, w, h, _] => {
            let r: Vec<Record> = read_json(file)?;
            print!(
                "{}",
                Layout::solve(&r, [number(w)?, number(h)?])?.wireframe(a.get(4).copied(), true)?
            );
            Ok(())
        }
        ["sample", file, t] | ["sample", file, t, _, _, _] => {
            let clip: Clip = read_json(file)?;
            let timeline = clip.decode()?;
            let mut rows: Vec<Animator> = Vec::new();
            if let [_, _, _, bindings, _, _] = a.as_slice() {
                rows = read_json(bindings)?;
            }
            let mut metadata = None;
            if let [_, _, _, _, scene, key] = a.as_slice() {
                let (asset, id) = key
                    .rsplit_once('#')
                    .ok_or_else(|| Error::new("expected a file#id clip key"))?;
                let id: i64 = id.parse().map_err(|_| Error::new("invalid clip ID"))?;
                let mut found = rows
                    .iter()
                    .filter(|b| b.scene_data == *scene)
                    .flat_map(|b| &b.clips)
                    .filter(|c| c.file == asset && c.id == id);
                metadata = Some(
                    found
                        .next()
                        .ok_or_else(|| Error::new("clip binding not found"))?,
                );
                if found.next().is_some() {
                    return Err(Error::new(
                        "clip matches multiple animators; use the library with an explicit animator",
                    ));
                }
            }
            json(&timeline.sample(number(t)?, false, metadata)?)
        }
        [
            "frame",
            scene,
            w,
            h,
            clip,
            t,
            bindings,
            animator_key,
            clip_key,
        ] => {
            let records: Vec<Record> = read_json(scene)?;
            let animators: Vec<Animator> = read_json(bindings)?;
            let clip: Clip = read_json(clip)?;
            let animator = object_id(animator_key)?;
            let id = object_id(clip_key)?;
            let scene_name = Path::new(scene)
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| Error::new("invalid scene filename"))?;
            let metadata = animators
                .iter()
                .find(|a| a.scene_data == scene_name && a.game_object == animator)
                .and_then(|a| a.clips.iter().find(|c| c.file == id.file && c.id == id.id))
                .ok_or_else(|| Error::new("animator/clip binding not found"))?;
            let timeline = clip.decode()?;
            let sample = timeline.sample(number(t)?, false, Some(metadata))?;
            json(&scene_ph_rust::frame::evaluate(
                &records,
                [number(w)?, number(h)?],
                &animator,
                &sample,
            )?)
        }
        ["asset", key] | ["asset", key, _] => {
            let m = manifest::embedded()?;
            let item = manifest::resolve(&m, key)
                .ok_or_else(|| Error::new(format!("unknown asset key: {key}")))?;
            let object = item.object();
            let candidates =
                manifest::candidates(Path::new(a.get(2).copied().unwrap_or("assets")), item);
            json(
                &serde_json::json!({"file":object.file,"id":object.id,"type":object.kind,"name":object.name,
                "candidates": candidates, "present": candidates.iter().filter(|p| p.is_file()).collect::<Vec<_>>()}),
            )
        }
        ["manifest"] => {
            print!("{}", manifest::JSON);
            Ok(())
        }
        [] | ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(Error::new(USAGE)),
    }
}

fn main() -> std::process::ExitCode {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}
