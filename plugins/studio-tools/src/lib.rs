//! Each catalog entry is a separate sandboxed activation with its own grants.
use phistudio_sdk::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Tool {
    id: String,
    size: f64,
    image: String,
    curve: Vec<[f32; 2]>,
    colors: Vec<[u8; 4]>,
    message: String,
}
fn beat(t: &Value) -> f64 {
    t[0].as_f64().unwrap_or_default()
        + t[1].as_f64().unwrap_or_default() / t[2].as_f64().unwrap_or(1.).max(1.)
}
fn time(t: f64) -> Value {
    let ticks = (t.max(0.) * 1920.).round() as i64;
    json!([ticks / 1920, ticks % 1920, 1920])
}
fn audio(method: &str, arguments: Value) -> Effect {
    Effect::Call {
        call: ServiceCall {
            request_id: method.into(),
            method: method.into(),
            arguments,
            service: ServiceRef {
                provider: "host".into(),
                id: "audio".into(),
                version: VersionReq::STAR,
            },
        },
    }
}
impl Tool {
    fn panel(&self) -> Effect {
        let mut widgets = vec![];
        if matches!(
            self.id.as_str(),
            "pattern" | "motion" | "particles" | "easing"
        ) {
            widgets.push(Widget::Number {
                id: "count".into(),
                text: "Steps".into(),
                value: self.size,
                min: 2.,
                max: 128.,
            });
        }
        match self.id.as_str() {
            "image" => widgets.push(Widget::Text {
                id: "pixels".into(),
                text: "PBM (P1) or rows of 0 and 1 separated by /".into(),
                value: self.image.clone(),
            }),
            "particles" => widgets.push(Widget::Gradient {
                id: "colors".into(),
                colors: self.colors.clone(),
            }),
            "easing" => widgets.push(Widget::Curve {
                id: "points".into(),
                points: self.curve.clone(),
            }),
            _ => {}
        }
        let title = match self.id.as_str() {
            "beat" => "Analyze / refresh",
            "hands" | "difficulty" => "Analyze active line",
            _ => "Preview",
        };
        widgets.push(Widget::Button {
            id: "run".into(),
            text: title.into(),
            enabled: true,
        });
        widgets.push(Widget::Label {
            text: self.message.clone(),
        });
        Effect::Panel {
            id: "tool".into(),
            widgets,
        }
    }
    fn analyze(&self, notes: &[Value]) -> String {
        let mut rows: Vec<_> = notes
            .iter()
            .filter(|n| n["isFake"] != 1)
            .map(|n| (beat(&n["startTime"]), n["positionX"].as_f64().unwrap_or(0.)))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        if self.id == "difficulty" {
            let mut buckets = BTreeMap::new();
            for (b, _) in rows {
                *buckets.entry((b / 4.).floor() as i64).or_insert(0) += 1;
            }
            return buckets
                .into_iter()
                .take(128)
                .map(|(i, n)| format!("{}–{} · {n} notes", i * 4, i * 4 + 4))
                .collect::<Vec<_>>()
                .join("\n");
        }
        let mut hands = [(-100., -340.), (-100., 340.)];
        let mut warnings = vec![];
        for (t, x) in rows {
            let cost = |(last, px): (f64, f64)| {
                if t - last < 0.00001 {
                    f64::INFINITY
                } else {
                    (x - px).abs() / (t - last)
                }
            };
            let i = usize::from(cost(hands[1]) < cost(hands[0]));
            if cost(hands[i]) > 1800. {
                warnings.push(format!("{t:.3} · x {x:.0}"));
            }
            hands[i] = (t, x);
        }
        format!(
            "{} rapid reaches or chords over two fingers\n{}",
            warnings.len(),
            warnings.into_iter().take(64).collect::<Vec<_>>().join("\n")
        )
    }
    fn run(&mut self, c: &EditorContext) -> Result<Option<Effect>, String> {
        if self.id == "beat" {
            return Ok(Some(audio(
                "analyze",
                json!(AudioQuery {
                    version: c.version,
                    assets: None
                }),
            )));
        }
        let doc = c.chart.as_ref().ok_or("Chart snapshot unavailable")?;
        let line = &doc["judgeLineList"][c.line];
        let notes = line["notes"]
            .as_array()
            .ok_or("Select a line with a notes array")?;
        if matches!(self.id.as_str(), "difficulty" | "hands") {
            self.message = self.analyze(notes);
            return Ok(None);
        }
        let n = self.size.round().clamp(2., 128.) as usize;
        let mut tx = Transaction {
            version: c.version,
            label: format!("Studio Tools · {}", self.id),
            operations: vec![],
        };
        let base = format!("/judgeLineList/{}", c.line);
        match self.id.as_str() {
            "optimizer" => {
                let mut seen = BTreeSet::new();
                for (i, n) in notes.iter().enumerate() {
                    if !seen.insert(n.to_string()) {
                        tx.operations.push(PatchOperation::Remove {
                            path: format!("{base}/notes/{i}"),
                        });
                    }
                }
                tx.operations.reverse();
            }
            "motion" | "easing" => {
                let layer = c.workspace().map_or(0, |w| w.layer);
                let path = format!("{base}/eventLayers/{layer}/moveXEvents");
                let events = doc
                    .pointer(&path)
                    .and_then(Value::as_array)
                    .ok_or("Choose a layer with a Move X track")?;
                if events
                    .iter()
                    .any(|e| beat(&e["endTime"]) > c.beat && beat(&e["startTime"]) < c.beat + 4.)
                {
                    return Err("Choose four empty beats on Move X".into());
                }
                let f = |i: usize| {
                    let x = i as f64 / n as f64;
                    if self.id == "motion" {
                        return (x * std::f64::consts::TAU).sin() * 300.;
                    }
                    let points = &self.curve;
                    let mut y = points[0][1] as f64;
                    for p in points.windows(2) {
                        let k = ((x - f64::from(p[0][0])) / f64::from(p[1][0] - p[0][0]).max(1e-6))
                            .clamp(0., 1.);
                        y += k * f64::from(p[1][1] - p[0][1]);
                    }
                    y * 600. - 300.
                };
                let index = events
                    .iter()
                    .position(|e| beat(&e["startTime"]) >= c.beat + 4.)
                    .unwrap_or(events.len());
                for i in 0..n {
                    let value = json!({"startTime":time(c.beat+4.*i as f64/n as f64),"endTime":time(c.beat+4.*(i+1) as f64/n as f64),"start":f(i),"end":f(i+1),"easingType":1});
                    tx.operations.push(PatchOperation::Add {
                        path: format!("{path}/{}", index + i),
                        value,
                    });
                }
            }
            _ => {
                let mut pixels = vec![];
                if self.id == "image" {
                    let rows = bitmap(&self.image)?;
                    for (y, row) in rows.iter().rev().enumerate() {
                        for (x, pixel) in row.bytes().enumerate() {
                            if pixel == b'1' {
                                pixels.push((
                                    y as f64 / 8.,
                                    ((x as f64 + 0.5) / row.len() as f64 - 0.5) * 1100.,
                                ))
                            }
                        }
                    }
                } else {
                    for i in 0..n {
                        let x = if self.id == "particles" {
                            ((i * 7919 % 991) as f64 / 991. - 0.5) * 1200.
                        } else {
                            (i as f64 * std::f64::consts::FRAC_PI_4).sin() * 490.
                        };
                        pixels.push((i as f64 / if self.id == "pattern" { 4. } else { 32. }, x));
                    }
                }
                let fake = self.id != "pattern";
                for (i, (delay, x)) in pixels.into_iter().enumerate() {
                    let t = time(c.beat + delay);
                    let mut value = json!({"type":if fake{4}else{1},"startTime":t,"endTime":t,"positionX":x,"above":1,"isFake":u8::from(fake),"alpha":255,"size":if fake{0.35}else{1.},"speed":1.,"visibleTime":999999.,"yOffset":0.});
                    if self.id == "particles" {
                        let a = self.colors[0];
                        let b = self.colors[1];
                        let rgba = a
                            .into_iter()
                            .zip(b)
                            .map(|(x, y)| {
                                ((x as usize * (n - 1 - i) + y as usize * i) / (n - 1)) as u8
                            })
                            .collect::<Vec<_>>();
                        value["alpha"] = json!(rgba[3]);
                        value["tintHitEffects"] = json!(&rgba[..3]);
                        value["speed"] = json!(0.6 + (i % 9) as f64 * 0.14);
                    }
                    tx.operations.push(PatchOperation::Add {
                        path: format!("{base}/notes/-"),
                        value,
                    });
                }
            }
        }
        if tx.operations.is_empty() {
            return Err("No changes".into());
        }
        if tx.operations.len() > MAX_PATCH_OPERATIONS {
            return Err("Too many operations".into());
        }
        self.message = format!(
            "{} operations · review before applying",
            tx.operations.len()
        );
        Ok(Some(Effect::PreviewEdit { transaction: tx }))
    }
}
fn bitmap(source: &str) -> Result<Vec<String>, String> {
    let rows: Vec<String> = if let Some(source) = source.trim().strip_prefix("P1") {
        let mut parts = source.split_whitespace();
        let mut size = || {
            parts
                .next()
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|n| (1..=64).contains(n))
                .ok_or("Invalid PBM dimensions")
        };
        let (w, h) = (size()?, size()?);
        let bits = parts.collect::<String>();
        if bits.len() != w * h || !bits.is_ascii() {
            return Err("Invalid PBM data".into());
        }
        (0..h)
            .map(|y| bits[y * w..(y + 1) * w].to_owned())
            .collect()
    } else {
        source.split('/').map(String::from).collect()
    };
    if rows.len() > 64
        || rows.iter().any(|row| {
            row.len() != rows[0].len()
                || row.is_empty()
                || row.len() > 64
                || !row.bytes().all(|b| matches!(b, b'0' | b'1'))
        })
    {
        return Err("Use a rectangular bitmap up to 64 × 64".into());
    }
    Ok(rows)
}
impl Plugin for Tool {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        let mut r = Response::default();
        match request {
            Request::Activate { manifest, .. } => {
                self.id = manifest.id.rsplit('.').next().unwrap_or_default().into();
                self.message = manifest.description.clone();
                self.size = 16.;
                self.curve = vec![[0., 0.], [0.25, 0.1], [0.75, 0.9], [1., 1.]];
                self.colors = vec![[112, 218, 250, 255], [240, 108, 186, 120]];
                self.image = "01010/11111/11111/01110/00100".into();
                r.contributions.push(Contribution::Panel {
                    id: "tool".into(),
                    title: manifest.name.clone(),
                    location: PanelLocation::Window,
                    snapshot: self.id != "beat",
                });
            }
            Request::Ui { event, context } => match event.widget.as_str() {
                "count" => self.size = event.value.as_f64().unwrap_or(16.),
                "pixels" => self.image = event.value.as_str().unwrap_or_default().into(),
                "points" => {
                    self.curve =
                        serde_json::from_value(event.value.clone()).map_err(|e| e.to_string())?
                }
                "colors" => {
                    self.colors =
                        serde_json::from_value(event.value.clone()).map_err(|e| e.to_string())?
                }
                "run" => match self.run(context) {
                    Ok(Some(e)) => r.effects.push(e),
                    Err(e) => self.message = e,
                    _ => {}
                },
                _ => return Ok(r),
            },
            Request::ServiceResult { reply, context } => match &reply.outcome {
                ServiceOutcome::Error { message, .. } => self.message = message.clone(),
                ServiceOutcome::Success { value } if reply.request_id == "analyze" => {
                    let info: AudioInfo =
                        serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
                    if info.analysis_ready {
                        r.effects.push(audio(
                            "candidates",
                            json!(AudioCandidatesQuery {
                                version: context.version,
                                source: info.source,
                                offset: 0,
                                limit: 128
                            }),
                        ));
                    } else {
                        self.message = "Analysis in progress. Refresh when ready.".into();
                    }
                }
                ServiceOutcome::Success { value } => {
                    let page: AudioCandidates =
                        serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
                    self.message = format!(
                        "{} candidates\n{}",
                        page.total,
                        page.candidates
                            .iter()
                            .map(|p| format!("{:.3} s · band {}", p.seconds, p.band))
                            .collect::<Vec<_>>()
                            .join("\n")
                    );
                }
            },
            _ => return Ok(r),
        }
        r.effects.push(self.panel());
        Ok(r)
    }
}
export_plugin!(|| Tool::default());

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bitmap_and_pbm_share_the_same_geometry() {
        assert_eq!(bitmap("01/10").unwrap(), bitmap("P1 2 2 0 1 1 0").unwrap());
        for input in ["", "P1 1 2 1", "P1 65 1 0", "11/0", "abc"] {
            assert!(bitmap(input).is_err());
        }
    }
    #[test]
    fn one_hand_per_simultaneous_note() {
        let tool = Tool {
            id: "hands".into(),
            ..Default::default()
        };
        let note = json!({"startTime":[1,0,1],"positionX":30});
        assert!(
            tool.analyze(&[note.clone(), note.clone(), note])
                .starts_with("1 rapid")
        );
    }
    #[test]
    fn optimizer_removes_duplicate_indices_from_the_end() {
        let mut tool = Tool {
            id: "optimizer".into(),
            ..Default::default()
        };
        let ctx = EditorContext {
            chart: Some(json!({"judgeLineList":[{"notes":[{"type":1},{"type":1},{"type":1}]}]})),
            ..Default::default()
        };
        let Some(Effect::PreviewEdit { transaction }) = tool.run(&ctx).unwrap() else {
            panic!("expected a preview")
        };
        assert_eq!(
            json!(transaction.operations)[0]["path"],
            "/judgeLineList/0/notes/2"
        );
        assert_eq!(
            json!(transaction.operations)[1]["path"],
            "/judgeLineList/0/notes/1"
        );
    }
}
