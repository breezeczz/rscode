use super::*;
mod boxes;
use crate::editor::{
    decoration_store::Options,
    font::{css_size, font_weight, BaseFont, Metrics},
    token_theme::Style,
};
pub(in crate::workbench) use boxes::RowLayout;
use std::{cell::RefCell, collections::HashMap, sync::Arc};

#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub(in crate::workbench) struct TextRun {
    start: u32,
    end: u32,
    color: Option<u32>,
    family: Option<Arc<str>>,
    pixels: Option<u32>,
    weight: Option<u16>,
    style: Option<i32>,
    underline: Option<bool>,
    strike: Option<bool>,
}
pub(in crate::workbench) fn font_runs(
    fragment: &crate::editor::row_text::RowText,
    spans: &[crate::workbench::syntax::Span],
    marks: &[crate::editor::decoration_store::Decoration<'_>],
    settings: &crate::editor::view_settings::ViewSettings,
) -> Vec<TextRun> {
    let mut runs = vec![];
    for s in spans {
        let (a, z) = if let Some(p) = &fragment.projection {
            (
                p.projected_offset(s.start, crate::editor::wrapping::Affinity::Right),
                p.projected_offset(s.end, crate::editor::wrapping::Affinity::None),
            )
        } else {
            (s.start, s.end)
        };
        let a = a.max(fragment.from);
        let z = z.min(fragment.to);
        if a < z {
            runs.push(TextRun::token(
                a - fragment.from,
                z - fragment.from,
                &s.font,
                s.color,
                &settings.font,
                settings.allow_variable_fonts,
            ));
        }
    }
    for d in marks.iter().filter(|d| {
        d.options.affects_font && d.options.attributes()["description"] != "FontOptionDecoration"
    }) {
        let a = fragment.local_offset(d.range.start);
        let z = fragment.local_offset(d.range.end);
        if a < z {
            runs.push(TextRun::decoration(a, z, d.options, &settings.font));
        }
    }

    runs
}
impl TextRun {
    pub(in crate::workbench) fn color_only(start: usize, end: usize, rgb: u32) -> Self {
        Self {
            start: start as u32,
            end: end as u32,
            color: Some(rgb << 8 | 255),
            ..Default::default()
        }
    }
    pub(in crate::workbench) fn token(
        start: usize,
        end: usize,
        style: &Style,
        rgb: u32,
        font: &BaseFont,
        allow: bool,
    ) -> Self {
        let flags = style.flags.unwrap_or(0);
        Self {
            start: start as u32,
            end: end as u32,
            color: Some(style.foreground.unwrap_or(rgb << 8 | 255)),
            family: if allow { style.family.clone() } else { None },
            pixels: style
                .size
                .filter(|&v| allow && v > 0.)
                .map(|v| (v as f32 * font.size).to_bits()),
            weight: (flags & 2 != 0).then_some(700),
            style: (flags & 1 != 0).then_some(DWRITE_FONT_STYLE_ITALIC.0),
            underline: (flags & 4 != 0).then_some(true),
            strike: (flags & 8 != 0).then_some(true),
        }
    }
    pub(in crate::workbench) fn decoration(
        start: usize,
        end: usize,
        options: &Options,
        font: &BaseFont,
    ) -> Self {
        let v = options.attributes();
        Self {
            start: start as u32,
            end: end as u32,
            family: v["fontFamily"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(Arc::from),
            pixels: css_size(&v["fontSize"], font.size).map(f32::to_bits),
            weight: font_weight(&v["fontWeight"], font.weight),
            style: match v["fontStyle"].as_str() {
                Some("italic") => Some(DWRITE_FONT_STYLE_ITALIC.0),
                Some("oblique") => Some(DWRITE_FONT_STYLE_OBLIQUE.0),
                Some("normal") => Some(DWRITE_FONT_STYLE_NORMAL.0),
                _ => None,
            },
            ..Default::default()
        }
    }
}
#[derive(Hash, PartialEq, Eq)]
struct ShapeKey {
    text: Vec<u16>,
    font: BaseFont,
    runs: Vec<TextRun>,
    boxes: Vec<boxes::BoxRun>,
}
#[derive(Default)]
pub(super) struct TextCache {
    faces: RefCell<HashMap<Arc<str>, Arc<[u16]>>>,
    formats: RefCell<HashMap<BaseFont, IDWriteTextFormat>>,
    metrics: RefCell<HashMap<BaseFont, Metrics>>,
    shapes: RefCell<HashMap<ShapeKey, IDWriteTextLayout>>,
}
impl Renderer {
    fn face_name(&self, list: &Arc<str>) -> Arc<[u16]> {
        if let Some(v) = self.text_cache.faces.borrow().get(list) {
            return v.clone();
        }
        let mut collection = None;
        unsafe {
            let _ = self.write.GetSystemFontCollection(&mut collection, false);
        }
        let mut result: Vec<u16> = "Consolas\0".encode_utf16().collect();
        for family in list
            .split(',')
            .map(|s| s.trim().trim_matches(['\'', '"']))
            .filter(|s| !s.is_empty())
        {
            let family = match family {
                "monospace" => "Consolas",
                "sans-serif" => "Segoe UI",
                "serif" => "Times New Roman",
                s => s,
            };
            let name: Vec<_> = family.encode_utf16().chain(Some(0)).collect();
            let mut index = 0;
            let mut exists = BOOL(0);
            if collection.as_ref().is_some_and(|c| unsafe {
                c.FindFamilyName(PCWSTR(name.as_ptr()), &mut index, &mut exists)
                    .is_ok()
                    && exists.as_bool()
            }) {
                result = name;
                break;
            }
        }
        let result: Arc<[u16]> = result.into();
        self.text_cache
            .faces
            .borrow_mut()
            .insert(list.clone(), result.clone());
        result
    }
    pub(super) fn format_for(&self, font: &BaseFont) -> WinResult<IDWriteTextFormat> {
        if font == &BaseFont::default() {
            return Ok(self.code.clone());
        }
        if let Some(format) = self.text_cache.formats.borrow().get(font) {
            return Ok(format.clone());
        }
        let family = self.face_name(&font.family);
        let format = unsafe {
            let format = self.write.CreateTextFormat(
                PCWSTR(family.as_ptr()),
                None,
                DWRITE_FONT_WEIGHT(font.weight as i32),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font.size,
                w!("en-US"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let space = self
                .write
                .CreateTextLayout(&[32], &format, 1_000_000., 1_000.)?;
            format.SetIncrementalTabStop(4. * point(&space, 1).max(1.))?;
            format
        };
        self.text_cache
            .formats
            .borrow_mut()
            .insert(font.clone(), format.clone());
        Ok(format)
    }
    pub(in crate::workbench) fn metrics_for(&self, font: &BaseFont) -> Metrics {
        if let Some(m) = self.text_cache.metrics.borrow().get(font) {
            return *m;
        }
        let measure = |c: u16, style: Option<i32>, weight: Option<u16>| {
            let runs = if style.is_some() || weight.is_some() {
                vec![TextRun {
                    start: 0,
                    end: 1,
                    style,
                    weight,
                    ..Default::default()
                }]
            } else {
                vec![]
            };
            self.editor_layout(&[c], font, runs)
                .ok()
                .map(|l| point(&l, 1))
                .filter(|v| *v > 0.)
                .unwrap_or(7.7)
        };
        let width = |c| measure(c, None, None);
        let half = width(u16::from(b'n'));
        let matching = |w: f32| (w - half).abs() <= 0.005;
        let monospace = " 0123456789→·".encode_utf16().all(|c| matching(width(c)))
            && "|/-_ilm%".encode_utf16().all(|c| {
                matching(width(c))
                    && matching(measure(c, Some(DWRITE_FONT_STYLE_ITALIC.0), None))
                    && matching(measure(c, None, Some(700)))
            });
        let monospace = monospace
            && (&*font.features == crate::editor::font::FEATURES_OFF
                || ["fi", "<=", "=>", "==="].iter().all(|s| {
                    let units: Vec<_> = s.encode_utf16().collect();
                    self.editor_layout(&units, font, vec![]).is_ok_and(|l| {
                        (half * units.len() as f32 - point(&l, units.len())).abs() <= 0.005
                    })
                }));
        let m = Metrics {
            half,
            space: width(32),
            full: width(0xff4d),
            digit: (u16::from(b'0')..=u16::from(b'9'))
                .map(width)
                .fold(0., f32::max),
            monospace,
        };
        self.text_cache.metrics.borrow_mut().insert(font.clone(), m);
        m
    }
    fn apply_font_options(
        &self,
        layout: &IDWriteTextLayout,
        font: &BaseFont,
        len: usize,
    ) -> WinResult<()> {
        use crate::editor::font::{axis_tags, feature_tags};
        let range = DWRITE_TEXT_RANGE {
            startPosition: 0,
            length: len as u32,
        };
        let features = feature_tags(&font.features);
        unsafe {
            if let Ok(l) = layout.cast::<IDWriteTextLayout1>() {
                let kern = features
                    .iter()
                    .rev()
                    .find(|(tag, _)| *tag == u32::from_le_bytes(*b"kern"))
                    .is_none_or(|(_, v)| *v != 0);
                l.SetPairKerning(kern, range)?;
                if font.spacing != 0. {
                    l.SetCharacterSpacing(0., font.spacing, 0., range)?;
                }
            }
            if !features.is_empty() {
                let typography = self.write.CreateTypography()?;
                for (tag, parameter) in features {
                    typography.AddFontFeature(DWRITE_FONT_FEATURE {
                        nameTag: DWRITE_FONT_FEATURE_TAG(tag),
                        parameter,
                    })?;
                }
                layout.SetTypography(&typography, range)?;
            }
            let axes: Vec<_> = axis_tags(&font.variations)
                .into_iter()
                .map(|(tag, value)| DWRITE_FONT_AXIS_VALUE {
                    axisTag: DWRITE_FONT_AXIS_TAG(tag),
                    value,
                })
                .collect();
            if !axes.is_empty() {
                layout
                    .cast::<IDWriteTextLayout4>()?
                    .SetFontAxisValues(&axes, range)?;
            }
        }
        Ok(())
    }
    pub(in crate::workbench) fn editor_layout(
        &self,
        text: &[u16],
        font: &BaseFont,
        runs: Vec<TextRun>,
    ) -> WinResult<IDWriteTextLayout> {
        self.layout_with_boxes(text, font, runs, vec![])
    }
    fn layout_with_boxes(
        &self,
        text: &[u16],
        font: &BaseFont,
        runs: Vec<TextRun>,
        boxes: Vec<boxes::BoxRun>,
    ) -> WinResult<IDWriteTextLayout> {
        let key = ShapeKey {
            boxes,
            text: text.to_vec(),
            font: font.clone(),
            runs,
        };
        if let Some(layout) = self.text_cache.shapes.borrow().get(&key) {
            return Ok(layout.clone());
        }
        let format = self.format_for(font)?;
        let layout = unsafe {
            self.write
                .CreateTextLayout(text, &format, 1_000_000., 1_000_000.)?
        };
        let mut inks = self.inks.borrow_mut();
        for run in &key.runs {
            if run.end <= run.start {
                continue;
            }
            let range = DWRITE_TEXT_RANGE {
                startPosition: run.start,
                length: run.end - run.start,
            };
            unsafe {
                if let Some(f) = &run.family {
                    let name = self.face_name(f);
                    layout.SetFontFamilyName(PCWSTR(name.as_ptr()), range)?;
                }
                if let Some(px) = run.pixels {
                    let px = f32::from_bits(px);
                    if px.is_finite() && px > 0. {
                        layout.SetFontSize(px, range)?;
                    }
                }
                if let Some(w) = run.weight {
                    layout.SetFontWeight(DWRITE_FONT_WEIGHT(w as i32), range)?;
                }
                if let Some(s) = run.style {
                    layout.SetFontStyle(DWRITE_FONT_STYLE(s), range)?;
                }
                if let Some(v) = run.underline {
                    layout.SetUnderline(v, range)?;
                }
                if let Some(v) = run.strike {
                    layout.SetStrikethrough(v, range)?;
                }
                if let Some(rgb) = run.color {
                    if let std::collections::hash_map::Entry::Vacant(e) = inks.entry(rgb) {
                        e.insert(
                            self.target
                                .CreateSolidColorBrush(
                                    &D2D1_COLOR_F {
                                        a: (rgb & 255) as f32 / 255.,
                                        ..color(rgb >> 8)
                                    },
                                    None,
                                )?
                                .cast()?,
                        );
                    }
                    layout.SetDrawingEffect(&inks[&rgb], range)?;
                }
            }
        }
        drop(inks);
        if !text.is_empty() {
            self.apply_font_options(&layout, font, text.len())?;
        }
        self.install_boxes(&layout, &key)?;
        let mut cache = self.text_cache.shapes.borrow_mut();
        if cache.len() >= 768 {
            cache.clear();
        }
        cache.insert(key, layout.clone());
        Ok(layout)
    }
}
