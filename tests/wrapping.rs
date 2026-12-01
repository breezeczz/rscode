use rscode::editor::wrapping::{project, Affinity, Classifier, Injection, Options};
use serde::Deserialize;
#[derive(Deserialize)]
struct Expected {
    breaks: Vec<usize>,
    columns: Vec<f64>,
    indent: usize,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    name: String,
    before: String,
    after: String,
    tab_size: usize,
    wrap_column: isize,
    full_width: f64,
    indent: usize,
    keep_all: bool,
    escaped: bool,
    text: String,
    injections: Vec<Injection>,
    two_cell: bool,
    previous: Option<Expected>,
    result: Option<Expected>,
    #[serde(default)]
    positions: Vec<[usize; 4]>,
}
#[test]
fn upstream_monospace_breaks_and_coordinates() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("fixtures/wrapping.json")).unwrap();
    assert!(!cases.is_empty());
    for c in cases {
        let options = Options {
            columns: usize::try_from(c.wrap_column).ok(),
            tab_size: c.tab_size,
            indent: c.indent,
            keep_all: c.keep_all,
            escaped: c.escaped,
            two_cell: c.two_cell,
            half_width: 7.,
            full_width: 7. * c.full_width,
            font_size: 14.,
        };
        let actual = project(
            &c.text.encode_utf16().collect::<Vec<_>>(),
            &c.injections,
            options,
            &Classifier::new(&c.before, &c.after),
        );
        let actual = if let Some(p) = c.previous {
            let previous =
                rscode::editor::wrapping::LineProjection::plain(p.breaks, p.columns, p.indent);
            let incremental = rscode::editor::wrapping::reflow(
                &c.text.encode_utf16().collect::<Vec<_>>(),
                &previous,
                options,
                &Classifier::new(&c.before, &c.after),
            );
            assert_eq!(
                incremental.as_ref().map(|p| (&p.breaks, p.indent)),
                actual.as_ref().map(|p| (&p.breaks, p.indent)),
                "{} incremental/full offsets",
                c.name
            );
            incremental
        } else {
            actual
        };
        assert_eq!(actual.is_some(), c.result.is_some(), "{}", c.name);
        if let (Some(a), Some(e)) = (actual, c.result) {
            assert_eq!(
                (a.breaks.as_slice(), a.indent),
                (e.breaks.as_slice(), e.indent),
                "{}",
                c.name
            );
            assert_eq!(a.columns.len(), e.columns.len());
            for (x, y) in a.columns.iter().zip(e.columns) {
                assert!((x - y).abs() < 1e-8, "{} {x} {y}", c.name);
            }
            for [input, row, col, result] in c.positions {
                assert_eq!(a.output(input, Affinity::None), (row, col), "{}", c.name);
                assert_eq!(a.input(row, col), result, "{}", c.name);
            }
        }
    }
}
