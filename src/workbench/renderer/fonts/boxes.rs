// Native counterparts of viewLineRenderer's tab expansion and inline fixed-width spans.
use super::*;
use crate::editor::{
    piece_tree::PieceTree,
    row_text::{centered_cells, control, display_unit, RowText},
    view_settings::ViewSettings,
};
use std::ops::Range;
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) struct BoxRun {
    range: Range<usize>,
    width: u32,
    center: bool,
    empty: bool,
}
#[windows::core::implement(IDWriteInlineObject)]
struct InlineBox {
    text: Option<IDWriteTextLayout>,
    metrics: DWRITE_INLINE_OBJECT_METRICS,
    offset: f32,
}
impl IDWriteInlineObject_Impl for InlineBox_Impl {
    fn Draw(
        &self,
        ctx: *const core::ffi::c_void,
        renderer: Option<&IDWriteTextRenderer>,
        x: f32,
        y: f32,
        _sideways: BOOL,
        _rtl: BOOL,
        _ink: Option<&windows::core::IUnknown>,
    ) -> WinResult<()> {
        if let (Some(layout), Some(renderer)) = (&self.text, renderer) {
            unsafe {
                layout.Draw(Some(ctx), renderer, x + self.offset, y)?;
            }
        }
        Ok(())
    }
    fn GetMetrics(&self) -> WinResult<DWRITE_INLINE_OBJECT_METRICS> {
        Ok(self.metrics)
    }
    fn GetOverhangMetrics(&self) -> WinResult<DWRITE_OVERHANG_METRICS> {
        Ok(Default::default())
    }
    fn GetBreakConditions(
        &self,
        before: *mut DWRITE_BREAK_CONDITION,
        after: *mut DWRITE_BREAK_CONDITION,
    ) -> WinResult<()> {
        unsafe {
            *before = DWRITE_BREAK_CONDITION_NEUTRAL;
            *after = DWRITE_BREAK_CONDITION_NEUTRAL;
        }
        Ok(())
    }
}
pub(in crate::workbench) struct RowLayout {
    pub(in crate::workbench) native: IDWriteTextLayout,
    offsets: Vec<usize>,
    indices: Vec<usize>,
    pub(in crate::workbench) controls: Vec<usize>,
}
impl RowLayout {
    pub(in crate::workbench) fn display_offset(&self, i: usize) -> usize {
        self.offsets.get(i).copied().unwrap_or(i)
    }
    pub(in crate::workbench) fn width(&self) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = self.native.GetMetrics(&mut m);
        }
        m.widthIncludingTrailingWhitespace
    }
    pub(in crate::workbench) fn point(&self, i: usize) -> f32 {
        point(&self.native, self.display_offset(i))
    }
    pub(in crate::workbench) fn index(&self, x: f32) -> usize {
        let i = index(&self.native, x);
        self.indices.get(i).copied().unwrap_or(i)
    }
}
impl Renderer {
    pub(super) fn install_boxes(
        &self,
        layout: &IDWriteTextLayout,
        key: &ShapeKey,
    ) -> WinResult<()> {
        for b in &key.boxes {
            let width = f32::from_bits(b.width);
            let content = &key.text[b.range.clone()];
            let mut line = DWRITE_LINE_METRICS::default();
            let mut offset = 0.;
            let inner = if b.empty {
                None
            } else {
                let runs = key
                    .runs
                    .iter()
                    .filter_map(|r| {
                        let start = (r.start as usize).max(b.range.start);
                        let end = (r.end as usize).min(b.range.end);
                        (start < end).then(|| TextRun {
                            start: (start - b.range.start) as u32,
                            end: (end - b.range.start) as u32,
                            ..r.clone()
                        })
                    })
                    .collect();
                let child = self.editor_layout(content, &key.font, runs)?;
                let mut count = 0;
                unsafe {
                    child.GetLineMetrics(Some(std::slice::from_mut(&mut line)), &mut count)?;
                }
                if b.center {
                    offset = (width - point(&child, content.len())) / 2.;
                }
                Some(child)
            };
            let object: IDWriteInlineObject = InlineBox {
                text: inner,
                offset,
                metrics: DWRITE_INLINE_OBJECT_METRICS {
                    width,
                    height: line.height,
                    baseline: line.baseline,
                    supportsSideways: BOOL(0),
                },
            }
            .into();
            unsafe {
                layout.SetInlineObject(
                    &object,
                    DWRITE_TEXT_RANGE {
                        startPosition: b.range.start as u32,
                        length: b.range.len() as u32,
                    },
                )?;
            }
        }
        Ok(())
    }
    pub(in crate::workbench) fn row_layout(
        &self,
        fragment: &RowText,
        b: &PieceTree,
        line: usize,
        units: &[u16],
        settings: &ViewSettings,
        mut runs: Vec<TextRun>,
    ) -> WinResult<RowLayout> {
        let metrics = self.metrics_for(&settings.font);
        let two = settings.two_cell && metrics.monospace;
        let mut fixed = vec![];
        if let Some(p) = &fragment.projection {
            let mut inserted = 0;
            for chunk in p.chunks.iter() {
                let start = chunk.offset + inserted;
                let size = chunk.text.encode_utf16().count();
                let end = start + size;
                inserted += size;
                let Some(em) = chunk.width.filter(|v| v.is_finite() && *v >= 0.) else {
                    continue;
                };
                if (size > 0 && end > fragment.from && start < fragment.to)
                    || (size == 0
                        && start >= fragment.from
                        && (start < fragment.to || start == fragment.to && fragment.at_end))
                {
                    fixed.push((
                        start.saturating_sub(fragment.from)..end.min(fragment.to) - fragment.from,
                        (em as f32 * settings.font.size).to_bits(),
                    ));
                }
            }
        }
        let tabs = units.contains(&9);
        let cells = centered_cells(
            units,
            runs.iter()
                .filter(|r| r.color.is_some())
                .map(|r| r.start as usize..r.end as usize),
            two,
        );
        let transformed = units.iter().any(|&u| {
            matches!(u, 0 | 0x85 | 0x2028 | 0x2029 | 0xfeff)
                || settings.render_controls && control(u)
        });
        if fixed.is_empty() && !tabs && cells.is_empty() && !transformed {
            return Ok(RowLayout {
                native: self.editor_layout(units, &settings.font, runs)?,
                offsets: vec![],
                indices: vec![],
                controls: vec![],
            });
        }
        let mut display = Vec::with_capacity(units.len());
        let mut offsets = Vec::with_capacity(units.len() + 1);
        let mut indices = vec![0];
        let mut boxes = vec![];
        let mut controls = vec![];
        let mut f = 0;
        let mut col = if tabs {
            fragment.tab_column(
                b,
                line,
                settings.wrap_rules.tab_size,
                settings.render_controls,
            )
        } else {
            0
        };
        for i in 0..=units.len() {
            while f < fixed.len() && fixed[f].0.start == i && fixed[f].0.is_empty() {
                let at = display.len();
                display.push(0xfffc);
                indices.push(i);
                boxes.push(BoxRun {
                    range: at..at + 1,
                    width: fixed[f].1,
                    center: false,
                    empty: true,
                });
                f += 1;
            }
            offsets.push(display.len());
            let Some(&u) = units.get(i) else {
                break;
            };
            let start = display.len();
            col += display_unit(
                &mut display,
                u,
                col,
                settings.wrap_rules.tab_size,
                settings.render_controls,
            );
            let count = display.len() - start;
            if settings.render_controls && control(u) {
                controls.push(i);
                runs.push(TextRun {
                    start: i as u32,
                    end: (i + 1) as u32,
                    color: Some(0xffffffff),
                    ..Default::default()
                });
            }
            for j in 1..=count {
                indices.push(i + usize::from(j * 2 >= count));
            }
            if let Some((range, width)) = fixed.get(f).filter(|(range, _)| range.contains(&i)) {
                if i + 1 == range.end {
                    boxes.push(BoxRun {
                        range: offsets[range.start]..display.len(),
                        width: *width,
                        center: false,
                        empty: false,
                    });
                    f += 1;
                }
            } else if cells.get(i) == Some(&true) {
                boxes.push(BoxRun {
                    range: offsets[i]..display.len(),
                    width: (2. * metrics.space).to_bits(),
                    center: true,
                    empty: false,
                });
            }
        }
        for run in &mut runs {
            run.start = offsets[run.start as usize] as u32;
            run.end = offsets[run.end as usize] as u32;
        }
        Ok(RowLayout {
            native: self.layout_with_boxes(&display, &settings.font, runs, boxes)?,
            offsets,
            indices,
            controls,
        })
    }
}
