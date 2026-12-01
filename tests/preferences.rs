use rscode::editor::{
    folding::{
        decoration::Controls,
        model::FoldingModel,
        regions::{FoldRange, FoldingRegions},
    },
    piece_tree::PieceTree,
    preferences::preferences,
    view_settings::{parse_jsonc, ViewSettings, Wrap},
};
use serde_json::{json, Value};
fn data() -> Value {
    serde_json::from_str(include_str!("fixtures/preferences.json")).unwrap()
}
#[test]
fn upstream_editor_settings() {
    for c in data()["settings"].as_array().unwrap() {
        let read = |key: &str| parse_jsonc(c[key].as_str().unwrap()).unwrap();
        let s = ViewSettings::read(&read("u"), &read("w"), c["lang"].as_str().unwrap());
        let controls = match s.controls {
            Controls::Always => "always",
            Controls::Never => "never",
            _ => "mouseover",
        };
        let wrap = match s.wrap {
            Wrap::Off => "off",
            Wrap::On => "on",
            Wrap::Bounded => "bounded",
            Wrap::Column => "wordWrapColumn",
        };
        let width = s.layout(8.25, 8.25, 19.).base_decoration_width as usize;
        assert_eq!(
            json!([
                s.glyph,
                s.fold_highlight,
                s.wrap_indicator,
                s.min_digits,
                width,
                controls,
                wrap,
                s.wrap_column,
                s.numbers as usize
            ]),
            c["out"]
        );
    }
}
#[test]
fn upstream_configured_wrap_on_edit_and_resize() {
    use rscode::editor::{model::TextModel, view_lines::WrapIndex};
    for c in data()["wrapSettings"].as_array().unwrap() {
        let rules = ViewSettings::read(&Value::Null, &c["cfg"], "rust").wrap_rules;
        let text: Vec<String> = serde_json::from_value(c["text"].clone()).unwrap();
        let mut model = TextModel::new(&text.join("\n"));
        let mut index = WrapIndex::default();
        for (step, columns) in [15, 15, 12].into_iter().enumerate() {
            if step == 1 {
                model.insert(c["edit"].as_str().unwrap(), false).unwrap();
                assert!(index.update(&model.buffer, model.last_event.as_ref().unwrap()));
            } else {
                index = WrapIndex::with_rules(
                    &model.buffer,
                    columns,
                    Some(&index),
                    &Default::default(),
                    [7., 14., 14.],
                    &rules,
                    || true,
                )
                .unwrap();
            }
            let actual: Vec<_> = (1..=model.buffer.line_count()).map(|n| index.data(n).map(|p|
                json!({"breaks":p.breaks, "columns":p.columns.iter().map(|x| *x as i64).collect::<Vec<_>>(),"indent":p.indent}))).collect();
            assert_eq!(
                json!(actual),
                c["snapshots"][step],
                "step {step}, {}",
                c["cfg"]
            );
        }
    }
}

#[test]
fn upstream_editable_settings() {
    for c in data()["entries"].as_array().unwrap() {
        let b = PieceTree::new(c["text"].as_str().unwrap());
        let found = preferences(&b);
        let actual:Vec<_>=found.iter().map(|p|json!({"key":p.key,"keyLine":p.key_line,"line":p.value_line,"endLine":p.last_line,"range":[p.value.start,p.value.end],"labels":(0..p.choices().len()).map(|i|p.replacement(i).unwrap()).collect::<Vec<_>>()})).collect();
        assert_eq!(json!(actual), c["entries"]);
        let marks: Vec<_> = found
            .iter()
            .map(|p| {
                let icon = rscode::editor::preferences::edit_icon(p.value_line);
                let o = icon.options.attributes();
                json!([
                    icon.range.start.line,
                    o["glyphMarginClassName"],
                    o["stickiness"]
                ])
            })
            .collect();
        assert_eq!(json!(marks), c["marks"]);
    }
}
#[test]
fn upstream_folding_mouse_controls() {
    for c in data()["foldMouse"].as_array().unwrap() {
        let ranges: Vec<_> = c["regions"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, r)| FoldRange {
                start: r[0].as_u64().unwrap() as usize,
                end: r[1].as_u64().unwrap() as usize,
                collapsed: c["before"][i] == true,
                source: Default::default(),
                kind: None,
            })
            .collect();
        let mut f = FoldingModel::new(FoldingRegions::from_ranges(&ranges).unwrap());
        f.click(
            c["line"].as_u64().unwrap() as usize,
            c["recursive"] == true,
            c["surrounding"] == true,
        );
        assert_eq!(
            json!((0..ranges.len())
                .map(|i| f.regions.collapsed(i))
                .collect::<Vec<_>>()),
            c["after"]
        );
    }
}
