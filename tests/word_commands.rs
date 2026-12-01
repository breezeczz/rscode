use rscode::editor::{
    commands::word::{self, ACTIONS},
    model::{Cursor, TextModel},
};
use serde::Deserialize;
#[derive(Deserialize, PartialEq, Debug)]
struct State {
    text: String,
    cursors: Vec<[usize; 2]>,
}
#[derive(Deserialize)]
struct Case {
    policy: word::PairDeletion,
    id: String,
    name: String,
    before: State,
    after: State,
    changes: Vec<Vec<(usize, usize, String)>>,
    separators: String,
    locales: Vec<String>,
    eol: String,
    args: Option<serde_json::Value>,
}
#[test]
fn upstream_word_commands() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/word-commands.json")).unwrap();
    let mut issues = vec![];
    for t in cases {
        let mut m = TextModel::new(&t.before.text);
        m.buffer.eol = if t.eol == "\r\n" { "\r\n" } else { "\n" };
        m.cursors = t
            .before
            .cursors
            .iter()
            .map(|&[anchor, active]| Cursor { anchor, active })
            .collect();
        let cmd = ACTIONS.iter().find(|(_, _, id)| *id == t.id).unwrap().0;
        word::run(
            &mut m,
            cmd,
            &t.separators,
            t.locales.first().map(String::as_str),
            t.args.is_some_and(|a| a["onlyWord"] == true),
            &t.policy,
        )
        .unwrap();
        let result = State {
            text: m.buffer.text(),
            cursors: m.cursors.iter().map(|c| [c.anchor, c.active]).collect(),
        };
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
        if result != t.after || changes != t.changes {
            issues.push(format!(
                "{} {} {:?} got {:?} {:?}, expected {:?} {:?}",
                t.name, t.id, t.before, result, changes, t.after, t.changes
            ));
        }
    }
    assert!(
        issues.is_empty(),
        "{} word mismatches:\n{}",
        issues.len(),
        issues.join("\n")
    );
}
