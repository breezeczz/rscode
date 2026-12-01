use rscode::editor::{
    clipboard::{self, Metadata, PasteOptions},
    column_selection::{Rectangle, ACTIONS},
    core::Position,
    folding::model::HiddenLines,
    model::{Cursor, TextModel},
    navigation::Context,
    piece_tree::PieceTree,
    view_lines::{ViewLines, WrapIndex},
};
use serde::Deserialize;
use serde_json::Value;
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/columns.json")).unwrap()
}
fn cursors(values: &[[usize; 2]]) -> Vec<Cursor> {
    values
        .iter()
        .map(|&[anchor, active]| Cursor { anchor, active })
        .collect()
}
fn pairs(c: &[Cursor]) -> Vec<[usize; 2]> {
    c.iter().map(|v| [v.anchor, v.active]).collect()
}
#[derive(Deserialize)]
struct Column {
    name: String,
    id: String,
    args: Value,
    text: String,
    tab: usize,
    page: usize,
    before: Rectangle,
    after: Rectangle,
    wrap: isize,
    hidden: Vec<[usize; 2]>,
    selections: Vec<[usize; 2]>,
}
#[test]
fn upstream_column_select() {
    let data: Vec<Column> = serde_json::from_value(fixture()["columns"].clone()).unwrap();
    for c in data {
        let b = PieceTree::new(&c.text);
        let idx = if c.wrap < 0 {
            WrapIndex::default()
        } else {
            WrapIndex::compute(&b, c.wrap as usize, || true).unwrap()
        };
        let rows = ViewLines::new(
            idx.into(),
            &HiddenLines::from_intervals(c.hidden.into_iter().map(|[a, z]| (a, z))),
        );
        let ctx = Context {
            buffer: &b,
            rows: &rows,
            first: Position::new(1, 1),
            last: Position::new(rows.total(b.line_count()), 1),
            tab: c.tab,
            sticky_tabs: false,
            page: c.page,
        };
        let result = if c.id == "columnSelect" {
            c.before.mouse(
                &ctx,
                c.args["viewPosition"]["lineNumber"].as_u64().unwrap() as usize,
                c.args["mouseColumn"].as_u64().unwrap() as usize - 1,
                c.args["doColumnSelect"].as_bool().unwrap_or(false),
            )
        } else {
            c.before.step(
                &ctx,
                ACTIONS.iter().find(|(_, _, id)| *id == c.id).unwrap().0,
            )
        };
        assert_eq!(result, c.after, "{}", c.name);
        let selections = rscode::editor::commands::multicursor::normalize(
            result.rows(&ctx).into_iter().map(|s| s.model).collect(),
        );
        assert_eq!(pairs(&selections), c.selections, "{}", c.name);
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Paste {
    name: String,
    text: String,
    eol: String,
    before: Vec<[usize; 2]>,
    payload: Value,
    tab: usize,
    spread: bool,
    overtype: bool,
    read_only: bool,
    out: String,
    after: Vec<[usize; 2]>,
    events: Vec<Vec<(usize, usize, String)>>,
}
#[test]
fn upstream_paste_and_history() {
    let cases: Vec<Paste> = serde_json::from_value(fixture()["paste"].clone()).unwrap();
    let mut errors = vec![];
    for t in cases {
        let mut m = TextModel::new(&t.text);
        m.buffer.eol = if t.eol == "\n" { "\n" } else { "\r\n" };
        m.cursors = cursors(&t.before);
        let opt = PasteOptions {
            tab: t.tab,
            spread: t.spread,
            overtype: t.overtype,
            read_only: t.read_only,
        };
        let md = Metadata {
            version: 1,
            is_from_empty_selection: t.payload["onLine"] == true,
            is_block: t.payload["block"] == true,
            multicursor_text: serde_json::from_value(t.payload["multicursor"].clone()).unwrap(),
            mode: None,
        };
        let result = clipboard::paste(&mut m, t.payload["text"].as_str().unwrap(), Some(&md), &opt);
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
        if result.is_err()
            || m.buffer.text() != t.out
            || pairs(&m.cursors) != t.after
            || changes != t.events
        {
            errors.push(format!(
                "{}: {result:?} {:?} {:?} {:?}, expected {:?} {:?} {:?}",
                t.name,
                m.buffer.text(),
                pairs(&m.cursors),
                changes,
                t.out,
                t.after,
                t.events
            ));
            continue;
        }
        if !t.events.is_empty() {
            m.undo();
            assert_eq!((m.buffer.text(), pairs(&m.cursors)), (t.text, t.before));
            m.redo();
            assert_eq!((m.buffer.text(), pairs(&m.cursors)), (t.out, t.after));
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
#[derive(Deserialize)]
struct Cut {
    name: String,
    text: String,
    eol: String,
    before: Vec<[usize; 2]>,
    empty: bool,
    after: Vec<[usize; 2]>,
    out: String,
    events: Vec<Vec<(usize, usize, String)>>,
}
#[test]
fn upstream_cut() {
    let cuts: Vec<Cut> = serde_json::from_value(fixture()["cut"].clone()).unwrap();
    for t in cuts {
        let mut m = TextModel::new(&t.text);
        m.buffer.eol = if t.eol == "\n" { "\n" } else { "\r\n" };
        m.cursors = cursors(&t.before);
        clipboard::cut(&mut m, t.empty).unwrap();
        assert_eq!(m.buffer.text(), t.out, "{}", t.name);
        assert_eq!(pairs(&m.cursors), t.after, "{}", t.name);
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
        assert_eq!(changes, t.events, "{}", t.name);
    }
}
#[test]
fn upstream_file_list_paste() {
    for row in fixture()["files"].as_array().unwrap() {
        let paths: Vec<String> = serde_json::from_value(row["paths"].clone()).unwrap();
        assert_eq!(
            clipboard::file_list_text(&paths),
            row["text"].as_str().unwrap()
        );
        assert!(row["metadata"].is_null());
    }
}
#[test]
fn upstream_copy_metadata() {
    let d = fixture();
    for t in d["copies"].as_array().unwrap() {
        let mut b = PieceTree::new(t["text"].as_str().unwrap());
        b.eol = if t["eol"] == "\n" { "\n" } else { "\r\n" };
        let selection: Vec<[usize; 2]> = serde_json::from_value(t["selections"].clone()).unwrap();
        let copy = clipboard::copy(
            &b,
            &cursors(&selection),
            t["empty"] == true,
            t["block"] == true,
            true,
        );
        let observed = serde_json::json!({"text":copy.text,"multi":copy.metadata.multicursor_text,"isBlock":copy.metadata.is_block,"fromEmpty":copy.metadata.is_from_empty_selection,"sourceRanges":copy.ranges.iter().map(|r|[r.start,r.end]).collect::<Vec<_>>()});
        assert_eq!(observed, t["result"], "{}", t["name"]);
    }
}
