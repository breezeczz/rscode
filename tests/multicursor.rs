use rscode::editor::{
    commands::multicursor::{self, Context, Find, Session, ACTIONS},
    model::{Cursor, TextModel},
    view_lines::ViewLines,
};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    name: String,
    id: String,
    args: Option<serde_json::Value>,
    text: String,
    eol: String,
    before: Vec<[usize; 2]>,
    after: Vec<[usize; 2]>,
    focused: bool,
    mode: String,
    find: Option<Find>,
    session: Option<Session>,
    next_session: Option<Session>,
}
#[test]
fn upstream_multicursor_actions() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("fixtures/multicursor.json")).unwrap();
    let mut errors = vec![];
    for c in cases {
        let mut m = TextModel::new(&c.text);
        m.buffer.eol = if c.eol == "\n" { "\n" } else { "\r\n" };
        m.cursors = c
            .before
            .iter()
            .map(|&[anchor, active]| Cursor { anchor, active })
            .collect();
        let rows = ViewLines::default();
        let f = c.find.unwrap_or_default();
        let ctx = Context {
            find: &f,
            mode: &c.mode,
            focused: c.focused,
            logical_line: !c.args.is_some_and(|a| a["logicalLine"] == false),
            rows: &rows,
        };
        let mut session = c.session;
        let action = ACTIONS.iter().find(|(_, _, id)| *id == c.id).unwrap().0;
        multicursor::run(&mut m, action, &mut session, &ctx).unwrap();
        let after: Vec<_> = m.cursors.iter().map(|c| [c.anchor, c.active]).collect();
        if after != c.after || session != c.next_session {
            errors.push(format!(
                "{} {}: {:?} {:?}, expected {:?} {:?}",
                c.name, c.id, after, session, c.after, c.next_session
            ));
        }
    }
    assert!(
        errors.is_empty(),
        "{} mismatches\n{}",
        errors.len(),
        errors.join("\n")
    );
}
