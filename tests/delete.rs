use rscode::editor::{
    commands::{
        delete,
        pairs::{self, Closed, Language},
    },
    model::{ContentChanged, Cursor, TextModel},
    navigation::{atomic_position, TabDirection},
    view_settings::ViewSettings,
};
use serde_json::{json, Value};
use std::sync::LazyLock;
static DATA: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("fixtures/delete.json")).unwrap());
fn us(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}
fn cursors(v: &Value) -> Vec<Cursor> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| Cursor {
            anchor: us(&p[0]),
            active: us(&p[1]),
        })
        .collect()
}
fn snap(m: &TextModel) -> Value {
    json!({"text":m.buffer.text(),"cursors":m.cursors.iter().map(|c|[c.anchor,c.active]).collect::<Vec<_>>()})
}
fn change(event: &ContentChanged) -> Value {
    json!(event
        .changes
        .iter()
        .map(|c| json!([
            c.range_offset,
            c.range_length,
            String::from_utf16_lossy(&c.text)
        ]))
        .collect::<Vec<_>>())
}
struct Observed<'a>(&'a Value);
impl pairs::Syntax for Observed<'_> {
    fn cheap(&self, _: &TextModel, n: usize) -> bool {
        self.0["cheap"][n.to_string()].as_bool().unwrap_or(true)
    }
    fn token(&mut self, _: &TextModel, at: usize, neutral: Option<u16>) -> u8 {
        let v = match neutral {
            None => &self.0["prev"][at.to_string()],
            Some(ch) => &self.0["neutral"][format!("{at},{ch}")],
        };
        v.as_u64().unwrap_or(0) as u8
    }
    fn unmatched(&mut self, _: &TextModel, at: usize, open: &[u16]) -> bool {
        self.0["orphans"][format!("{at},{}", String::from_utf16_lossy(open))]
            .as_bool()
            .unwrap_or(false)
    }
}
fn model(state: &Value, eol: &str) -> TextModel {
    let mut m = TextModel::new(state["text"].as_str().unwrap());
    m.buffer.eol = if eol == "\r\n" { "\r\n" } else { "\n" };
    m.cursors = cursors(&state["cursors"]);
    m
}
fn options(v: &Value) -> ViewSettings {
    let mut obj = json!({});
    for (name, val) in v.as_object().unwrap() {
        obj[format!("editor.{name}")] = val.clone();
    }
    ViewSettings::read(&Value::Null, &obj, "plaintext")
}
fn step(
    m: &mut TextModel,
    closed: &mut Closed,
    record: &Value,
    lang: &[Language],
) -> Result<(), String> {
    if let Some(history) = record["history"].as_str() {
        match history {
            "undo" => m.undo(),
            _ => m.redo(),
        }
    } else if record["select"].is_array() {
        m.cursors = cursors(&record["select"]);
        m.stop_group();
    } else {
        let info = &DATA["options"][us(&record["opts"])];
        let opts = options(info);
        let rules = &lang[us(&info["lang"])];
        let cfg = &opts.pair_settings;
        m.indentation.tab_size = us(&info["tab"]);
        m.indentation.indent_size = Some(us(&info["indent"]));
        m.indentation.insert_spaces = info["spaces"] == true;
        if snap(m) != record["before"] {
            return Err(format!("initial {} vs {}", snap(m), record["before"]));
        }
        let action = record["action"].as_str().unwrap();
        let version = m.version;
        let mut changes = vec![];
        if let Some(text) = action.strip_prefix("text ") {
            let mut chars = text.chars().peekable();
            while let Some(ch) = chars.next() {
                m.insert(&ch.to_string(), true)?;
                if chars.peek().is_some() {
                    changes.push(change(m.last_event.as_ref().unwrap()));
                }
            }
        } else if action == "compositionEnd" {
            let pre = model(&record["compositionStart"], m.buffer.eol);
            let snapshot = pairs::Composition::capture(&pre);
            let input = pairs::Input {
                language: rules,
                config: cfg,
                owner: 1,
                separators: &opts.word_separators,
            };
            input.composition_end(m, closed, snapshot, &mut Observed(&record["syntax"]))?;
        } else if let Some(ch) = action.strip_prefix("type ") {
            let input = pairs::Input {
                language: rules,
                config: cfg,
                owner: 1,
                separators: &opts.word_separators,
            };
            if let Some(events) = input.type_char(
                m,
                closed,
                ch.encode_utf16().next().unwrap(),
                &mut Observed(&record["syntax"]),
                record["composing"] == true,
            )? {
                changes.extend(events.iter().map(|e| change(e)));
            } else {
                m.insert(ch, true)?;
            }
        } else {
            let tracked = closed.ranges(m);
            let config = delete::Options {
                use_tab_stops: opts.use_tab_stops,
                sticky_tab_stops: opts.sticky_tab_stops,
                trim_whitespace: opts.trim_whitespace_on_delete,
                auto_delete: cfg.delete,
                close_quotes: cfg.quotes != pairs::Strategy::Never,
                close_brackets: cfg.brackets != pairs::Strategy::Never,
            };
            delete::run(m, action == "right", &config, &rules.pairs, &tracked)?;
        }
        if version != m.version {
            changes.push(change(m.last_event.as_ref().unwrap()));
        }
        if json!(changes) != record["changes"] {
            return Err(format!(
                "events {} vs {}",
                json!(changes),
                record["changes"]
            ));
        }
    }
    closed.validate(m, &m.cursors.clone());
    if record.get("after").is_some() && snap(m) != record["after"] {
        return Err(format!("result {} vs {}", snap(m), record["after"]));
    }
    if json!(closed.decorations(m)) != record["afterMarks"] {
        return Err(format!(
            "marks {:?} vs {}",
            closed.decorations(m),
            record["afterMarks"]
        ));
    }
    Ok(())
}
#[test]
fn original_cursor_edits_and_decorations() {
    let lang = DATA["languages"]
        .as_array()
        .unwrap()
        .iter()
        .map(Language::new)
        .collect::<Vec<_>>();
    let mut errors = vec![];
    for (i, record) in DATA["original"].as_array().unwrap().iter().enumerate() {
        let mut m = model(&record["before"], record["eol"].as_str().unwrap_or("\n"));
        let mut closed = Closed::default();
        for group in record["beforeMarks"].as_array().unwrap() {
            closed.register(
                &mut m,
                1,
                &serde_json::from_value::<Vec<[usize; 4]>>(group.clone()).unwrap(),
            );
        }
        if let Err(e) = step(&mut m, &mut closed, record, &lang) {
            errors.push(format!("{i} {} {} {e}", record["title"], record["action"]));
        }
    }
    assert!(
        errors.is_empty(),
        "{} differences\n{}",
        errors.len(),
        errors.join("\n")
    );
}
#[test]
fn incremental_unmatched_closers_from_original_bracket_tree() {
    use rscode::editor::{brackets::BracketPairs, piece_tree::normalize_eol};
    for sequence in DATA["balance"].as_array().unwrap() {
        let mut m = model(
            &json!({"text":sequence[0]["text"],"cursors":[[0,0]]}),
            if sequence[0]["text"].as_str().unwrap().contains("\r\n") {
                "\r\n"
            } else {
                "\n"
            },
        );
        let mut tree = BracketPairs::default();
        for state in sequence.as_array().unwrap() {
            let edit = &state["edit"];
            let mut from = 0;
            if edit.is_array() {
                let a = us(&edit[0]);
                let z = us(&edit[1]);
                from = m.buffer.line_start(m.buffer.position_at(a).line);
                m.buffer.replace(
                    a..z,
                    &normalize_eol(edit[2].as_str().unwrap(), m.buffer.eol)
                        .encode_utf16()
                        .collect::<Vec<_>>(),
                );
            }
            assert_eq!(m.buffer.text(), state["text"]);
            tree.rewind(from);
            for (i, u) in m.buffer.slice(from..m.buffer.len()).into_iter().enumerate() {
                tree.token(i + from, u);
            }
            for q in state["queries"].as_array().unwrap() {
                for (i, ch) in [40, 91, 123].into_iter().enumerate() {
                    assert_eq!(
                        tree.unmatched_after(us(&q[0]), ch),
                        q[i + 1] == true,
                        "{} {q} {ch}",
                        state["text"]
                    );
                }
            }
        }
    }
}
#[test]
fn unicode_left_delete_offsets() {
    for r in DATA["unicode"].as_array().unwrap() {
        let units: Vec<u16> = serde_json::from_value(r[0].clone()).unwrap();
        let mut b = rscode::editor::piece_tree::PieceTree::new("");
        b.replace(0..0, &units);
        for (at, to) in r[1].as_array().unwrap().iter().enumerate() {
            assert_eq!(delete::left_offset(&b, at), us(to), "{r} at {at}");
        }
    }
}
#[test]
fn commands_and_undo_stops_in_sequence() {
    let lang = DATA["languages"]
        .as_array()
        .unwrap()
        .iter()
        .map(Language::new)
        .collect::<Vec<_>>();
    let mut errors = vec![];
    for (i, flow) in DATA["flows"].as_array().unwrap().iter().enumerate() {
        let mut m = model(&flow["before"], flow["eol"].as_str().unwrap());
        let mut closed = Closed::default();
        for (j, record) in flow["steps"].as_array().unwrap().iter().enumerate() {
            if let Err(e) = step(&mut m, &mut closed, record, &lang) {
                errors.push(format!("{i}/{j} {e}"));
                break;
            }
        }
    }
    assert!(
        errors.is_empty(),
        "{} differences\n{}",
        errors.len(),
        errors.join("\n")
    );
}
#[test]
fn atomic_positions_from_the_upstream_suite() {
    for r in DATA["whitespace"].as_array().unwrap() {
        let line = r[0].as_str().unwrap().encode_utf16().collect::<Vec<_>>();
        let (p, v) =
            rscode::editor::navigation::whitespace_visible_column(&line, us(&r[1]), us(&r[2]))
                .map_or((None, -1), |(p, v)| (p, v as i64));
        let (a, b) = p.map_or((-1, -1), |(a, b)| (a as i64, b as i64));
        assert_eq!(json!([a, b, v]), r[3], "{r}");
    }
    for r in DATA["atomic"].as_array().unwrap() {
        let text = r[0].as_str().unwrap().encode_utf16().collect::<Vec<_>>();
        let direction = match us(&r[3]) {
            0 => TabDirection::Left,
            1 => TabDirection::Right,
            _ => TabDirection::Nearest,
        };
        let actual = atomic_position(&text, us(&r[1]), us(&r[2]), direction);
        assert_eq!(
            actual.map_or(-1, |n| n as i64),
            r[4].as_i64().unwrap(),
            "{r}"
        );
    }
}
