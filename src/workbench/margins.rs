use super::*;
use crate::editor::{
    core::Range,
    decoration_store::{DecorationId, Filter},
    folding::decoration::{self, Controls},
    margin::{self, Glyph, GlyphKind, GlyphLanes, Lane, Layout, Overlay, PlacedGlyph},
    view_lines::ViewLines,
    view_settings::{parse_jsonc, ViewSettings, Wrap},
};
use serde_json::Value;
use std::{ops::RangeInclusive, sync::Arc};

#[derive(Default)]
pub(super) struct Settings {
    targets: [Option<PathBuf>; 2],
    screen_reader: bool,
    plain: ViewSettings,
    languages: HashMap<String, ViewSettings>,
}
impl Settings {
    pub(super) fn for_doc(&self, doc: &Document) -> &ViewSettings {
        let id = if doc.language.is_none()
            && doc
                .path
                .as_deref()
                .is_some_and(|p| self.targets.iter().flatten().any(|f| f == p))
        {
            "jsonc"
        } else {
            doc.language_id()
        };
        self.languages.get(id).unwrap_or(&self.plain)
    }
    pub(super) fn for_file(&self, path: Option<&Path>) -> &ViewSettings {
        let id = if path.is_some_and(|p| self.targets.iter().flatten().any(|f| f == p)) {
            "jsonc"
        } else {
            rscode::languages::detect(path, None).id.as_str()
        };
        self.languages.get(id).unwrap_or(&self.plain)
    }
}
fn config_paths(app: &App) -> [Option<PathBuf>; 2] {
    [
        app.session
            .as_ref()
            .map(|s| s.data_dir.join("User/settings.json")),
        app.root.as_ref().map(|r| r.join(".vscode/settings.json")),
    ]
}
impl App {
    pub(super) fn settings_file(&self, path: Option<&Path>) -> bool {
        path.is_some_and(|p| self.settings.targets.iter().flatten().any(|f| f == p))
    }
    pub(super) fn reload_settings(&mut self) {
        let targets = config_paths(self).map(|p| p.map(|f| f.canonicalize().unwrap_or(f)));
        let [user, workspace] = targets.clone().map(|p| {
            p.and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|s| parse_jsonc(&s).ok())
                .unwrap_or(Value::Null)
        });
        self.recovery.hot_exit =
            crate::backup::tracker::HotExit::setting(user["files.hotExit"].as_str());
        let auto_save_str = workspace["files.autoSave"]
            .as_str()
            .or_else(|| user["files.autoSave"].as_str());
        self.auto_save = explorer::AutoSave::parse(auto_save_str);
        self.auto_save_delay = workspace["files.autoSaveDelay"]
            .as_u64()
            .or_else(|| user["files.autoSaveDelay"].as_u64())
            .unwrap_or(1000)
            .clamp(100, 60_000);
        self.tokens
            .configure(crate::editor::theme_customizations::token_rules(
                &user,
                &workspace,
                "2026 Dark",
            ));
        let read = |lang| ViewSettings::read(&user, &workspace, lang);
        let mut screen_reader = 0i32;
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
                windows_sys::Win32::UI::WindowsAndMessaging::SPI_GETSCREENREADER,
                0,
                (&mut screen_reader as *mut i32).cast(),
                0,
            );
        }
        let mut languages = HashMap::new();
        for scope in [&user, &workspace] {
            if let Some(obj) = scope.as_object() {
                for key in obj.keys() {
                    if let Some(inner) = key.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                        for part in inner.split("][") {
                            let id = part.trim();
                            if !id.is_empty() && !languages.contains_key(id) {
                                languages.insert(id.to_owned(), read(id));
                            }
                        }
                    }
                }
            }
        }
        let next = Settings {
            screen_reader: screen_reader != 0,
            targets,
            plain: read("plaintext"),
            languages,
        };
        for id in 0..self.docs.len() {
            let Some(doc) = self.docs[id].as_ref() else {
                continue;
            };
            let before = self.settings.for_doc(doc).folding;
            let after = next.for_doc(doc).folding;
            if !after.enabled
                || before.maximum_regions != after.maximum_regions
                || before.enabled != after.enabled
            {
                self.forget_folds(id, doc.model.identity);
            }
        }
        self.settings = next;
        self.configure_models();
    }
    pub(super) fn configure_models(&mut self) {
        for doc in self.docs.iter_mut().flatten() {
            doc.model
                .configure_indentation(self.settings.for_doc(doc).indentation);
        }
    }
    pub(super) fn view_settings(&self, id: usize) -> ViewSettings {
        let mut settings = self.docs[id]
            .as_ref()
            .map_or_else(
                || self.settings.for_file(None),
                |d| self.settings.for_doc(d),
            )
            .clone()
            .with_screen_reader(self.settings.screen_reader)
            .zoomed(self.font_zoom);
        if let Some(d) = &self.docs[id] {
            settings.wrap_rules.tab_size = d.model.indentation.tab_size;
        }
        settings
    }
    pub(super) fn effective_wrap(&self, id: usize) -> bool {
        let model = &self.docs[id].as_ref().unwrap().model;
        self.wrapped
            .get(&model.identity)
            .copied()
            .unwrap_or_else(|| self.view_settings(id).wrap != Wrap::Off)
    }
}
#[derive(Clone, Default)]
pub(super) struct Cache {
    lanes: Arc<GlyphLanes>,
    lane_key: Option<(u64, u64, u64, u64)>,
    pub widgets: crate::editor::glyph_widgets::GlyphWidgets,
    fold_key: Option<(u64, u64, u64, Controls, bool)>,
    fold_ids: Arc<Vec<DecorationId>>,
    fold_doc: Option<usize>,
    pub geometry: Layout,
}
impl App {
    pub(super) fn prepare_margin(&mut self, g: usize) -> ViewSettings {
        let doc = self.views[g].doc;
        let settings = self.view_settings(doc);
        let v = &mut self.views[g];
        let prev = v.margin.fold_doc;
        let m = &self.docs[doc].as_ref().unwrap().model;
        let folds = v.folds.get(&doc);
        let key = (
            m.identity,
            v.tabs.id,
            folds.map_or(0, |f| f.generation),
            settings.controls,
            settings.fold_highlight,
        );
        if v.margin.fold_key != Some(key) {
            let same = prev == Some(doc)
                && v.margin
                    .fold_key
                    .is_some_and(|k| (k.0, k.1) == (key.0, key.1));
            if !same {
                if let Some(d) = prev
                    .and_then(|id| self.docs.get_mut(id))
                    .and_then(Option::as_mut)
                {
                    let old = &mut d.model;
                    old.decorations
                        .delta(&old.buffer, v.tabs.id, &v.margin.fold_ids, &[], false);
                }
            }
            let m = &mut self.docs[doc].as_mut().unwrap().model;
            let new = folds
                .map(|f| {
                    decoration::ranges(
                        &f.model.regions,
                        &m.buffer,
                        settings.controls,
                        settings.fold_highlight,
                    )
                })
                .unwrap_or_default();
            let old = if same {
                v.margin.fold_ids.as_slice()
            } else {
                &[]
            };
            v.margin.fold_ids =
                Arc::new(m.decorations.delta(&m.buffer, v.tabs.id, old, &new, false));
            v.margin.fold_doc = Some(doc);
            v.margin.fold_key = Some(key);
        }
        let m = &self.docs[doc].as_ref().unwrap().model;
        let key = (
            m.identity,
            m.version,
            m.decorations.glyph_revision,
            v.margin.widgets.revision,
        );
        if v.margin.lane_key != Some(key) {
            if v.margin.lane_key.is_none_or(|k| k.0 != m.identity) {
                v.margin.lanes = Arc::default();
            }
            let mut sources: Vec<_> = m
                .decorations
                .glyph_decorations()
                .map(|d| {
                    let o = &d.options.attributes()["glyphMargin"];
                    (
                        Range::new(
                            m.buffer.position_at(d.range.start),
                            m.buffer.position_at(d.range.end),
                        ),
                        Lane::from_number(o["position"].as_u64().unwrap_or(2)),
                        o["persistLane"] == true,
                    )
                })
                .collect();
            for w in v.margin.widgets.entries() {
                let p = &w.position;
                let b = &m.buffer;
                sources.push((
                    Range::new(
                        b.position_at(b.offset_at(p.range.start)),
                        b.position_at(b.offset_at(p.range.end)),
                    ),
                    p.lane,
                    false,
                ));
            }
            Arc::make_mut(&mut v.margin.lanes).recompute(sources);
            v.margin.lane_key = Some(key);
        }
        v.margin.geometry = settings
            .layout(v.metrics.digit, v.metrics.half, settings.row_height as f32)
            .compute(
                m.buffer.line_count().to_string().len(),
                v.margin.lanes.required,
                0.,
            );
        settings
    }
}
pub(super) struct LineDrag {
    key: (u64, u64, u64),
    seed: std::ops::Range<usize>,
    cursors: Vec<Cursor>,
    index: usize,
    pub held: bool,
}
impl App {
    pub(super) fn margin_down(&mut self, g: usize, row: usize) {
        use crate::editor::margin_selection::Hit;
        self.focus_group(g);
        self.focus = None;
        let v = &self.views[g];
        let line = v.projection.lines.segment(row).line;
        let geom = v.margin.geometry;
        let left = self.panes[g].x;
        match geom.hit(
            self.mouse.0 - left,
            v.vertical.lines().heights.base() as f32,
            &v.margin.lanes,
            line,
            false,
            false,
        ) {
            Hit::Glyph(_) => self.preference_menu_at(g, line),
            Hit::LineNumber => {
                self.select_margin_row(row, self.mods.shift_key(), self.mods.alt_key())
            }
            _ => {}
        }
    }
    pub(super) fn select_margin_row(&mut self, row: usize, extend: bool, multi: bool) {
        use crate::editor::{commands::multicursor::normalize, margin_selection::select_line};
        let v = &self.views[self.group];
        let model = &self.docs[v.doc].as_ref().unwrap().model;
        let key = (v.tabs.id, model.identity, model.version);
        let previous = self
            .line_drag
            .as_ref()
            .filter(|s| s.key == key && s.cursors == model.cursors);
        let index = if multi {
            previous.map_or(model.cursors.len() - 1, |s| s.index)
        } else {
            0
        };
        let seed = extend.then(|| {
            previous
                .map(|s| s.seed.clone())
                .unwrap_or(model.cursors[index].anchor..model.cursors[index].anchor)
        });
        let (seed, selected) = select_line(&model.buffer, &v.projection.lines, row, seed);
        let mut cursors = if multi { model.cursors.clone() } else { vec![] };
        if multi && extend {
            cursors[index] = selected;
        } else if multi && cursors.len() > 1 && cursors.iter().any(|c| c.active == selected.active)
        {
            cursors.remove(
                cursors
                    .iter()
                    .position(|c| c.active == selected.active)
                    .unwrap(),
            );
        } else {
            cursors.push(selected);
        }
        let cursors = normalize(cursors);
        let index = cursors.iter().position(|c| *c == selected).unwrap_or(0);
        self.model().cursors = cursors.clone();
        self.model().stop_group();
        self.views[self.group].rectangle = None;
        self.line_drag = Some(LineDrag {
            key,
            seed,
            cursors,
            index,
            held: true,
        });
    }
    pub(super) fn drag_margin_row(&mut self) -> bool {
        if !self.line_drag.as_ref().is_some_and(|s| s.held) {
            return false;
        }
        let Some(body) = self.panes.get(self.group) else {
            return false;
        };
        let row = self.views[self.group].screen_row(self.mouse.1 - body.y);
        self.select_margin_row(row, true, self.mods.alt_key());
        true
    }
}
pub(super) struct Margins {
    pub lines: Vec<Vec<Overlay>>,
    pub margin: Vec<Vec<Overlay>>,
    pub glyphs: Vec<PlacedGlyph>,
    pub folded: Vec<bool>,
    pub placeholder: Vec<bool>,
}
impl Cache {
    pub(super) fn required(&self) -> usize {
        self.lanes.required
    }
    pub(super) fn viewport(
        &self,
        model: &TextModel,
        view: &ViewLines,
        owner: u64,
        visible: RangeInclusive<usize>,
    ) -> Margins {
        let first = *visible.start();
        let last = *visible.end();
        let b = &model.buffer;
        let first_line = view.segment(first).line;
        let last_line = view.segment(last).line;
        let mut spans = vec![];
        let mut begin = b.line_start(first_line);
        if last_line - first_line > last - first {
            for (a, z) in view
                .model_hidden()
                .spans()
                .filter(|&(a, z)| z >= first_line && a <= last_line)
            {
                if a > first_line {
                    spans.push(begin..b.line_end(a - 1));
                }
                begin = b.line_start(z + 1);
            }
        }
        let end = b.offset_at(view.input(last, usize::MAX, b));
        if begin <= end {
            spans.push(begin..end);
        }
        let mut seen = HashSet::new();
        let mut glyphs = vec![];
        let mut lines = vec![];
        let mut margin = vec![];
        let mut folded = vec![false; last - first + 1];
        let mut placeholder = folded.clone();
        for span in spans {
            for d in model.decorations.query(
                span,
                Filter {
                    owner,
                    ..Default::default()
                },
            ) {
                if !seen.insert(d.id) {
                    continue;
                }
                let v = d.options.attributes();
                let whole = d.options.flag("isWholeLine");
                let (a, z) = view.decoration_rows(
                    b,
                    Range::new(b.position_at(d.range.start), b.position_at(d.range.end)),
                    whole,
                    crate::editor::wrapping::Affinity::Right,
                );
                let z_index = v["zIndex"].as_i64().unwrap_or(0) as i32;
                if let Some(c) = v["glyphMarginClassName"].as_str() {
                    glyphs.push(Glyph {
                        rows: a..=z,
                        lane: Lane::from_number(v["glyphMargin"]["position"].as_u64().unwrap_or(2)),
                        z: z_index,
                        kind: GlyphKind::Decoration(c),
                    });
                }
                for (key, end_row) in [
                    ("linesDecorationsClassName", z),
                    ("firstLineDecorationClassName", a),
                    ("marginClassName", z),
                ] {
                    if let Some(c) = v[key].as_str() {
                        let out = if key == "marginClassName" {
                            &mut margin
                        } else {
                            &mut lines
                        };
                        out.push(Overlay {
                            rows: a..=end_row,
                            class: c.into(),
                            tooltip: v["linesDecorationsTooltip"].as_str().map(str::to_owned),
                            z: z_index,
                        });
                    }
                }
                if d.options.class() == Some("folded-background") {
                    for n in a.max(first)..=z.min(last) {
                        folded[n - first] = true;
                    }
                }
                if v["afterContentClassName"] == "inline-folded" && visible.contains(&z) {
                    placeholder[z - first] = true;
                }
            }
        }
        for w in self.widgets.entries() {
            let p = &w.position;
            let (a, z) = view.decoration_rows(
                b,
                Range::new(
                    b.position_at(b.offset_at(p.range.start)),
                    b.position_at(b.offset_at(p.range.end)),
                ),
                false,
                crate::editor::wrapping::Affinity::Left,
            );
            glyphs.push(Glyph {
                rows: a..=z,
                lane: p.lane,
                z: p.z,
                kind: GlyphKind::Widget(&w.id),
            });
        }
        Margins {
            lines: margin::overlay_rows(visible.clone(), lines),
            margin: margin::overlay_rows(visible.clone(), margin),
            folded,
            placeholder,
            glyphs: margin::glyphs(&self.lanes, visible, |row| view.segment(row).line, &glyphs),
        }
    }
}
