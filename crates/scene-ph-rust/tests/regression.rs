use scene_ph_rust::{
    animation::Clip,
    layout::{Layout, Record},
    manifest,
};
use serde_json::{Value, json};

fn pointer(id: i64) -> Value {
    json!({"m_FileID":0,"m_PathID":id})
}
fn rect(id: i64, object: i64, parent: i64) -> Value {
    json!({"file":"sample", "id":id, "type":"RectTransform","data":{
        "m_GameObject":pointer(object),"m_Father":pointer(parent),
        "m_AnchorMin":{"x":0.0,"y":0.0},"m_AnchorMax":{"x":1.0,"y":1.0},
        "m_Pivot":{"x":0.5,"y":0.5},"m_SizeDelta":{"x":0,"y":0},
        "m_AnchoredPosition":{"x":0,"y":0},"m_LocalPosition":{"x":0,"y":0,"z":0},
        "m_LocalScale":{"x":1,"y":1,"z":1},"m_LocalRotation":{"x":0,"y":0,"z":0,"w":1}
    }})
}

#[test]
fn canvas_placeholder_and_child_geometry() {
    let mut parent = rect(1, 101, 0);
    parent["data"]["m_LocalScale"] = json!({"x":0,"y":0,"z":0});
    parent["data"]["m_AnchorMax"] = json!({"x":0,"y":0});
    let mut child = rect(2, 102, 1);
    child["data"]["m_AnchorMin"] = json!({"x":0.5,"y":0.5});
    child["data"]["m_AnchorMax"] = json!({"x":0.5,"y":0.5});
    child["data"]["m_SizeDelta"] = json!({"x":20,"y":10});
    child["data"]["m_AnchoredPosition"] = json!({"x":3,"y":4});
    let input:Vec<Record>=serde_json::from_value(json!([child,parent,
        {"file":"sample","id":101,"type":"GameObject","name":"Root","data":{"m_IsActive":false}},
        {"file":"sample","id":102,"type":"GameObject","name":"A<B&","data":{"m_IsActive":true}},
        {"file":"sample","id":103,"type":"Canvas","data":{"m_GameObject":pointer(101),"m_RenderMode":0}},
        {"file":"sample","id":104,"type":"MonoBehaviour","game_object":{"file":"sample","id":102},
         "ui_fields":{"polygon_points":[{"position":[2,0],"offset":[0,1]},{"position":[-2,0],"offset":[1,0]}]}}
    ])).unwrap();
    let result = Layout::solve(&input, [100., 50.]).unwrap();
    assert_eq!(result.nodes[0].size, [100., 50.]);
    let node = &result.nodes[1];
    assert_eq!(
        node.corners,
        [[43., 16.], [63., 16.], [63., 26.], [43., 26.]]
    );
    assert_eq!(node.polygons[0], [[45., 16.], [61., 26.]]);
    assert!(!node.active);
    assert!(
        !result
            .wireframe(Some("Root"), false)
            .unwrap()
            .contains("<polygon")
    );
    assert!(
        result
            .wireframe(Some("Root"), true)
            .unwrap()
            .contains("A&lt;B&amp;")
    );
}

#[test]
fn layout_rejects_parent_cycle() {
    let r: Vec<Record> = serde_json::from_value(json!([rect(1, 101, 2), rect(2, 102, 1)])).unwrap();
    assert!(
        Layout::solve(&r, [100., 50.])
            .unwrap_err()
            .to_string()
            .contains("cycle")
    );
    assert!(Layout::solve(&r, [0., 50.]).is_err());
}

fn clip(words: Vec<u32>) -> Clip {
    serde_json::from_value(json!({
        "m_Name":"motion","m_MuscleClip":{
            "m_StartTime":0.0,"m_StopTime":2.0,"m_LoopTime":true,
            "m_Clip":{"data":{"m_StreamedClip":{"data":words,"curveCount":1},
                "m_DenseClip":{"m_CurveCount":0,"m_SampleArray":[]},
                "m_ConstantClip":{"data":[7.0]}}}},
        "m_ClipBindingConstant":{"genericBindings":[
            {"path":0,"attribute":1,"script":{},"typeID":114,"customType":0,"isPPtrCurve":0},
            {"path":0,"attribute":2,"script":{},"typeID":114,"customType":0,"isPPtrCurve":0}
        ]}
    }))
    .unwrap()
}

#[test]
fn stream_and_constants_sample_at_boundaries() {
    let f = f32::to_bits;
    let c = clip(vec![
        f(-f32::MAX),
        1,
        0,
        0,
        0,
        0,
        f(1.0),
        f(0.),
        1,
        0,
        f(2.),
        f(3.),
        f(4.),
        f(5.),
        f(2.),
        1,
        0,
        0,
        0,
        0,
        f(41.),
        f(f32::INFINITY),
        0,
    ]);
    let t = c.decode().unwrap();
    assert_eq!(t.sample(0., false, None).unwrap().channels[0].values, [5.]);
    assert_eq!(t.sample(1., false, None).unwrap().channels[0].values, [14.]);
    assert_eq!(t.sample(4., false, None).unwrap().channels[0].values, [41.]);
    assert_eq!(t.sample(3., true, None).unwrap().channels[0].values, [14.]);
    assert_eq!(t.sample(1., true, None).unwrap().channels[1].values, [7.]);
    assert!(t.sample(f64::NAN, false, None).is_err());
}

#[test]
fn truncated_stream_fails() {
    assert!(clip(vec![0, 1, 0]).decode().is_err());
    assert!(clip(vec![0, 1, 1, 0, 0, 0, 0]).decode().is_err());
}

#[test]
fn presentation_manifest_resolves_local_assets() {
    use std::path::Path;
    let m = manifest::embedded().unwrap();
    let avatar = manifest::resolve(&m, "PhiStudio/Video/DefaultAvatar").unwrap();
    assert_eq!(
        manifest::candidates(Path::new("assets"), avatar)[0],
        Path::new("assets/Texture2D/default-avatar.png")
    );
    let music = manifest::resolve(&m, "PhiStudio/Video/DefaultMusic").unwrap();
    assert_eq!(
        manifest::candidates(Path::new("assets"), music)[0],
        Path::new("assets/AudioClip/default-result.wav")
    );
}
