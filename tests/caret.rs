use rscode::editor::{
    commands::{execute, Settings, ACTIONS},
    model::{Cursor, TextModel},
};
use serde::Deserialize;
#[derive(Deserialize, Debug, PartialEq, Eq)]
struct State {
    units: Vec<u16>,
    cursors: Vec<[usize; 2]>,
}
#[derive(Deserialize)]
struct Case {
    id: String,
    eol: String,
    before: State,
    after: State,
    changes: Vec<Vec<(usize, usize, Vec<u16>)>>,
    undo: Option<State>,
    redo: Option<State>,
}
fn state(m: &TextModel) -> State {
    State {
        units: m.buffer.slice(0..m.buffer.len()),
        cursors: m.cursors.iter().map(|c| [c.anchor, c.active]).collect(),
    }
}
#[test]
fn upstream_caret_actions_edits_selections_and_undo() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("fixtures/caret.json")).unwrap();
    for c in cases {
        let mut m = TextModel::new(&String::from_utf16(&c.before.units).unwrap());
        m.buffer.eol = if c.eol == "\r\n" { "\r\n" } else { "\n" };
        m.cursors = c
            .before
            .cursors
            .iter()
            .map(|&[anchor, active]| Cursor { anchor, active })
            .collect();
        let cmd = ACTIONS.iter().find(|(_, _, id)| *id == c.id).unwrap().0;
        execute(&mut m, cmd, &Settings::default()).unwrap();
        let actual: Vec<Vec<_>> = m
            .last_event
            .iter()
            .map(|e| {
                e.changes
                    .iter()
                    .map(|op| (op.range_offset, op.range_length, op.text.clone()))
                    .collect()
            })
            .collect();
        assert_eq!(state(&m), c.after, "{} {:?}", c.id, c.before);
        assert_eq!(actual, c.changes, "{} {:?}", c.id, c.before);
        if let (Some(undo), Some(redo)) = (c.undo, c.redo) {
            m.undo();
            assert_eq!(state(&m), undo, "undo {} {:?}", c.id, c.before);
            m.redo();
            assert_eq!(state(&m), redo, "redo {} {:?}", c.id, c.before);
        }
    }
}
