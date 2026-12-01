use rscode::editor::{
    commands::{self, Settings, ACTIONS},
    model::{Cursor, TextModel},
};
use serde::Deserialize;
#[derive(Deserialize, Debug, PartialEq)]
struct State {
    text: String,
    cursors: Vec<[usize; 2]>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    cmd: String,
    before: State,
    after: State,
    changes: Vec<Vec<(usize, usize, String)>>,
    eol: String,
    options: serde_json::Value,
    config: Option<serde_json::Value>,
    indent: Option<usize>,
    #[serde(default)]
    direct: bool,
}
#[test]
fn upstream_line_command_text_selections_and_edits() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/line-commands.json")).unwrap();
    let mut failures = Vec::new();
    for c in cases {
        let mut m = TextModel::new(&c.before.text);
        m.buffer.eol = if c.eol == "\n" { "\n" } else { "\r\n" };
        m.cursors = c
            .before
            .cursors
            .iter()
            .map(|&[anchor, active]| Cursor { anchor, active })
            .collect();
        let (action, _, _) = ACTIONS.iter().find(|(_, _, id)| *id == c.cmd).unwrap();
        let op = &c.options;
        let settings = Settings {
            tab_size: op["tabSize"].as_u64().unwrap() as usize,
            indent_size: op["indentSize"].as_u64().unwrap() as usize,
            spaces: op["insertSpaces"].as_bool().unwrap(),
            full_indent: c.indent == Some(4),
            language_rules: c.config.unwrap_or_default(),
        };
        if let Err(e) = commands::execute_with_context(&mut m, *action, &settings, c.direct) {
            failures.push(format!("{}: {e}", c.name));
            continue;
        }
        let got = State {
            text: m.buffer.text(),
            cursors: m.cursors.iter().map(|c| [c.anchor, c.active]).collect(),
        };
        let ops = m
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
        if got != c.after || ops != c.changes {
            failures.push(format!(
                "{}\n  got {:?} {:?}\n want {:?} {:?}",
                c.name, got, ops, c.after, c.changes
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
