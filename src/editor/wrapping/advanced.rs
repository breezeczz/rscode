// Copyright (c) Microsoft Corporation. MIT license.
// DOMLineBreaksComputerFactory, renderLine, discoverBreaks and readLineTop. The small DOM
// adapter only renders a batch and reads client rectangles. Projection and search run in Rust.
mod browser;
use super::{InjectedLine, Injection, LineProjection, Options};
use crate::editor::font::BaseFont;
use browser::Browser;
use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashMap},
    fmt::Write,
    path::Path,
};

pub struct Computer {
    fonts: std::cell::RefCell<HashMap<BaseFont, crate::editor::font::Metrics>>,
    browser: Browser,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub base: BaseFont,
    pub space: f64,
}
const ADAPTER: &str = r#"(() => {
 const box=document.getElementById('lines');
 const range=document.createRange();
 window.rsLayout={
  begin(style){box.style.cssText="";Object.assign(box.style,style);this.html=[];box.replaceChildren();return true},
  append(s){this.html.push(s);return true},
  render(){box.innerHTML=this.html.join('');this.html=[];return true},
  read(q){return q.map(([line,span,start,end])=>{
    const node=box.children[line]?.children[span]?.firstChild;
    if(!node || end>node.length)return false;
    range.setStart(node,start);range.setEnd(node,end);
    const rects=range.getClientRects();return rects.length?rects[0].top:null;
  })},
  font(style,requests){
    const container=document.createElement('div');Object.assign(container.style,{position:'absolute',top:'-50000px',width:'50000px'});
    const parents=[0,1,2].map(i=>{const p=document.createElement('div');Object.assign(p.style,style);if(i===1)p.style.fontStyle='italic';if(i===2)p.style.fontWeight='bold';container.append(p);return p;});
    const spans=requests.map(([chars,type])=>{const span=document.createElement('span');span.textContent=(chars===' '?'\u00a0':chars).repeat(256);
      parents[type].append(document.createElement('br'),span);return span;});
    document.body.append(container);try{return spans.map(el=>el.offsetWidth/256);}finally{container.remove();}
  },
  clear(){this.html=[];box.replaceChildren();return true}
 };return true;
})()"#;
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub font: Font,
    pub columns: usize,
    pub widths: [f64; 3],
    pub rules: super::LineBreakRules,
}
impl Eq for Font {} // metrics are finite validated font measurements
struct PendingLine<'a> {
    text: Vec<u16>,
    injections: &'a [Injection],
    repeat: usize,
}
type ProjectionList = Vec<Option<std::sync::Arc<LineProjection>>>;
pub(crate) fn measure_lines(
    b: &crate::editor::piece_tree::PieceTree,
    range: std::ops::RangeInclusive<usize>,
    injections: &HashMap<usize, Vec<Injection>>,
    config: &Config,
    computer: &Computer,
    keep: &impl Fn() -> bool,
) -> Result<ProjectionList, String> {
    let o = config.rules.options(config.columns, config.widths);
    let mut rows = Vec::new();
    let flush = |pending: &mut Vec<PendingLine>, rows: &mut ProjectionList| -> Result<(), String> {
        if pending.is_empty() {
            return Ok(());
        }
        let input: Vec<_> = pending
            .iter()
            .map(|p| Input {
                text: &p.text,
                injected: p.injections,
            })
            .collect();
        let results = computer.batch(&input, o, &config.font, keep)?;
        for (p, r) in pending.drain(..).zip(results) {
            rows.extend(std::iter::repeat_n(r.map(std::sync::Arc::new), p.repeat));
        }
        Ok(())
    };
    let (mut n, last) = range.into_inner();
    if n > last {
        return Ok(rows);
    }
    let mut pending: Vec<PendingLine> = vec![];
    let mut units = 0;
    let mut status = Ok(());
    b.visit_lines(b.line_start(n)..b.line_end(last), |_, line| {
        if !keep() {
            status = Err("Layout cancelled".into());
            return false;
        }
        let marks = injections.get(&n).map_or(&[][..], Vec::as_slice);
        n += 1;
        if let Some(prev) = pending
            .last_mut()
            .filter(|p| p.text == line && p.injections == marks)
        {
            prev.repeat += 1;
            return true;
        }
        if units >= 64 * 1024 || pending.len() >= 128 {
            status = flush(&mut pending, &mut rows);
            if status.is_err() {
                return false;
            }
            units = 0;
        }
        units += line.len();
        pending.push(PendingLine {
            text: line.to_vec(),
            injections: marks,
            repeat: 1,
        });
        true
    });
    status?;
    flush(&mut pending, &mut rows)?;
    Ok(rows)
}
pub struct Input<'a> {
    pub text: &'a [u16],
    pub injected: &'a [Injection],
}
struct Line {
    skip: usize,
    indent: usize,
    len: usize,
    char_offsets: Vec<usize>,
    spans: Vec<usize>,
    visible: Vec<usize>,
    samples: HashMap<usize, Option<f64>>,
    tops: HashMap<usize, f64>,
    breaks: Vec<usize>,
    invalid: bool,
}
fn text(html: &mut Vec<u16>, s: &str) {
    html.extend(s.encode_utf16());
}
fn full(c: u16) -> bool {
    matches!(c,0x2e80..=0xd7af|0xf900..=0xfaff|0xff01..=0xff5e|0xffe0..=0xffe6)
}
impl Line {
    fn render(html: &mut Vec<u16>, input: &Input, o: Options, space: f64) -> Self {
        let data = InjectedLine::new(input.text, input.injected);
        let units = &data.text;
        let len = units.len();
        let overall = (o.columns.unwrap_or(0) as f64 * o.half_width).round();
        let extra = o.indent.saturating_sub(1) * o.tab_size;
        let hanging = (extra as f64 * space).ceil();
        let mut width = overall;
        let mut skip = 0;
        let mut indent = 0;
        if o.indent != 0 {
            if let Some(first) = units.iter().position(|u| !matches!(u, 9 | 32)) {
                skip = first.min(data.fixed.first().map_or(first, |(r, _)| r.start));
                for &u in &units[..skip] {
                    indent += if u == 9 {
                        o.tab_size - indent % o.tab_size
                    } else {
                        1
                    };
                }
                let pixels = (indent as f64 * space).ceil();
                if pixels + if o.two_cell { 2. * space } else { o.full_width } > overall {
                    skip = 0;
                    indent = 0;
                } else {
                    width -= pixels;
                }
            }
        }
        if hanging != 0. {
            text(
                html,
                &format!(
                    r#"<div style="text-indent:-{hanging}px;padding-left:{hanging}px;box-sizing:border-box;width:{width}px"><span>"#
                ),
            );
        } else {
            text(html, &format!(r#"<div style="width:{width}px"><span>"#));
        }
        let mut line = Self {
            skip,
            indent: indent + extra,
            len,
            char_offsets: Vec::with_capacity(len - skip + 1),
            spans: vec![0],
            visible: Vec::with_capacity(len - skip + 1),
            samples: HashMap::new(),
            tops: HashMap::new(),
            breaks: vec![],
            invalid: false,
        };
        let mut col = indent;
        let mut produced = 0;
        let mut f = 0;
        let mut open = true;
        for i in skip..len {
            let c = units[i];
            let wide = o.two_cell && full(c);
            if data.fixed.get(f).is_some_and(|(r, _)| r.start == i) {
                if open {
                    text(html, "</span>");
                }
                while let Some((_, em)) = data
                    .fixed
                    .get(f)
                    .filter(|(r, _)| r.start == i && r.is_empty())
                {
                    text(
                        html,
                        &format!(
                            r#"<span style="display:inline-block;box-sizing:border-box;white-space:nowrap;width:{em}em"></span>"#
                        ),
                    );
                    line.spans.push(produced);
                    f += 1;
                }
                if let Some((_, em)) = data.fixed.get(f).filter(|(r, _)| r.start == i) {
                    text(
                        html,
                        &format!(
                            r#"<span style="display:inline-block;box-sizing:border-box;white-space:nowrap;width:{em}em">"#
                        ),
                    );
                } else {
                    text(html, "<span>");
                }
                line.spans.push(produced);
                open = true;
            } else if wide {
                if open {
                    text(html, "</span>");
                }
                text(
                    html,
                    &format!(
                        r#"<span class="mtkfullwidth" style="width:{}px">"#,
                        2. * space
                    ),
                );
                line.spans.push(produced);
                open = true;
            } else if !open {
                text(html, "<span>");
                line.spans.push(produced);
                open = true;
            } else if i != skip
                && (i - skip) % 16384 == 0
                && data.fixed.get(f).is_none_or(|(r, _)| i < r.start)
            {
                text(html, "</span><span>");
                line.spans.push(produced);
            }
            line.char_offsets.push(produced);
            line.visible.push(col);
            if wide {
                html.push(c);
                text(html, "</span>");
                open = false;
                produced += 1;
                col += 2;
            } else if c == 9 {
                let count = o.tab_size - col % o.tab_size;
                html.extend(std::iter::repeat_n(0xa0, count - 1));
                html.push(32);
                col += count;
                produced += count;
            } else {
                match c {
                    32 if units.get(i + 1) == Some(&32) => html.push(0xa0),
                    60 => text(html, "&lt;"),
                    62 => text(html, "&gt;"),
                    38 => text(html, "&amp;"),
                    0 => text(html, "&#00;"),
                    0xfeff | 0x2028 | 0x2029 | 0x85 => html.push(0xfffd),
                    1..=31 => html.push(9216 + c),
                    _ => html.push(c),
                }
                col += 1 + usize::from(full(c));
                produced += 1;
            }
            if data
                .fixed
                .get(f)
                .is_some_and(|(r, _)| !r.is_empty() && r.end == i + 1)
            {
                text(html, "</span>");
                open = false;
                f += 1;
            }
        }
        if open {
            text(html, "</span>");
        }
        text(html, "</div>");
        line.char_offsets.push(produced);
        line.visible.push(col);
        line
    }
    fn dom_range(&self, line: usize, index: usize) -> [usize; 4] {
        let a = self.char_offsets[index];
        let span = self.spans.partition_point(|&p| p <= a) - 1;
        [
            line,
            span,
            a - self.spans[span],
            self.char_offsets[index + 1] - self.spans[span],
        ]
    }
    // Like readLineTop, look behind a collapsed space first, then ahead of it.
    fn resolve_top(&mut self, index: usize) -> Option<usize> {
        if self.invalid || self.tops.contains_key(&index) {
            return None;
        }
        for i in (0..=index).rev().chain(index + 1..self.len - self.skip) {
            match self.samples.get(&i) {
                Some(Some(top)) => {
                    self.tops.insert(index, *top);
                    return None;
                }
                Some(None) => {}
                None => return Some(i),
            }
        }
        self.invalid = true;
        None
    }
    fn finish(mut self, injected: &[Injection]) -> Option<LineProjection> {
        if self.invalid || self.breaks.is_empty() {
            return unwrapped(self.len, injected);
        }
        self.breaks.sort_unstable();
        self.breaks.push(self.len - self.skip);
        let columns = self
            .breaks
            .iter()
            .map(|&end| self.visible[end] as f64)
            .collect();
        for end in &mut self.breaks {
            *end += self.skip;
        }
        Some(LineProjection::from_parts(
            self.breaks,
            columns,
            self.indent,
            injected.to_vec(),
        ))
    }
}
fn unwrapped(len: usize, injected: &[Injection]) -> Option<LineProjection> {
    (!injected.is_empty())
        .then(|| LineProjection::from_parts(vec![len], vec![], 0, injected.to_vec()))
}
fn quoted(units: &[u16]) -> String {
    if let Ok(s) = String::from_utf16(units) {
        return serde_json::to_string(&s).unwrap();
    }
    // A span or transport chunk boundary can fall between a UTF-16 surrogate pair.
    let mut result = String::from("\"");
    for u in units {
        write!(result, "\\u{u:04x}").unwrap();
    }
    result.push('"');
    result
}
fn css_family(font: &BaseFont) -> String {
    let fallback = BaseFont::default().family;
    if font.family == fallback {
        return fallback.to_string();
    }
    let f = &font.family;
    if !f.contains([',', '\'', '"']) && f.contains([' ', '+']) {
        format!(r#""{f}", {fallback}"#)
    } else {
        format!("{f}, {fallback}")
    }
}
fn font_style(base: &BaseFont) -> Value {
    json!({"fontFamily":css_family(base),"fontWeight":base.weight.to_string(),"fontSize":format!("{}px",base.size),
    "fontFeatureSettings":&*base.features,"fontVariationSettings":&*base.variations,"lineHeight":format!("{}px",(base.size*1.5).ceil()),"letterSpacing":format!("{}px",base.spacing)})
}
impl Computer {
    pub fn new(profile: &Path) -> Result<Self, String> {
        Self::with_shutdown(profile, Default::default())
    }
    pub fn with_shutdown(
        profile: &Path,
        shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<Self, String> {
        let browser = Browser::new(profile, shutdown)?;
        if browser.eval(ADAPTER)? != "true" {
            return Err("WebView2 could not initialize the layout adapter".into());
        }
        Ok(Self {
            browser,
            fonts: Default::default(),
        })
    }
    /// fontMeasurements.ts / DomCharWidthReader: the 256-glyph DOM probes also control viewport wrapping.
    pub fn font_metrics(&self, base: &BaseFont) -> Result<crate::editor::font::Metrics, String> {
        if let Some(metrics) = self.fonts.borrow().get(base) {
            return Ok(*metrics);
        }
        let mut requests = vec![
            ("n".to_string(), 0),
            ("ｍ".to_string(), 0),
            (" ".to_string(), 0),
        ];
        for c in "0123456789→·".chars() {
            requests.push((c.to_string(), 0));
        }
        for c in "|/-_ilm%".chars() {
            for style in [0, 1, 2] {
                requests.push((c.to_string(), style));
            }
        }
        if &*base.features != crate::editor::font::FEATURES_OFF {
            for s in ["fi", "<=", "=>", "==="] {
                requests.push((s.into(), 0));
            }
        }
        let args = serde_json::to_string(&requests).unwrap();
        let values: Vec<f32> = serde_json::from_str(
            &self
                .browser
                .eval(&format!("rsLayout.font({},{args})", font_style(base)))?,
        )
        .map_err(|e| e.to_string())?;
        if values.len() != requests.len() {
            return Err("Incomplete browser font measurement".into());
        }
        let mono = requests
            .iter()
            .zip(&values)
            .enumerate()
            .all(|(i, ((s, _), w))| {
                i == 1 || (values[0] * s.encode_utf16().count() as f32 - w).abs() <= 0.005
            });
        let mut m = crate::editor::font::Metrics {
            half: values[0],
            full: values[1],
            space: values[2],
            digit: values[3..13].iter().copied().fold(0., f32::max),
            monospace: mono,
        };
        let good = [m.half, m.full, m.space, m.digit].iter().all(|v| *v > 2.);
        if !good {
            m.half = m.half.max(5.);
            m.full = m.full.max(5.);
            m.space = m.space.max(5.);
            m.digit = m.digit.max(5.);
        }
        if good {
            let mut cache = self.fonts.borrow_mut();
            if cache.len() >= 64 {
                cache.clear();
            }
            cache.insert(base.clone(), m);
        }
        Ok(m)
    }
    fn call(&self, operation: &str) -> Result<(), String> {
        if self.browser.eval(operation)? == "true" {
            Ok(())
        } else {
            Err("WebView2 could not prepare the text measurement".into())
        }
    }
    pub fn batch(
        &self,
        inputs: &[Input<'_>],
        o: Options,
        font: &Font,
        keep: impl Fn() -> bool,
    ) -> Result<Vec<Option<LineProjection>>, String> {
        if o.columns.is_none() {
            return Ok(inputs
                .iter()
                .map(|i| {
                    unwrapped(
                        i.text.len()
                            + i.injected
                                .iter()
                                .map(|x| x.text.encode_utf16().count())
                                .sum::<usize>(),
                        i.injected,
                    )
                })
                .collect());
        }
        let mut html = Vec::new();
        let mut lines = Vec::with_capacity(inputs.len());
        for i in inputs {
            if !keep() {
                return Err("Layout cancelled".into());
            }
            lines.push(Line::render(&mut html, i, o, font.space));
        }
        let mut style = font_style(&font.base);
        style["position"] = "absolute".into();
        style["top"] = "10000px".into();
        style["wordBreak"] = if o.keep_all { "keep-all" } else { "inherit" }.into();
        style["overflowWrap"] = if o.keep_all { "anywhere" } else { "break-word" }.into();
        self.call(&format!("rsLayout.begin({style})"))?;
        let measured = (|| {
            for chunk in html.chunks(64 * 1024) {
                if !keep() {
                    return Err("Layout cancelled".into());
                }
                self.call(&format!("rsLayout.append({})", quoted(chunk)))?;
            }
            self.call("rsLayout.render()")?;
            self.discover(&mut lines, &keep)
        })();
        let cleanup = self.call("rsLayout.clear()");
        measured?;
        cleanup?;
        Ok(lines
            .into_iter()
            .zip(inputs)
            .map(|(l, i)| l.finish(i.injected))
            .collect())
    }
    fn discover(&self, lines: &mut [Line], keep: &impl Fn() -> bool) -> Result<(), String> {
        let mut segments: Vec<_> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.len - l.skip > 1)
            .map(|(i, l)| (i, 0, l.len - l.skip - 1))
            .collect();
        while !segments.is_empty() {
            let wanted: BTreeSet<_> = segments
                .iter()
                .flat_map(|&(l, a, b)| [(l, a), (l, b)])
                .collect();
            loop {
                if !keep() {
                    return Err("Layout cancelled".into());
                }
                let pending: BTreeSet<_> = wanted
                    .iter()
                    .filter_map(|&(l, i)| lines[l].resolve_top(i).map(|j| (l, j)))
                    .collect();
                if pending.is_empty() {
                    break;
                }
                let pending: Vec<_> = pending.into_iter().collect();
                for batch in pending.chunks(2048) {
                    let q: Vec<_> = batch
                        .iter()
                        .map(|&(l, i)| lines[l].dom_range(l, i))
                        .collect();
                    let result = self.browser.eval(&format!(
                        "rsLayout.read({})",
                        serde_json::to_string(&q).unwrap()
                    ))?;
                    let tops: Vec<Value> = serde_json::from_str(&result)
                        .map_err(|e| format!("Reading glyph rectangles: {e}"))?;
                    if tops.len() != batch.len() {
                        return Err("Incomplete WebView2 glyph measurement".into());
                    }
                    for (&(l, i), top) in batch.iter().zip(tops) {
                        if top == false {
                            lines[l].invalid = true;
                        } else {
                            lines[l].samples.insert(i, top.as_f64());
                        }
                    }
                }
            }
            let mut next = vec![];
            for (l, low, high) in segments {
                let line = &mut lines[l];
                if line.invalid || (line.tops[&high] - line.tops[&low]).abs() <= 0.1 {
                    continue;
                }
                if low + 1 == high {
                    line.breaks.push(high);
                } else {
                    let mid = low + (high - low) / 2;
                    next.push((l, low, mid));
                    next.push((l, mid, high));
                }
            }
            segments = next;
        }
        Ok(())
    }
}
