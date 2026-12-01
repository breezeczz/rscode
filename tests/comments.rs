use rscode::editor::{
    commands::comment::{self, Action, Comments, Preflight},
    model::{Cursor, TextModel},
};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    name: String,
    block: bool,
    #[serde(rename = "type")]
    kind: u8,
    spaces: bool,
    ignore_empty: bool,
    ignore_first: bool,
    indent: usize,
    config: Comments,
    text: String,
    eol: String,
    before: [usize; 2],
    after: [usize; 2],
    out: String,
    changes: Vec<Vec<(usize, usize, String)>>,
}
fn action(t: u8) -> Action {
    [Action::Toggle, Action::Add, Action::Remove][t as usize]
}
#[test]
fn preflight_and_indentation() {
    let d: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/comments.json")).unwrap();
    for t in d["preflight"].as_array().unwrap() {
        let texts: Vec<_> = t["text"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().encode_utf16().collect::<Vec<_>>())
            .collect();
        let mut data: Vec<Preflight> = serde_json::from_value(t["before"].clone()).unwrap();
        let yes = |k: &str| t[k].as_bool().unwrap();
        let remove = comment::analyze(
            action(t["type"].as_u64().unwrap() as u8),
            yes("space"),
            yes("empty"),
            yes("first"),
            yes("noIndent"),
            &texts,
            &mut data,
        );
        assert_eq!(remove, t["result"]["shouldRemoveComments"]);
        assert_eq!(
            data,
            serde_json::from_value::<Vec<Preflight>>(t["result"]["lines"].clone()).unwrap()
        );
    }
    for t in d["normalize"].as_array().unwrap() {
        let texts: Vec<_> = t["text"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().encode_utf16().collect::<Vec<_>>())
            .collect();
        let mut data: Vec<Preflight> = serde_json::from_value(t["before"].clone()).unwrap();
        comment::align(&texts, &mut data, t["size"].as_u64().unwrap() as usize);
        assert_eq!(
            data,
            serde_json::from_value::<Vec<Preflight>>(t["after"].clone()).unwrap()
        );
    }
}
#[test]
fn comment_commands() {
    let d: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/comments.json")).unwrap();
    let cases: Vec<Case> = serde_json::from_value(d["commands"].clone()).unwrap();
    let mut issues = vec![];
    for c in cases {
        let mut m = TextModel::new(&c.text);
        m.buffer.eol = if c.eol == "\n" { "\n" } else { "\r\n" };
        m.cursors = vec![Cursor {
            anchor: c.before[0],
            active: c.before[1],
        }];
        let a = if c.block {
            Action::Block
        } else {
            action(c.kind)
        };
        comment::run(
            &mut m,
            a,
            &c.config,
            c.indent,
            c.spaces,
            c.ignore_empty,
            c.ignore_first,
        )
        .unwrap();
        let cur = m.cursors[0];
        let changes = m
            .last_event
            .iter()
            .map(|e| {
                e.changes
                    .iter()
                    .map(|c| {
                        (
                            c.range_offset,
                            c.range_length,
                            String::from_utf16_lossy(&c.text),
                        )
                    })
                    .collect()
            })
            .collect::<Vec<Vec<_>>>();
        if m.buffer.text() != c.out || [cur.anchor, cur.active] != c.after || changes != c.changes {
            issues.push(format!(
                "{}: {:?} {:?} {:?}; expected {:?} {:?} {:?}",
                c.name,
                m.buffer.text(),
                cur,
                changes,
                c.out,
                c.after,
                c.changes
            ));
        }
    }
    assert!(
        issues.is_empty(),
        "{} mismatches\n{}",
        issues.len(),
        issues.join("\n")
    );
}
