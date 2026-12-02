use super::*;
use crate::{assets::ChartAssets, compatibility};
use phistudio_core::{
    ChartDocument,
    custom_easing::{Curve, Mode, Node},
};
use prpr::core::ChartExtra;
use std::time::Instant;

fn curve() -> Curve {
    Curve {
        nodes: vec![
            Node::new(0., 0., Mode::Auto),
            Node::new(0.36, 1.15, Mode::Auto),
            Node::new(0.72, 0.55, Mode::Auto),
            Node::new(1., 1., Mode::Auto),
        ],
        ..Default::default()
    }
}

fn event(time: [u32; 2], values: [Value; 2], binding: &Binding) -> Value {
    let [start, end] = values;
    json!({
        "startTime": [time[0], 0, 1], "endTime": [time[1], 0, 1],
        "start": start, "end": end, "easingType": 1,
        CURVE_KEY: binding,
    })
}

fn lead(end: u32) -> Value {
    json!({"startTime": [0,0,1], "endTime": [end,0,1], "start": 0., "end": 0.})
}

fn root() -> Value {
    let mut raw = ChartDocument::empty("Native keyframe projection", 120.)
        .unwrap()
        .as_json()
        .clone();
    raw["BPMList"] = json!([
        {"bpm": 75., "startTime": [3,0,1]},
        {"bpm": 120., "startTime": [0,0,1]},
        {"bpm": 90., "startTime": [15,1,7]}
    ]);
    raw
}

fn parse(source: &str, modern: bool) -> Chart {
    let mut fs = ChartAssets::new(None).unwrap();
    pollster::block_on(prpr::parse::parse_rpe(
        source,
        &mut fs,
        ChartExtra::default(),
        modern,
    ))
    .unwrap()
}

fn pair(doc: &ChartDocument, modern: bool) -> (Chart, Chart) {
    let (source, curves) = compatibility::prepare_playback(doc).unwrap();
    assert!(!source.contains(CURVE_KEY));
    let mut compact = parse(&source, modern);
    curves.install(&mut compact).unwrap();
    let portable = parse(&compatibility::render_source(doc).unwrap(), modern);
    (compact, portable)
}

fn compare(a: &mut Anim<f32>, b: &mut Anim<f32>, times: &[f64], tolerance: f32) {
    for &time in times {
        a.set_time(time);
        b.set_time(time);
        let diff = (a.now() - b.now()).abs();
        assert!(diff <= tolerance, "t={time}: {} != {}", a.now(), b.now());
    }
}

#[test]
fn compact_slots_preserve_layers_clock_and_portable_fallbacks() {
    let mut raw = root();
    let bound = Binding::new(curve());
    let mut reversed = bound.clone();
    reversed.reverse([80., 15.]);
    let hold = Binding::new(Curve {
        nodes: vec![
            Node::new(0., 0., Mode::Hold),
            Node::new(0.4, 0.6, Mode::Hold),
            Node::new(1., 1., Mode::Linear),
        ],
        ..Default::default()
    });
    let line = &mut raw["judgeLineList"][0];
    line["eventLayers"] = json!([
        {
            "moveXEvents": [
                event([1, 5], [json!(10.), json!(60.)], &bound),
                event([5, 6], [json!(80.), json!(15.)], &reversed),
                event([6, 8], [json!(60.), json!(20.)], &hold),
                event([8, 10], [json!(7.), json!(22.)], &bound)
            ],
            "speedEvents": [event([1, 4], [json!(2.), json!(5.)], &bound)],
            "rotateEvents": [],
        },
        null,
        { "moveYEvents": [lead(2), event([2, 9], [json!(-40.), json!(10.)], &bound)] },
        {
            "moveXEvents": [lead(4), event([4, 12], [json!(-10.), json!(5.)], &bound)],
            "rotateEvents": [lead(4), event([4, 12], [json!(5.), json!(25.)], &bound)],
        }
    ]);
    let document = ChartDocument::from_value(raw.clone()).unwrap();
    let time = |beat| document.tempo().seconds_at(beat);
    let mut times = (0..=1200)
        .map(|i| time(i as f64 / 100.))
        .collect::<Vec<_>>();
    let jump = time(6.) + (time(8.) - time(6.)) * 0.4;
    times.extend([jump - 1e-8, jump + 1e-8, time(8.) - 1e-8, time(8.), -0.5]);
    for modern in [false, true] {
        let (mut compact, mut portable) = pair(&document, modern);
        let (a, b) = (&mut compact.lines[0], &mut portable.lines[0]);
        let x = &a.object.translation.0;
        assert!(!x.keyframes[0].tween.as_any().is::<NativeEasing>());
        assert!(
            x.keyframes[x.keyframes.len() - 2]
                .tween
                .as_any()
                .is::<NativeEasing>()
        );
        assert!(
            x.keyframes
                .last()
                .is_some_and(|key| (key.time - time(10.)).abs() < 1e-10)
        );
        assert!(
            x.next.as_ref().unwrap().keyframes[2]
                .tween
                .as_any()
                .is::<NativeEasing>()
        );
        assert!(a.object.rotation.keyframes.is_empty());
        assert!(
            a.object.rotation.next.as_ref().unwrap().keyframes[2]
                .tween
                .as_any()
                .is::<NativeEasing>()
        );
        compare(
            &mut a.object.translation.0,
            &mut b.object.translation.0,
            &times,
            1e-5,
        );
        compare(
            &mut a.object.translation.1,
            &mut b.object.translation.1,
            &times,
            1e-5,
        );
        assert_eq!(a.height.keyframes.len(), b.height.keyframes.len());
        compare(&mut a.height, &mut b.height, &times, 0.);
    }
    assert_eq!(document.as_json(), &raw);
}

