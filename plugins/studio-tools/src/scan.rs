//! Keep the guest working set independent of all unrelated lines and tracks.
use super::*;

#[derive(Default)]
pub(super) struct Scan {
    offset: usize,
    pages: usize,
    pub notes: Vec<(f64, f64)>,
    seen: BTreeSet<String>,
    bytes: usize,
    pub duplicates: Vec<usize>,
    pub insertion: usize,
}

pub(super) fn track(c: &EditorContext) -> String {
    let layer = c.workspace().map_or(0, |w| w.layer);
    format!("/judgeLineList/{}/eventLayers/{layer}/moveXEvents", c.line)
}

impl Scan {
    pub fn query(&self, id: &str, c: &EditorContext) -> Effect {
        let path = format!("/judgeLineList/{}/notes", c.line);
        let version = c.version;
        let offset = self.offset;
        let (method, arguments) = if id == "optimizer" {
            (
                "slice",
                json!(DocumentPage {
                    version,
                    path,
                    offset,
                    limit: 128
                }),
            )
        } else {
            let (path, fields) = match id {
                "motion" | "easing" => (track(c), vec!["startTime".into(), "endTime".into()]),
                "difficulty" => (path, vec!["startTime".into(), "isFake".into()]),
                _ => (
                    path,
                    vec!["startTime".into(), "positionX".into(), "isFake".into()],
                ),
            };
            (
                "rows",
                json!(DocumentRows {
                    version,
                    path,
                    fields,
                    offset,
                    limit: 512
                }),
            )
        };
        Effect::Call {
            call: ServiceCall {
                service: ServiceRef {
                    provider: "host".into(),
                    id: "document".into(),
                    version: VersionReq::STAR,
                },
                method: method.into(),
                arguments,
                request_id: format!("scan_{}", self.offset),
            },
        }
    }

    pub fn read(
        &mut self,
        id: &str,
        c: &EditorContext,
        page: DocumentItems,
    ) -> Result<bool, String> {
        let end = page.offset.saturating_add(page.items.len());
        if page.version != c.version
            || page.offset != self.offset
            || end > page.total
            || page.next_offset != (end < page.total).then_some(end)
            || (page.items.is_empty() && end < page.total)
        {
            return Err("Invalid or outdated document page".into());
        }
        // Each page costs multiple dispatches. Stop before the regular action
        // limit even for unusually large note metadata.
        self.pages += 1;
        if self.pages > 400 {
            return Err("Too much data on this line for one scan".into());
        }
        for (i, row) in page.items.iter().enumerate() {
            let index = self.offset + i;
            match id {
                "optimizer" => {
                    let key = row.to_string();
                    self.bytes += key.len();
                    if self.bytes > 16 * 1024 * 1024 || self.seen.len() >= 100_000 {
                        return Err("Too much note data to compare on this line".into());
                    }
                    if !self.seen.insert(key) {
                        self.duplicates.push(index);
                        if self.duplicates.len() > MAX_PATCH_OPERATIONS {
                            return Err("Too many duplicate notes".into());
                        }
                    }
                }
                "motion" | "easing" => {
                    let start = beat(&row["startTime"]);
                    if beat(&row["endTime"]) > c.beat && start < c.beat + 4. {
                        return Err("Choose four empty beats on Move X".into());
                    }
                    if self.insertion == index && start < c.beat + 4. {
                        self.insertion += 1;
                    }
                }
                _ if row["isFake"] != 1 && row["isFake"] != true => {
                    self.notes.push((
                        beat(&row["startTime"]),
                        row["positionX"].as_f64().unwrap_or_default(),
                    ));
                }
                _ => {}
            }
        }
        self.offset = end;
        Ok(page.next_offset.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_x_tracks_keep_insertion_order_and_check_late_overlaps() {
        let c = EditorContext {
            beat: 8.,
            ..Default::default()
        };
        let mut scan = Scan::default();
        for (i, t) in [0, 4, 12, 16].into_iter().enumerate() {
            let page = DocumentItems {
                version: c.version,
                offset: i,
                total: 4,
                next_offset: (i < 3).then_some(i + 1),
                items: vec![json!({"startTime":[t,0,1],"endTime":[t+4,0,1]})],
            };
            assert_eq!(scan.read("motion", &c, page.clone()), Ok(i < 3));
            if i == 2 {
                let mut late = page;
                late.offset += 1;
                late.next_offset = None;
                late.items[0]["startTime"] = json!([11, 0, 1]);
                assert!(scan.read("easing", &c, late).is_err());
            }
        }
        assert_eq!(scan.insertion, 2);
    }

    #[test]
    fn reject_skipped_rows_and_outdated_versions() {
        let c = EditorContext::default();
        let mut page = DocumentItems {
            version: c.version,
            offset: 1,
            total: 2,
            next_offset: None,
            items: vec![json!({})],
        };
        let mut scan = Scan::default();
        assert!(scan.read("hands", &c, page.clone()).is_err());
        page.offset = 0;
        page.total = 1;
        page.version.revision += 1;
        assert!(scan.read("difficulty", &c, page).is_err());
        assert!(scan.notes.is_empty());
    }
}
