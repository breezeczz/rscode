#![cfg(windows)]
use rscode::editor::{
    font::BaseFont,
    model::{Edit, TextModel},
    view_lines::WrapIndex,
    view_settings::ViewSettings,
    wrapping::{
        advanced::{Computer, Config, Font, Input},
        Affinity, Injection, LineBreakRules, LineProjection, Options,
    },
};
use serde::Deserialize;
use serde_json::{json, Value};
#[derive(Debug, Deserialize)]
struct Projection {
    breaks: Vec<usize>,
    visible: Vec<f64>,
    indent: usize,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    text: String,
    font: String,
    weight: String,
    size: f32,
    features: String,
    variations: String,
    spacing: f32,
    half: f64,
    full: f64,
    space: f64,
    columns: i32,
    indent: usize,
    tab: usize,
    keep_all: bool,
    two: bool,
    escaped: bool,
    injections: Vec<Injection>,
    points: Vec<[usize; 4]>,
    out: Option<Projection>,
}
#[derive(Deserialize)]
struct Step {
    edits: Vec<(usize, usize, String)>,
    first: usize,
    count: usize,
}
#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
    edits: Vec<Step>,
    restore: Vec<Value>,
    options: Vec<Value>,
    fonts: Vec<Value>,
    cells: Vec<Value>,
    controls: Vec<Value>,
}
fn fixture() -> Fixture {
    if let Some(path) = std::env::var_os("RSCODE_ADVANCED_WRAP_FIXTURE") {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    } else {
        serde_json::from_slice(include_bytes!("fixtures/advanced-wrap.json")).unwrap()
    }
}
impl Case {
    fn font(&self) -> Font {
        Font {
            base: BaseFont {
                family: self.font.clone().into(),
                size: self.size,
                weight: match self.weight.as_str() {
                    "bold" => 700,
                    "normal" => 400,
                    n => n.parse().unwrap(),
                },
                features: self.features.clone().into(),
                variations: self.variations.clone().into(),
                spacing: self.spacing,
            },
            space: self.space,
        }
    }
    fn options(&self) -> Options {
        Options {
            columns: usize::try_from(self.columns).ok(),
            tab_size: self.tab,
            indent: self.indent,
            keep_all: self.keep_all,
            two_cell: self.two,
            escaped: self.escaped,
            half_width: self.half,
            full_width: self.full,
            font_size: self.size.into(),
        }
    }
    fn check(&self, p: Option<&LineProjection>) {
        let actual = p.map(|p| (&p.breaks, &p.columns, p.indent));
        let expected = self.out.as_ref().map(|p| (&p.breaks, &p.visible, p.indent));
        assert_eq!(
            actual,
            expected,
            "{} columns={} font={}",
            self.text.chars().take(100).collect::<String>(),
            self.columns,
            self.font
        );
        if let Some(p) = p {
            for &[at, line, column, back] in &self.points {
                assert_eq!(p.output(at, Affinity::None), (line, column));
                assert_eq!(p.input(line, column), back);
            }
        }
    }
}
fn computer(test: &str) -> Computer {
    Computer::new(
        &std::env::current_dir()
            .unwrap()
            .join("target/advanced-wrap-test-profile")
            .join(test),
    )
    .unwrap()
}
#[test]
fn original_browser_breaks_and_columns() {
    let layout = computer("browser");
    let f = fixture();
    for expected in f.fonts {
        let font = BaseFont {
            family: expected["family"].as_str().unwrap().into(),
            size: expected["size"].as_f64().unwrap() as f32,
            weight: if expected["weight"] == "bold" {
                700
            } else {
                400
            },
            features: expected["features"].as_str().unwrap().into(),
            variations: expected["variations"].as_str().unwrap().into(),
            spacing: expected["spacing"].as_f64().unwrap() as f32,
        };
        let m = layout.font_metrics(&font).unwrap();
        for (actual, key) in [
            (m.half, "half"),
            (m.full, "full"),
            (m.space, "space"),
            (m.digit, "digit"),
        ] {
            assert_eq!(
                f64::from(actual),
                expected[key].as_f64().unwrap(),
                "{expected}"
            );
        }
        assert_eq!(m.monospace, expected["mono"] == true, "{expected}");
    }
    for c in f.cases {
        let units = c.text.encode_utf16().collect::<Vec<_>>();
        let mut result = layout
            .batch(
                &[Input {
                    text: &units,
                    injected: &c.injections,
                }],
                c.options(),
                &c.font(),
                || true,
            )
            .unwrap();
        c.check(result.pop().unwrap().as_ref());
    }
}
#[test]
fn original_model_position_and_pixel_scroll_restore() {
    use rscode::{
        editor::{
            folding::model::HiddenLines, lines_layout::LinesLayout, piece_tree::PieceTree,
            view_lines::ViewLines,
        },
        session::FirstPosition,
    };
    for c in fixture().restore {
        let lines: Vec<String> = serde_json::from_value(c["lines"].clone()).unwrap();
        let b = PieceTree::new(&lines.join("\n"));
        let view = |n| {
            ViewLines::new(
                std::sync::Arc::new(
                    WrapIndex::with_font(
                        &b,
                        n,
                        None,
                        &Default::default(),
                        serde_json::from_value(c["widths"].clone()).unwrap(),
                        || true,
                    )
                    .unwrap(),
                ),
                &HiddenLines::default(),
            )
        };
        let layout = |v: &ViewLines| {
            LinesLayout::new(
                v.total(b.line_count()) as i64,
                c["height"].as_i64().unwrap(),
                c["padding"].as_i64().unwrap(),
                3,
                [],
            )
        };
        let before = view(9);
        let (p, delta) =
            FirstPosition::capture(&b, &before, &layout(&before), c["top"].as_i64().unwrap());
        assert_eq!(json!(p), c["state"]["firstPosition"]);
        assert_eq!(json!(delta), c["state"]["firstPositionDeltaTop"]);
        let after = view(14);
        assert_eq!(
            json!(p.restore(delta, &b, &after, &layout(&after))),
            c["reduced"]["scrollTop"]
        );
    }
}
#[test]
fn original_batched_rows_after_edits() {
    let f = fixture();
    let layout = computer("edits");
    let mut index = None;
    let mut model = None;
    for step in f.edits {
        let cases = &f.cases[step.first..step.first + step.count];
        let c = &cases[0];
        let m = model.get_or_insert_with(|| {
            TextModel::new(
                &cases
                    .iter()
                    .map(|c| c.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\r\n"),
            )
        });
        if !step.edits.is_empty() {
            m.apply(
                step.edits
                    .into_iter()
                    .map(|(start, end, text)| Edit {
                        range: start..end,
                        text: text.encode_utf16().collect(),
                    })
                    .collect(),
                false,
            )
            .unwrap();
        }
        let config = Config {
            columns: c.columns as usize,
            widths: [c.half, c.full, c.size.into()],
            font: c.font(),
            rules: LineBreakRules {
                indent: c.indent,
                keep_all: c.keep_all,
                ..Default::default()
            },
        };
        let previous = index.as_ref().zip(m.last_event.as_deref());
        if let Some((p, e)) = previous {
            let intermediate: WrapIndex = WrapIndex::provisional(p, &m.buffer, e).unwrap();
            assert!(intermediate.total(m.buffer.line_count()) >= m.buffer.line_count());
        }
        let result = WrapIndex::measured(
            &m.buffer,
            &config,
            &Default::default(),
            previous,
            &layout,
            || true,
        )
        .unwrap();
        for (i, c) in cases.iter().enumerate() {
            c.check(result.data(i + 1).map(|p| p.as_ref()));
        }
        index = Some(result);
    }
    let case = &f.cases[0];
    assert!(layout
        .batch(
            &[Input {
                text: &[65, 66, 67],
                injected: &[]
            }],
            case.options(),
            &case.font(),
            || false
        )
        .is_err());
}
#[test]
fn original_fullwidth_token_spans_and_control_character_mappings() {
    use rscode::editor::row_text::{centered_cells, display_unit};
    let f = fixture();
    for c in f.cells {
        let mut text: Vec<_> = c["text"].as_str().unwrap().encode_utf16().collect();
        if let Some(n) = c["limit"].as_u64() {
            text.truncate(n as usize);
        }
        let mut start = 0;
        let tokens = c["tokens"].as_array().unwrap().iter().map(|n| {
            let end = n.as_u64().unwrap() as usize;
            let r = start..end;
            start = end;
            r
        });
        let cells = centered_cells(&text, tokens, c["enabled"] == true);
        let got: Vec<String> = cells
            .iter()
            .enumerate()
            .filter(|(_, v)| **v)
            .map(|(i, _)| String::from_utf16_lossy(&text[i..i + 1]))
            .collect();
        assert_eq!(json!(got), c["centered"], "{c}");
    }
    for c in f.controls {
        let start = c["start"].as_u64().unwrap() as usize;
        let mut display = vec![];
        let mut col = start;
        let mut columns = vec![0];
        for u in c["text"].as_str().unwrap().encode_utf16() {
            col += display_unit(&mut display, u, col, 4, c["controls"] == true);
            columns.push(col - start);
        }
        assert_eq!(
            String::from_utf16_lossy(&display),
            c["rendered"].as_str().unwrap(),
            "{c}"
        );
        assert_eq!(json!(columns), c["columns"], "{c}");
    }
}
#[test]
fn upstream_settings_and_effective_typography() {
    for c in fixture().options {
        let mut cfg = json!({});
        for (k, v) in c["raw"].as_object().unwrap() {
            cfg[format!("editor.{k}")] = v.clone();
        }
        let s = ViewSettings::read(&Value::Null, &cfg, "plaintext")
            .with_screen_reader(c["screen"] == true);
        assert_eq!(s.advanced_wrap, c["strategy"] == "advanced", "{c}");
        assert_eq!(s.wrap_rules.indent, c["indent"].as_u64().unwrap() as usize);
        assert_eq!(s.two_cell && (c["mono"] == true), c["two"] == true);
        assert_eq!(&*s.font.features, c["features"].as_str().unwrap());
        assert_eq!(
            &*s.font.variations,
            c["variations"].as_str().unwrap(),
            "{c}"
        );
        let weight = match c["weight"].as_str().unwrap() {
            "normal" => 400,
            "bold" => 700,
            s => s.parse().unwrap(),
        };
        assert_eq!(s.font.weight, weight);
        assert_eq!(f64::from(s.font.spacing), c["spacing"].as_f64().unwrap());
    }
}
