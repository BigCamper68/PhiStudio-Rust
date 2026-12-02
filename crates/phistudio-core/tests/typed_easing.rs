use phistudio_core::{
    Beat, ChartDocument, Command, Editor, StoryEvent, StoryKind,
    custom_easing::{CURVE_KEY, Curve, Mode, Node, RECIPE_KEY, projection},
    shaders::{self, EXTRA_KEY},
    story_tools::{self, StoryId},
    tools::Transform,
};
use serde_json::{Value, json};

fn curve() -> Curve {
    Curve {
        nodes: vec![
            Node::new(0., 0., Mode::Hold),
            Node::new(0.5, 0.8, Mode::Linear),
            Node::new(1., 1., Mode::Linear),
        ],
        ..Curve::default()
    }
}

#[test]
fn storyboard_batch_retains_types_and_recovers_only_unmodified_portable_groups() {
    let mut raw = ChartDocument::empty("Typed curves", 120.)
        .unwrap()
        .as_json()
        .clone();
    raw["judgeLineList"][0]["extended"] = json!({
        "colorEvents": [{
            "startTime":[0,0,1], "endTime":[4,0,1], "start":[10,20,30], "end":[120,30,60],
            "future": {"a":1}
        }],
        "textEvents": [{
            "startTime":[1,0,1], "endTime":[8,0,1], "start":"Title", "end":"Title goes on",
            "future": {"b":2}
        }],
    });
    let mut editor = Editor::new(ChartDocument::from_value(raw).unwrap());
    let before = editor.document().as_json().clone();
    let ids = [StoryKind::Color, StoryKind::Text].map(|kind| StoryId {
        line: 0,
        index: 0,
        kind,
    });
    let event = StoryEvent::new(StoryKind::Color, Beat::ZERO, Beat::ONE).with_curve(curve(), false);
    story_tools::easing(editor.document(), &ids, &event)
        .unwrap()
        .apply(&mut editor)
        .unwrap();
    let authored = editor.document().as_json().clone();
    for id in ids {
        let track = id.kind.key();
        let row = &authored["judgeLineList"][0]["extended"][track][0];
        let old = &before["judgeLineList"][0]["extended"][track][0];
        for key in ["startTime", "endTime", "start", "end", "future"] {
            assert_eq!(row[key], old[key], "{track} {key}");
        }
        assert!(row[CURVE_KEY].is_object());
    }
    assert!(editor.undo());
    assert_eq!(editor.document().as_json(), &before);
    assert!(editor.redo());
    assert_eq!(editor.document().as_json(), &authored);

    story_tools::transform(editor.document(), &ids, Transform::ReverseTime)
        .unwrap()
        .apply(&mut editor)
        .unwrap();
    story_tools::transform(editor.document(), &ids, Transform::ReverseTime)
        .unwrap()
        .apply(&mut editor)
        .unwrap();
    assert_eq!(editor.document().as_json(), &authored);

    let mut portable = authored.clone();
    projection::expand(&mut portable, editor.document().tempo(), true, || false).unwrap();
    assert!(!projection::has_bindings(&portable));
    assert!(portable["judgeLineList"][0]["extended"]["colorEvents"][0][RECIPE_KEY].is_object());
    assert_eq!(
        ChartDocument::from_value(portable.clone())
            .unwrap()
            .as_json(),
        &authored
    );
    portable["judgeLineList"][0]["extended"]["colorEvents"][1]["end"] = json!([7, 8, 9]);
    let detached = ChartDocument::from_value(portable).unwrap();
    assert_eq!(
        detached.as_json()["judgeLineList"][0]["extended"]["colorEvents"][1]["end"],
        json!([7, 8, 9])
    );
    assert_eq!(
        detached.as_json()["judgeLineList"][0]["extended"]["textEvents"],
        authored["judgeLineList"][0]["extended"]["textEvents"]
    );

    story_tools::transform(editor.document(), &ids, Transform::Easing(5))
        .unwrap()
        .apply(&mut editor)
        .unwrap();
    assert!(!projection::has_bindings(editor.document().as_json()));
    assert!(editor.undo());
    assert_eq!(editor.document().as_json(), &authored);
}

#[test]
fn shader_uniforms_keep_vector_dimensions_and_rgba_in_the_independent_clock() {
    let dir = tempfile::tempdir().unwrap();
    let doc = ChartDocument::empty("Shader curves", 180.).unwrap();
    let mut extra = json!({
        "bpm":[{"time":[0,0,1],"bpm":120},{"time":[2,0,1],"bpm":60}],
        "effects":[{
            "start":[0,0,1], "end":[8,0,1], "shader":"grayscale", "future":true, "vars":{}
        }]
    });
    let tempo = shaders::shader_tempo(&extra).unwrap();
    for (name, start, end) in [
        ("strength", json!(1.), json!(-1.)),
        ("axis", json!([0.1, 0.2]), json!([0.8, -0.5])),
        ("tint", json!([10, 20, 30, 40]), json!([110, 120, 130, 140])),
    ] {
        let key = shaders::with_shader_curve(
            &json!({"startTime":[0,0,1],"endTime":[4,0,1],"start":start,"end":end,"opaque":{"name":name}}),
            &tempo, curve(), || false,
        ).unwrap();
        extra["effects"][0]["vars"][name] = json!([key]);
    }
    let mut editor = Editor::new(doc.clone());
    let old = editor.document().as_json().clone();
    let effect = extra["effects"][0].clone();
    let mut baseline = extra.clone();
    baseline["effects"] = json!([]);
    editor
        .execute(Command::EditShader {
            baseline,
            action: shaders::ShaderAction::Insert { index: 0, effect },
        })
        .unwrap();
    assert_eq!(editor.document().as_json()[EXTRA_KEY], extra);
    assert!(editor.undo());
    assert_eq!(editor.document().as_json(), &old);
    assert!(editor.redo());
    let portable = shaders::project_shader_extra(&extra, true, || false)
        .unwrap()
        .into_owned();
    let vars = &portable["effects"][0]["vars"];
    assert_eq!(vars["axis"][1]["startTime"], json!([2, 1, 2]));
    assert_eq!(vars["axis"][1]["start"].as_array().unwrap().len(), 2);
    assert_eq!(vars["tint"][1]["start"], json!([90, 100, 110, 120]));
    assert_eq!(vars["strength"][0]["start"], json!(1.));
    for name in ["axis", "tint", "strength"] {
        assert!(vars[name][0].get(CURVE_KEY).is_none());
    }
    let file = dir.path().join("extra.json");
    let write = |v: &Value| std::fs::write(&file, serde_json::to_vec(v).unwrap()).unwrap();
    write(&portable);
    assert_eq!(
        shaders::load_shader_extra(&doc, Some(dir.path())).unwrap(),
        extra
    );
    let mut changed = portable;
    changed["effects"][0]["vars"]["axis"][1]["end"] = json!([0.5, 1.]);
    write(&changed);
    let reloaded = shaders::load_shader_extra(&doc, Some(dir.path())).unwrap();
    assert_eq!(
        reloaded["effects"][0]["vars"]["axis"][1]["end"],
        json!([0.5, 1.])
    );
    assert_eq!(
        reloaded["effects"][0]["vars"]["tint"],
        extra["effects"][0]["vars"]["tint"]
    );
}
