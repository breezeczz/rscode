use rscode::editor::{
    model::{Cursor, TextModel},
    value_replace::{next_value, Highlight, Request},
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
fn fixtures() -> Value {
    serde_json::from_str(include_str!("fixtures/value-replace.json")).unwrap()
}
fn cursors(v: &Value) -> Vec<Cursor> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|c| Cursor {
            anchor: c[0].as_u64().unwrap() as usize,
            active: c[1].as_u64().unwrap() as usize,
        })
        .collect()
}
fn state(m: &TextModel) -> Value {
    json!({"text":m.buffer.text(),"cs":m.cursors.iter().map(|c|[c.anchor,c.active]).collect::<Vec<_>>()})
}
fn decoration(m: &TextModel, mark: Option<&Highlight>) -> Value {
    json!(mark
        .and_then(|h| m.decorations.get(h.id))
        .map(|d| json!([
            d.range.start,
            d.range.end,
            d.options.attributes()["className"],
            d.options.attributes()["stickiness"]
        ]))
        .into_iter()
        .collect::<Vec<_>>())
}
#[test]
fn original_numeric_and_text_value_sets() {
    for c in fixtures()["values"].as_array().unwrap() {
        assert_eq!(
            json!(next_value(c[0].as_str().unwrap(), c[1] == true)),
            c[2],
            "{c}"
        );
    }
}
#[test]
fn original_worker_controller_edits_and_undo() {
    for c in fixtures()["actions"].as_array().unwrap() {
        let before = &c["before"];
        let mut m = TextModel::new(before["text"].as_str().unwrap());
        m.cursors = cursors(&before["cs"]);
        let mut mark = None;
        if let Some(req) = Request::capture(&m) {
            if let Some(edit) = req.resolve(&m.buffer, c["id"].as_str().unwrap().ends_with(".down"))
            {
                if let Some(r) = req.apply(&mut m, edit).unwrap() {
                    mark = Some(Highlight::install(&mut m, 7, r, Instant::now(), None));
                }
            }
        }
        assert_eq!(state(&m), c["after"], "{c}");
        assert_eq!(decoration(&m, mark.as_ref()), c["mark"], "{c}");
        let ops: Vec<_> = m
            .last_event
            .iter()
            .map(|e| {
                e.changes
                    .iter()
                    .map(|op| {
                        json!([
                            op.range_offset,
                            op.range_length,
                            String::from_utf16_lossy(&op.text)
                        ])
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(json!(ops), c["changes"]);
        if let Some(undo) = c.get("undo") {
            m.undo();
            assert_eq!(state(&m), *undo);
            m.redo();
            assert_eq!(state(&m), c["redo"]);
        }
    }
}
#[test]
fn original_stale_replies_and_decoration_timeout() {
    let f = fixtures();
    let mut m = TextModel::new("100");
    let start = Instant::now();
    let mut mark = None;
    for (i, (ms, execute)) in [
        (0, true),
        (349, false),
        (349, true),
        (350, false),
        (698, false),
        (699, false),
    ]
    .into_iter()
    .enumerate()
    {
        let now = start + Duration::from_millis(ms);
        if execute {
            let req = Request::capture(&m).unwrap();
            let edit = req.resolve(&m.buffer, true).unwrap();
            let r = req.apply(&mut m, edit).unwrap().unwrap();
            mark = Some(Highlight::install(&mut m, 1, r, now, mark.take()));
        }
        if mark.as_ref().is_some_and(|h| now >= h.deadline) {
            mark.take().unwrap().clear(&mut m, 1);
        }
        assert_eq!(decoration(&m, mark.as_ref()), f["timer"][i]);
    }
    for c in f["stale"].as_array().unwrap() {
        let mut m = TextModel::new("true 12");
        let req = Request::capture(&m).unwrap();
        let first = req.resolve(&m.buffer, true).unwrap();
        let mut mark = None;
        match c["change"].as_str().unwrap() {
            "cursor" => {
                m.select(2, 2);
                assert!(req.apply(&mut m, first).unwrap().is_none());
            }
            "edit" => {
                m.select(7, 7);
                m.insert("!", false).unwrap();
                m.select(0, 0);
                assert!(req.apply(&mut m, first).unwrap().is_none());
            }
            "supersede" => {
                let second = req.resolve(&m.buffer, false).unwrap();
                let r = req.apply(&mut m, second).unwrap().unwrap();
                mark = Some(Highlight::install(&mut m, 1, r, start, None));
                assert!(req.apply(&mut m, first).unwrap().is_none());
            }
            op => panic!("{op}"),
        }
        assert_eq!(state(&m), c["after"]);
        assert_eq!(decoration(&m, mark.as_ref()), c["mark"]);
    }
}
