use rscode::editor::{
    brackets::{Action, BracketPairs, Controller, Pair},
    model::{Cursor, TextModel},
};
use serde::Deserialize;
use serde_json::{json, Value};
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/brackets.json")).unwrap()
}
fn scan(m: &TextModel, first: usize, index: &mut BracketPairs) {
    m.buffer
        .visit_lines(m.buffer.line_start(first)..m.buffer.len(), |at, line| {
            for (i, &u) in line.iter().enumerate() {
                index.token(at + i, u)
            }
            true
        });
}
fn span(p: Option<usize>) -> Option<[usize; 2]> {
    p.map(|p| [p, p + 1])
}
fn pair(p: Option<Pair>) -> Option<[[usize; 2]; 2]> {
    p.map(|p| [[p.open, p.open + 1], [p.close, p.close + 1]])
}
#[test]
fn upstream_queries() {
    for q in fixture()["queries"].as_array().unwrap() {
        let mut contents = q["text"].as_str().unwrap().to_owned();
        if q["large"] == true {
            contents.push_str(" \n");
            contents.push_str(&" ".repeat(5_000_001));
        }
        let m = TextModel::new(&contents);
        if q["large"] == true {
            use rscode::editor::brackets::{legacy::Scanner, Lookup};
            let mut scanner = Scanner::new(&m.buffer, |_, _| true, None);
            let spans = |p: Option<[usize; 2]>| p.map(|[a, b]| [[a, a + 1], [b, b + 1]]);
            for row in q["rows"].as_array().unwrap() {
                let p = row[0].as_u64().unwrap() as usize;
                assert_eq!(
                    json!([
                        p,
                        spans(scanner.matched_at(p)),
                        spans(scanner.enclosing_at(p)),
                        span(scanner.next_at(p)),
                        span(scanner.previous(p))
                    ]),
                    *row
                );
            }
            continue;
        }
        let mut index = BracketPairs::default();
        scan(&m, 1, &mut index);
        for row in q["rows"].as_array().unwrap() {
            let p = row[0].as_u64().unwrap() as usize;
            assert_eq!(
                json!([
                    p,
                    pair(index.matched(p)),
                    pair(index.enclosing(p)),
                    span(index.next(p)),
                    span(index.previous(p))
                ]),
                *row,
                "text {:?}",
                m.buffer.text()
            );
        }
    }
}
#[test]
fn upstream_highlight_decorations() {
    use rscode::editor::{brackets::highlights, decoration_store::Filter};
    for case in fixture()["highlights"].as_array().unwrap() {
        let mut model = TextModel::new(case["text"].as_str().unwrap());
        let selections: Vec<[usize; 2]> =
            serde_json::from_value(case["selections"].clone()).unwrap();
        model.cursors = selections
            .into_iter()
            .map(|[anchor, active]| Cursor { anchor, active })
            .collect();
        let positions = highlights::positions(case["focus"] == true, &model.cursors);
        let mut index = BracketPairs::default();
        scan(&model, 1, &mut index);
        let marks = highlights::collect(&positions, |p| highlights::lookup(&mut &index, p));
        highlights::install(&mut model, 1, &[], &marks);
        let mut actual: Vec<_> = model
            .decorations
            .query(
                0..model.buffer.len(),
                Filter {
                    owner: 1,
                    ..Default::default()
                },
            )
            .into_iter()
            .map(|d| {
                (
                    d.range.start,
                    d.options.attributes()["description"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                )
            })
            .collect();
        actual.sort();
        assert_eq!(json!(actual), case["marks"]);
    }
}
#[derive(Deserialize)]
struct Command {
    large: bool,
    name: String,
    include: bool,
    text: String,
    before: Vec<[usize; 2]>,
    after: Vec<[usize; 2]>,
    out: String,
    events: Vec<Vec<(usize, usize, String)>>,
}
#[test]
fn upstream_actions_and_undo_groups() {
    let cmds: Vec<Command> = serde_json::from_value(fixture()["actions"].clone()).unwrap();
    for mut c in cmds {
        if c.large {
            let suffix = format!(" \n{}", " ".repeat(5_000_001));
            c.text.push_str(&suffix);
            c.out.push_str(&suffix);
        }
        let mut model = TextModel::new(&c.text);
        model.cursors = c
            .before
            .iter()
            .map(|&[anchor, active]| Cursor { anchor, active })
            .collect();
        let action = match c.name.as_str() {
            "jumpToBracket" => Action::Jump,
            "selectToBracket" => Action::Select(c.include),
            "removeBrackets" => Action::Remove,
            _ => unreachable!(),
        };
        let mut ctrl = Controller::default();
        if model.buffer.len() > rscode::editor::brackets::legacy::MAX_AST_LENGTH {
            rscode::editor::brackets::legacy::run(&mut model, action, |_, _, _| true).unwrap();
        } else {
            ctrl.run(&mut model, "plaintext", action, scan).unwrap();
        }
        assert_eq!(model.buffer.text(), c.out);
        assert_eq!(
            model
                .cursors
                .iter()
                .map(|s| [s.anchor, s.active])
                .collect::<Vec<_>>(),
            c.after
        );
        assert_eq!(model.version - 1, c.events.len() as u64);
        for _ in &c.events {
            model.undo();
        }
        assert_eq!(model.buffer.text(), c.text);
        for expected in &c.events {
            model.redo();
            let changes = &model.last_event.as_ref().unwrap().changes;
            let actual: Vec<_> = changes
                .iter()
                .map(|e| {
                    (
                        e.range_offset,
                        e.range_length,
                        String::from_utf16_lossy(&e.text),
                    )
                })
                .collect();
            assert_eq!(&actual, expected);
        }
        assert_eq!(model.buffer.text(), c.out);
    }
}
