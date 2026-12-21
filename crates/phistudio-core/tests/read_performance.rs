//! Opt-in, reproducible read-path measurements; correctness is tested separately.
use phistudio_core::{ChartDocument, Note};
use serde_json::json;
use std::{hint::black_box, time::Instant};

#[test]
#[ignore = "manual read-path timing"]
fn read_performance() {
    let mut value = ChartDocument::empty("Read benchmark", 120.)
        .unwrap()
        .as_json()
        .clone();
    let mut note = json!(Note::default());
    note["futureExtension"] = json!({"text":"x".repeat(512),"curve":[{"x":1,"y":2},{"x":3,"y":4}]});
    value["judgeLineList"][0]["notes"] = json!((0..4000).map(|_| note.clone()).collect::<Vec<_>>());
    let doc = ChartDocument::from_value(value).unwrap();
    let start = Instant::now();
    for _ in 0..20 {
        black_box(doc.notes(0));
    }
    eprintln!(
        "PERF note_reads notes=4000 reads=20 ms={:.3}",
        start.elapsed().as_secs_f64() * 1000.
    );
}

#[test]
#[ignore = "manual selection timing"]
fn transform_performance() {
    use phistudio_core::{
        Beat, NoteId,
        tools::{self, Selection, Transform},
    };
    let mut value = ChartDocument::empty("Shift", 120.)
        .unwrap()
        .as_json()
        .clone();
    let mut note = json!(Note::default());
    note["extension"] = json!({"payload":"x".repeat(512)});
    let count = 4000;
    value["judgeLineList"][0]["notes"] = serde_json::Value::Array(
        (0..count)
            .map(|i| {
                let start = json!([(i * 7919) % count, 0, 1]);
                let mut row = note.clone();
                row["startTime"] = start.clone();
                row["endTime"] = start;
                row
            })
            .collect(),
    );
    let doc = ChartDocument::from_value(value).unwrap();
    let selection = Selection {
        notes: (0..count).map(|index| NoteId { line: 0, index }).collect(),
        events: vec![],
    };
    let start = Instant::now();
    for _ in 0..3 {
        black_box(
            tools::transform(
                &doc,
                &selection,
                Transform::Shift {
                    beats: Beat::ONE,
                    x: 0.,
                },
            )
            .unwrap(),
        );
    }
    eprintln!("PERF shift 4000 notes 3 plans: {:?}", start.elapsed());
}
