use rscode::editor::{
    commands::{
        indentation::{self, Action, Tokens},
        Settings,
    },
    indentation::{guess, pick_description, ModelOptions, PickMode},
    model::{Cursor, TextModel},
    piece_tree::PieceTree,
    view_settings::ViewSettings,
};
use serde_json::{json, Value};
fn data() -> Value {
    serde_json::from_str(include_str!("fixtures/indent.json")).unwrap()
}
fn number(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}
fn options(o: ModelOptions) -> Value {
    json!({"tab":o.tab_size,"indent":o.indent_size.map_or(json!("tabSize"),|n|json!(n)),"spaces":o.insert_spaces})
}
fn changes(m: &TextModel) -> Vec<Vec<Value>> {
    m.last_event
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
        .collect::<Vec<_>>()
}
fn snapshot(m: &TextModel) -> Value {
    json!({"text":m.buffer.text(),"cs":m.cursors.iter().map(|c|[c.anchor,c.active]).collect::<Vec<_>>()})
}
#[test]
fn original_guess_and_model_option_lifecycle() {
    let f = data();
    for c in f["guess"].as_array().unwrap() {
        let b = PieceTree::new(f["documents"][number(&c[0])].as_str().unwrap());
        assert_eq!(
            guess(&b, number(&c[1]), c[2] == true),
            (number(&c[3]), c[4] == true),
            "{c}"
        );
    }
    for c in f["settings"].as_array().unwrap() {
        let mut v = json!({});
        for (k, val) in c["config"].as_object().unwrap() {
            v[format!("editor.{k}")] = val.clone();
        }
        let cfg = ViewSettings::read(&Value::Null, &v, "rust").indentation;
        let creation = &c["creation"];
        assert_eq!(json!(cfg.tab_size), creation["tabSize"]);
        assert_eq!(json!(cfg.detect), creation["detectIndentation"]);
        let mut m = TextModel::new(c["text"].as_str().unwrap());
        m.configure_indentation(cfg);
        assert_eq!(options(m.indentation), c["initial"]);
        m.indentation.tab_size = 8;
        assert_eq!(options(m.indentation), c["display"]);
        m.configure_indentation(cfg);
        assert_eq!(options(m.indentation), c["display"]);
        m.detect_indentation(cfg);
        assert_eq!(options(m.indentation), c["detected"]);
        m.indentation.tab_size = 7;
        assert_eq!(options(m.indentation), c["next"]);
        m.configure_indentation(cfg);
        assert_eq!(options(m.indentation), c["same"]);
        for (k, val) in c["config2"].as_object().unwrap() {
            v[format!("editor.{k}")] = val.clone();
        }
        m.configure_indentation(ViewSettings::read(&Value::Null, &v, "rust").indentation);
        assert_eq!(options(m.indentation), c["changed"]);
    }
    let long = PieceTree::new(&(" ".repeat(65536) + "text\n  two\n    four\n"));
    assert_eq!(guess(&long, 4, true), (2, true));
    let beyond = PieceTree::new(&("x\n".repeat(10000) + "\ttab\n\ttab\n"));
    assert_eq!(guess(&beyond, 4, true), (4, true));
}
#[derive(Debug, Clone, Copy)]
enum Operation<'a> {
    Command(Action),
    Type(&'a str),
    AdjustPaste,
}
fn model(c: &Value, opts: &Settings) -> TextModel {
    let before = &c["before"];
    let mut m = TextModel::new(before["text"].as_str().unwrap());
    m.buffer.eol = if c["eol"] == "\r\n" { "\r\n" } else { "\n" };
    m.cursors = before["cs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| Cursor {
            anchor: number(&v[0]),
            active: number(&v[1]),
        })
        .collect();
    m.indentation = ModelOptions {
        tab_size: opts.tab_size,
        indent_size: Some(opts.indent_size),
        insert_spaces: opts.spaces,
    };
    m
}
fn tokens_on(c: &Value, n: usize) -> Tokens {
    let t = c["types"][n - 1].as_array().unwrap();
    Tokens {
        ignored: t.iter().map(|v| number(&v[0])..number(&v[1])).collect(),
        strings: t
            .iter()
            .filter(|v| v[2] == 2)
            .map(|v| number(&v[0])..number(&v[1]))
            .collect(),
    }
}
fn check(c: &Value, a: Operation, opts: &Settings, stops: bool, auto: u8) -> Result<(), String> {
    let before = &c["before"];
    let mut m = model(c, opts);
    let tokens = |_: &TextModel, n: usize| tokens_on(c, n);
    match a {
        Operation::Command(action) => {
            indentation::execute(&mut m, action, opts, stops, auto, tokens)?
        }
        Operation::AdjustPaste => {
            let r = &c["range"];
            let a = rscode::editor::core::Position::new(number(&r[0]), number(&r[1]));
            let b = rscode::editor::core::Position::new(number(&r[2]), number(&r[3]));
            indentation::paste::adjust(
                &mut m,
                rscode::editor::core::Range::new(a, b),
                opts,
                auto,
                c["within"] == true,
                c["cheap"] == true,
                tokens,
            )?;
        }
        Operation::Type(ch) => {
            if !indentation::type_decrease(&mut m, ch, opts, auto, tokens)?
                && !indentation::electric(&mut m, ch, opts, |m, p, opening| {
                    let mut index = rscode::editor::brackets::BracketPairs::default();
                    let cursor = m.buffer.position_at(m.cursors[0].active);
                    let t = tokens(m, cursor.line);
                    let probe = (cursor.column - 1).min(
                        (m.buffer.line_end(cursor.line) - m.buffer.line_start(cursor.line))
                            .saturating_sub(1),
                    );
                    if t.ignored.iter().any(|r| r.contains(&probe)) {
                        return None;
                    }
                    for n in 1..=m.buffer.line_count() {
                        let start = m.buffer.line_start(n);
                        let t = tokens(m, n);
                        for (i, u) in m
                            .buffer
                            .slice(start..m.buffer.line_end(n))
                            .into_iter()
                            .enumerate()
                        {
                            if !(t.ignored.iter().any(|r| r.contains(&i))
                                || c["k"] == "json" && matches!(u, 40 | 41))
                            {
                                index.token(start + i, u);
                            }
                        }
                    }
                    index.matching_open(p, opening)
                })?
            {
                m.insert(ch, true)?;
            }
        }
    }
    let edits = changes(&m);
    if snapshot(&m) != c["after"] || json!(edits) != c["changes"] {
        return Err(format!(
            "{:?} expected {}, got {}, changes {:?} expected {}",
            a,
            c["after"],
            snapshot(&m),
            edits,
            c["changes"]
        ));
    }
    if c.get("id").is_some() && options(m.indentation) != c["options"] {
        return Err(format!(
            "options {} vs {}",
            options(m.indentation),
            c["options"]
        ));
    }
    if !edits.is_empty() {
        m.undo();
        if snapshot(&m) != *before {
            return Err(format!("undo {} vs {before}", snapshot(&m)));
        }
        m.redo();
        if snapshot(&m) != c["after"] {
            return Err("redo state".into());
        }
    }
    Ok(())
}
#[test]
fn original_shift_commands() {
    for (i, c) in data()["shift"].as_array().unwrap().iter().enumerate() {
        let o = &c["options"];
        let s = Settings {
            tab_size: number(&o["tabSize"]),
            indent_size: number(&o["indentSize"]),
            spaces: o["insertSpaces"] == true,
            full_indent: o["autoIndent"] == 4,
            language_rules: c["rules"].clone(),
        };
        let a = if o["isUnshift"] == true {
            Action::Outdent
        } else {
            Action::Indent
        };
        if let Err(e) = check(
            c,
            Operation::Command(a),
            &s,
            o["useTabStops"] == true,
            number(&o["autoIndent"]) as u8,
        ) {
            panic!("case {i}: {e}");
        }
    }
}
#[test]
fn original_conversion_commands_and_picker() {
    let f = data();
    for c in f["conversions"].as_array().unwrap() {
        let opts = Settings {
            tab_size: number(&c["tab"]),
            ..Settings::for_language(None)
        };
        check(
            c,
            Operation::Command(Action::Convert(c["spaces"] == true)),
            &opts,
            true,
            4,
        )
        .unwrap();
    }
    for p in f["picks"].as_array().unwrap() {
        let mut model = ModelOptions {
            tab_size: number(&p["current"]),
            indent_size: p["indent"].as_u64().map(|n| n as usize),
            insert_spaces: true,
        };
        let descriptions: Vec<_> = (1..=8)
            .map(|n| pick_description(n, model.tab_size, number(&p["configured"])))
            .collect();
        assert_eq!(p["choices"], json!(descriptions));
        assert_eq!(p["focus"], (model.initial_pick() + 1).to_string());
        if let Some(chosen) = p["chosen"].as_u64() {
            let mode = match p["id"].as_str().unwrap() {
                "editor.action.indentUsingSpaces" => PickMode::Spaces,
                "editor.action.indentUsingTabs" => PickMode::Tabs,
                _ => PickMode::Display,
            };
            mode.apply(&mut model, chosen as usize);
        }
        assert_eq!(options(model), p["after"]);
    }
}
#[test]
fn original_indentation_consumers() {
    let f = data();
    for (i, ext) in ["rs", "json"].into_iter().enumerate() {
        assert_eq!(
            Settings::for_language(Some(ext)).language_rules,
            f["languages"][i]
        );
    }
    for c in f["processed"].as_array().unwrap() {
        let b = PieceTree::new(c["text"].as_str().unwrap());
        let rules: Vec<(String, String)> = serde_json::from_value(c["brackets"].clone()).unwrap();
        let t = Tokens {
            ignored: c["ignored"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| number(&v[0])..number(&v[1]))
                .collect(),
            strings: vec![],
        };
        assert_eq!(
            indentation::processed_text(&b, 1, 0..b.len(), t, &rules),
            c["result"],
            "{c}"
        );
    }
    for c in f["backspace"].as_array().unwrap() {
        let b = PieceTree::new(c["line"].as_str().unwrap());
        let o = ModelOptions {
            tab_size: number(&c["tab"]),
            indent_size: Some(number(&c["indent"])),
            insert_spaces: true,
        };
        assert_eq!(
            indentation::backspace_indent(&b, number(&c["at"]), o),
            Some(number(&c["to"])),
            "{c}"
        );
    }
    for c in f["folds"].as_array().unwrap() {
        let b = PieceTree::new(c["text"].as_str().unwrap());
        let regions = rscode::editor::folding::Provider::Indent
            .compute_with_tab(&b, 5000, number(&c["tab"]), || true)
            .unwrap();
        assert_eq!(
            json!(regions
                .ranges()
                .map(|r| [r.start, r.end])
                .collect::<Vec<_>>()),
            c["regions"]
        );
    }
    for c in f["format"].as_array().unwrap() {
        let edits = rscode::editor::format::json_edits_with_options(
            c["text"].as_str().unwrap(),
            "\r\n",
            number(&c["tab"]),
            c["spaces"] == true,
        )
        .unwrap();
        assert_eq!(json!(edits.iter().map(|e|json!({"offset":e.range.start,"length":e.range.len(),"content":String::from_utf16_lossy(&e.text)})).collect::<Vec<_>>()),c["edits"]);
    }
}
#[test]
fn paste_contribution_and_keyboard_undo_boundaries() {
    use rscode::editor::{
        clipboard::{self, Metadata, PasteOptions},
        core::Range,
    };
    let f = data();
    for (i, c) in f["paste"].as_array().unwrap().iter().enumerate() {
        let opts = Settings {
            tab_size: number(&c["tab"]),
            indent_size: number(&c["indent"]),
            spaces: c["spaces"] == true,
            language_rules: c["rules"].clone(),
            full_indent: true,
        };
        if let Err(e) = check(
            c,
            Operation::AdjustPaste,
            &opts,
            true,
            number(&c["auto"]) as u8,
        ) {
            panic!("paste {i} {e}");
        }
    }
    for (i, c) in f["pasteFlows"].as_array().unwrap().iter().enumerate() {
        let opts = Settings {
            tab_size: number(&c["tab"]),
            indent_size: number(&c["indent"]),
            spaces: c["spaces"] == true,
            ..Settings::for_language(Some(if c["k"] == "rust" { "rs" } else { "json" }))
        };
        let mut m = model(c, &opts);
        let before = m.buffer.position_at(m.cursors[0].range().start);
        let meta = Metadata {
            is_from_empty_selection: c["linewise"] == true,
            ..Default::default()
        };
        clipboard::paste(
            &mut m,
            c["clip"].as_str().unwrap(),
            Some(&meta),
            &PasteOptions {
                tab: opts.tab_size,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            c["trigger"].is_number(),
            c["enabled"] == true && c["auto"] == "full"
        );
        let mut events = changes(&m);
        let pasted = m.version;
        if let Some(idx) = c["trigger"].as_u64() {
            let record = &f["paste"][idx as usize];
            let end = m.buffer.position_at(m.cursors[0].range().start);
            assert_eq!(snapshot(&m), record["before"], "paste input {i}");
            indentation::paste::adjust(
                &mut m,
                Range::new(before, end),
                &opts,
                4,
                record["within"] == true,
                record["cheap"] == true,
                |_, n| tokens_on(record, n),
            )
            .unwrap();
        }
        if m.version != pasted {
            events.extend(changes(&m));
        }
        assert_eq!(json!(events), c["changes"], "paste events {i}");
        assert_eq!(snapshot(&m), c["after"], "paste result {i}");
        for step in c["undos"].as_array().unwrap() {
            m.undo();
            assert_eq!(snapshot(&m), *step, "paste undo {i}");
        }
        for step in c["redos"].as_array().unwrap() {
            m.redo();
            assert_eq!(snapshot(&m), *step, "paste redo {i}");
        }
    }
}
#[test]
fn actual_commands_text_selections_and_change_ranges() {
    let mut failures = vec![];
    for (i, c) in data()["actions"].as_array().unwrap().iter().enumerate() {
        let ext = match c["k"].as_str().unwrap() {
            "rust" => Some("rs"),
            "json" => Some("json"),
            _ => None,
        };
        let s = Settings {
            tab_size: number(&c["tab"]),
            indent_size: number(&c["indent"]),
            spaces: c["spaces"] == true,
            ..Settings::for_language(ext)
        };
        let id = c["id"].as_str().unwrap();
        let a = if let Some(ch) = id.strip_prefix("type:") {
            Operation::Type(ch)
        } else {
            Operation::Command(match id {
                "tab" => Action::Tab,
                "outdent" => Action::Outdent,
                "editor.action.indentationToSpaces" => Action::Convert(true),
                "editor.action.indentationToTabs" => Action::Convert(false),
                "editor.action.reindentlines" => Action::Reindent(false),
                "editor.action.reindentselectedlines" => Action::Reindent(true),
                "enter" => Action::Enter(false),
                "editor.action.insertLineBefore" => Action::LineBefore,
                "editor.action.insertLineAfter" => Action::LineAfter,
                "lineBreakInsert" => Action::Enter(true),
                _ => unreachable!(),
            })
        };
        if let Err(e) = check(c, a, &s, c["stops"] == true, number(&c["auto"]) as u8) {
            failures.push(format!("{i} {e}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences\n{}",
        failures.len(),
        failures.join("\n")
    );
}
