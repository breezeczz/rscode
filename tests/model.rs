use rscode::editor::{
    format::{apply_formatted, json},
    model::{Edit, TextModel},
    piece_tree::normalize_eol,
};
use serde::Deserialize;
#[derive(Deserialize)]
struct Scenario {
    initial: String,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
struct Step {
    action: serde_json::Value,
    text: String,
    version: u64,
    alt: u64,
    events: Vec<Event>,
}
#[derive(Deserialize)]
struct Event {
    version: u64,
    undo: bool,
    redo: bool,
    changes: Vec<(usize, usize, String)>,
}
#[test]
fn edit_undo_redo_events_from_upstream() {
    let cases: Vec<Scenario> = serde_json::from_str(include_str!("fixtures/model.json")).unwrap();
    for c in cases {
        let mut m = TextModel::new(&c.initial);
        for step in c.steps {
            if let Some(op) = step.action.as_str() {
                match op {
                    "undo" => m.undo(),
                    "redo" => m.redo(),
                    _ => panic!("{op}"),
                }
            } else {
                let ops: Vec<(usize, usize, String)> = serde_json::from_value(step.action).unwrap();
                let edits = ops
                    .into_iter()
                    .map(|(a, b, text)| Edit {
                        range: a..b,
                        text: normalize_eol(&text, m.buffer.eol).encode_utf16().collect(),
                    })
                    .collect();
                m.apply(edits, false).unwrap();
            }
            assert_eq!(m.buffer.text(), step.text);
            assert_eq!((m.version, m.alternative_version), (step.version, step.alt));
            let expected = &step.events[0];
            let actual = m.last_event.as_ref().unwrap();
            assert_eq!(
                (actual.version, actual.is_undoing, actual.is_redoing),
                (expected.version, expected.undo, expected.redo)
            );
            let changes: Vec<_> = actual
                .changes
                .iter()
                .map(|c| {
                    (
                        c.range_offset,
                        c.range_length,
                        String::from_utf16_lossy(&c.text),
                    )
                })
                .collect();
            assert_eq!(changes, expected.changes);
        }
    }
}
#[test]
fn typed_words_group_at_spaces() {
    let mut m = TextModel::new("");
    for c in "abc def".chars() {
        m.insert(&c.to_string(), true).unwrap();
    }
    m.undo();
    assert_eq!(m.buffer.text(), "abc");
    m.redo();
    assert_eq!(m.buffer.text(), "abc def");
    m.mark_saved();
    assert!(!m.dirty());
    m.undo();
    assert!(m.dirty());
    m.redo();
    assert!(!m.dirty());
}
#[test]
fn json_preserves_lexemes_and_rejects_stale_format() {
    let original = r#"{"z":1.000,"z":9e25,"x":["\u00e9",{}]}"#;
    let formatted = json(original, "\n").unwrap();
    assert!(formatted.contains("1.000"));
    assert!(formatted.contains("9e25"));
    assert_eq!(formatted.matches("\"z\"").count(), 2);
    let mut m = TextModel::new(original);
    apply_formatted(&mut m, 1, &formatted).unwrap();
    m.undo();
    assert_eq!(m.buffer.text(), original);
    assert!(apply_formatted(&mut m, 1, "{}").is_err());
    assert!(json("{oops", "\n").is_err());
}
#[test]
fn snapshot_isolation_and_line_normalization() {
    let mut m = TextModel::new("\u{feff}a\r\nb\r\nc\nd😀");
    let snapshot = m.buffer.clone();
    m.insert("中", false).unwrap();
    let mut bytes = vec![];
    snapshot.write_utf8(&mut bytes).unwrap();
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        "\u{feff}a\r\nb\r\nc\r\nd😀"
    );
    assert_eq!(m.buffer.position_at(m.buffer.len()).column, 4);
}
#[test]
fn eol_and_bom_switching() {
    let mut m = TextModel::new("one\r\ntwo\r\nthree");
    assert_eq!(m.buffer.eol, "\r\n");
    assert!(!m.buffer.bom);
    m.select(7, 7);
    assert!(m.set_eol("\n").unwrap());
    assert_eq!(m.buffer.eol, "\n");
    assert_eq!(m.buffer.text(), "one\ntwo\nthree");
    assert_eq!(m.buffer.position_at(m.cursors[0].active).line, 2);
    assert_eq!(m.buffer.position_at(m.cursors[0].active).column, 3);
    assert!(m.dirty());
    assert!(m.set_bom(true));
    let mut out = vec![];
    m.buffer.write_utf8(&mut out).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "\u{feff}one\ntwo\nthree");
    assert!(!m.set_bom(true));
    assert!(m.set_bom(false));
    let mut out = vec![];
    m.buffer.write_utf8(&mut out).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "one\ntwo\nthree");
}