#[test]
fn compact_storyboard_retains_native_text_color_and_default_prefix() {
    let mut raw = root();
    let bound = Binding::new(curve());
    raw["judgeLineList"][0]["extended"] = json!({
        "scaleXEvents": [
            event([2, 8], [json!(1.), json!(3.)], &bound),
            event([8, 10], [json!(3.), json!(2.)], &bound),
        ],
        "inclineEvents": [event([2, 8], [json!(0.1), json!(0.4)], &bound)],
        "textEvents": [
            event([2, 6], [json!(""), json!("Chart 音符 🎧")], &bound),
            event([6, 10], [json!("%P%2"), json!("%P%15")], &bound),
        ],
        "colorEvents": [
            event([2, 6], [json!([70, 45, 80]), json!([100, 150, 90])], &bound),
            event([6, 10], [json!([240, 40, 0]), json!([60, 120, 255])], &bound),
        ],
    });
    let document = ChartDocument::from_value(raw).unwrap();
    let (mut compact, mut portable) = pair(&document, true);
    let (a, b) = (&mut compact.lines[0], &mut portable.lines[0]);
    let (JudgeLineKind::Text(text), JudgeLineKind::Text(baked_text)) = (&mut a.kind, &mut b.kind)
    else {
        panic!("Storyboard text track did not parse");
    };
    assert_eq!(text.keyframes.len(), 5);
    assert_eq!(a.incline.keyframes.len(), 3);
    let scale = &a.object.scale.0.keyframes;
    assert!(scale[scale.len() - 2].tween.as_any().is::<NativeEasing>());
    assert!(a.color.keyframes[1].tween.as_any().is::<NativeEasing>());
    assert!(!a.color.keyframes[3].tween.as_any().is::<NativeEasing>());
    let times = (0..=1000)
        .map(|i| document.tempo().seconds_at(i as f64 / 100.))
        .collect::<Vec<_>>();
    compare(&mut a.incline, &mut b.incline, &times, 0.002);
    compare(&mut a.object.scale.0, &mut b.object.scale.0, &times, 0.002);
    for time in times {
        text.set_time(time);
        baked_text.set_time(time);
        assert_eq!(text.now(), baked_text.now(), "t={time}");
        a.color.set_time(time);
        b.color.set_time(time);
        let (c, d) = (a.color.now(), b.color.now());
        for (c, d) in [c.r, c.g, c.b].into_iter().zip([d.r, d.g, d.b]) {
            assert!((c - d).abs() <= 0.8 / 255., "t={time}: {c} != {d}");
        }
    }
}

#[test]
fn dense_overshooting_chart_loads_with_compact_movement_keys() {
    let mut raw = root();
    let bound = Binding::new(curve());
    let events = (0..640)
        .map(|i| event([i, i + 1], [json!(10.), json!(60.)], &bound))
        .collect::<Vec<_>>();
    raw["judgeLineList"][0]["eventLayers"][0]["moveXEvents"] = json!(events);
    let document = ChartDocument::from_value(raw).unwrap();
    let started = Instant::now();
    let (source, curves) = compatibility::prepare_playback(&document).unwrap();
    let prepared = started.elapsed();
    let mut chart = parse(&source, true);
    curves.install(&mut chart).unwrap();
    println!(
        "640 curved movement events: {} bytes, preparation {prepared:?}, through native parse and installation {:?}",
        source.len(),
        started.elapsed(),
    );
    let x = &mut chart.lines[0].object.translation.0;
    assert_eq!(
        x.keyframes
            .iter()
            .filter(|key| key.tween.as_any().is::<NativeEasing>())
            .count(),
        639
    );
    assert!(x.keyframes.len() < 2400);
    assert!(!source.contains(CURVE_KEY));
    let geometry = bound.curve.geometry().unwrap();
    for i in [639, 13, 1, 207] {
        let frame = x.keyframes.len() - (640 - i) * 2;
        let a = x.keyframes[frame].time;
        let b = x.keyframes[frame + 1].time;
        x.set_time(a + (b - a) * 0.35);
        let expected = (10. + 50. * geometry.sample(0.35)) * (2. / 1350.);
        assert!((f64::from(x.now()) - expected).abs() < 1e-6);
    }
}
