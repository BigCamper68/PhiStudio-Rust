use phistudio_core::{import_project, load_chart, load_project_options, prepare_project_export};
use std::{path::Path, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for source in std::env::args().skip(1) {
        let temp = tempfile::tempdir()?;
        let t = Instant::now();
        let project = import_project(Path::new(&source), temp.path(), "Benchmark", true)?;
        let import = t.elapsed();
        let path = &project.charts[project.suggested.unwrap_or(0)].path;
        let doc = load_chart(path)?;
        let options = load_project_options(path)?;
        let t = Instant::now();
        let export = prepare_project_export(&doc, &options, Some(&project.assets), Some(path))?;
        let elapsed = t.elapsed();
        println!(
            "{source} import={import:?} export={elapsed:?} bytes={}",
            export.path().metadata()?.len()
        );
        let next = import_project(export.path(), temp.path(), "Round trip", true)?;
        let next = load_chart(&next.charts[next.suggested.unwrap_or(0)].path)?;
        assert_eq!(doc.note_count(), next.note_count());
        assert_eq!(doc.event_count(), next.event_count());
        println!(
            "same lines {}",
            doc.as_json()["judgeLineList"] == next.as_json()["judgeLineList"]
        );
    }
    Ok(())
}
