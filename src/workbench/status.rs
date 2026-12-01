use super::*;
use rscode::encoding::{Encoding, ENCODINGS};
use rscode::languages;
use winit::keyboard::{Key, NamedKey};

const VISIBLE_ROWS: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatusKind {
    Encoding,
    EncodingReopen,
    EncodingSave,
    Eol,
    Language,
}

pub(super) struct Picker {
    doc: usize,
    identity: u64,
    kind: StatusKind,
    selected: usize,
    scroll: usize,
    bounds: Rect,
}

struct Row {
    index: usize,
    label: &'static str,
    detail: &'static str,
}

const ENCODING_ACTIONS: &[(&str, &str)] = &[
    (
        "Reopen with Encoding",
        "Read file from disk using another encoding",
    ),
    ("Save with Encoding", "Save document using another encoding"),
];
const EOLS: &[(&str, &str)] = &[("LF", "\n"), ("CRLF", "\r\n")];

impl Picker {
    fn rows(
        &self,
        query: &str,
        has_path: bool,
        current_enc: &'static Encoding,
        lang_override: Option<&str>,
        detected_lang: &'static str,
    ) -> Vec<Row> {
        let query = query.trim().to_lowercase();
        let all: Vec<Row> = match self.kind {
            StatusKind::Encoding => ENCODING_ACTIONS
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != 0 || has_path)
                .map(|(index, &(label, detail))| Row {
                    index,
                    label,
                    detail,
                })
                .collect(),
            StatusKind::EncodingReopen | StatusKind::EncodingSave => {
                let reopen = self.kind == StatusKind::EncodingReopen;
                ENCODINGS
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| !reopen || !e.encode_only)
                    .map(|(index, e)| Row {
                        index,
                        label: e.label_long,
                        detail: if e == current_enc { "Current" } else { e.id },
                    })
                    .collect()
            }
            StatusKind::Eol => EOLS
                .iter()
                .enumerate()
                .map(|(index, &(label, _))| Row {
                    index,
                    label,
                    detail: "",
                })
                .collect(),
            StatusKind::Language => {
                let canonical_override = lang_override.map(languages::canonical_id);
                let mut rows = Vec::with_capacity(languages::all().len() + 1);
                rows.push(Row {
                    index: 0,
                    label: "Auto Detect",
                    detail: if canonical_override.is_none() {
                        "Current"
                    } else {
                        ""
                    },
                });
                for lang in languages::all().iter().filter(|l| !l.hidden) {
                    let detail = if canonical_override == Some(lang.id.as_str()) {
                        "Current"
                    } else if canonical_override.is_none() && lang.id == detected_lang {
                        "Auto-Detected"
                    } else {
                        lang.id.as_str()
                    };
                    rows.push(Row {
                        index: lang.index + 1,
                        label: lang.label.as_str(),
                        detail,
                    });
                }
                rows
            }
        };
        if query.is_empty() {
            return all;
        }
        let mut ranked: Vec<(u8, usize, Row)> = all
            .into_iter()
            .enumerate()
            .filter_map(|(pos, r)| {
                let label_lc = r.label.to_lowercase();
                let detail_lc = r.detail.to_lowercase();
                let rank = if label_lc == query
                    || (self.kind == StatusKind::Language
                        && r.index > 0
                        && languages::all()
                            .get(r.index - 1)
                            .is_some_and(|l| l.id == query))
                    || (matches!(
                        self.kind,
                        StatusKind::EncodingReopen | StatusKind::EncodingSave
                    ) && ENCODINGS.get(r.index).is_some_and(|e| e.id == query))
                {
                    Some(0u8)
                } else if label_lc.starts_with(&query)
                    || (self.kind == StatusKind::Language
                        && r.index > 0
                        && languages::all()
                            .get(r.index - 1)
                            .is_some_and(|l| l.id.starts_with(&query)))
                    || (matches!(
                        self.kind,
                        StatusKind::EncodingReopen | StatusKind::EncodingSave
                    ) && ENCODINGS
                        .get(r.index)
                        .is_some_and(|e| e.id.starts_with(&query)))
                {
                    Some(1)
                } else if label_lc.contains(&query) || detail_lc.contains(&query) {
                    Some(2)
                } else if (matches!(
                    self.kind,
                    StatusKind::EncodingReopen | StatusKind::EncodingSave
                ) && ENCODINGS.get(r.index).is_some_and(|e| {
                    e.id.contains(&query) || e.label_short.to_lowercase().contains(&query)
                })) || (self.kind == StatusKind::Language
                    && r.index > 0
                    && languages::all().get(r.index - 1).is_some_and(|l| {
                        l.id.contains(&query)
                            || l.aliases.iter().any(|a| a.to_lowercase().contains(&query))
                            || l.extensions.iter().any(|e| e.contains(&query))
                            || l.filenames.iter().any(|f| f.contains(&query))
                    }))
                {
                    Some(3)
                } else {
                    None
                };
                rank.map(|k| (k, pos, r))
            })
            .collect();
        ranked.sort_by_key(|(k, pos, _)| (*k, *pos));
        ranked.into_iter().map(|(_, _, r)| r).collect()
    }
    fn ensure_visible(&mut self, rows: &[Row]) {
        if let Some(pos) = rows.iter().position(|r| r.index == self.selected) {
            if pos < self.scroll {
                self.scroll = pos;
            } else if pos >= self.scroll + VISIBLE_ROWS {
                self.scroll = pos + 1 - VISIBLE_ROWS;
            }
        }
        let max_scroll = rows.len().saturating_sub(VISIBLE_ROWS);
        self.scroll = self.scroll.min(max_scroll);
    }
    fn filter(
        &mut self,
        query: &str,
        has_path: bool,
        current_enc: &'static Encoding,
        lang_override: Option<&str>,
        detected_lang: &'static str,
    ) {
        let rows = self.rows(query, has_path, current_enc, lang_override, detected_lang);
        self.selected = rows.first().map_or(usize::MAX, |r| r.index);
        self.scroll = 0;
    }
}

impl App {
    pub(super) fn open_status_picker(&mut self, kind: StatusKind) {
        let d = self.doc();
        let kind = if kind == StatusKind::Encoding && d.path.is_none() {
            StatusKind::EncodingSave
        } else {
            kind
        };
        let enc_index = ENCODINGS.iter().position(|e| e == d.encoding).unwrap_or(0);
        let selected = match kind {
            StatusKind::Encoding => 0,
            StatusKind::EncodingReopen => {
                if d.encoding.encode_only {
                    0
                } else {
                    enc_index
                }
            }
            StatusKind::EncodingSave => enc_index,
            StatusKind::Eol => usize::from(d.model.buffer.eol == "\r\n"),
            StatusKind::Language => match d.language.as_deref() {
                None => 0,
                Some(id) => languages::by_id(id)
                    .filter(|l| !l.hidden)
                    .map_or(languages::plaintext().index + 1, |l| l.index + 1),
            },
        };
        let mut picker = Picker {
            doc: self.id(),
            identity: d.model.identity,
            kind,
            selected,
            scroll: 0,
            bounds: Rect::default(),
        };
        let rows = picker.rows(
            "",
            d.path.is_some(),
            d.encoding,
            d.language.as_deref(),
            d.language_id(),
        );
        picker.ensure_visible(&rows);
        self.status_picker = Some(picker);
        self.indent_picker = None;
        self.fields
            .get_mut(&Field::StatusPicker)
            .unwrap()
            .set(String::new());
        self.focus = Some(Field::StatusPicker);
        self.palette = false;
        self.menu = None;
        self.tab_menu = None;
        self.pref_menu = None;
    }

    pub(super) fn sync_status_picker_filter(&mut self) {
        if self.status_picker.is_none() {
            return;
        }
        let query = self.fields[&Field::StatusPicker].s.clone();
        let d = self.doc();
        let has_path = d.path.is_some();
        let current_enc = d.encoding;
        let lang_override = d.language.clone();
        let detected_lang = d.language_id();
        if let Some(p) = self.status_picker.as_mut() {
            p.filter(
                &query,
                has_path,
                current_enc,
                lang_override.as_deref(),
                detected_lang,
            );
        }
    }

    pub(super) fn accept_status_choice(&mut self, i: usize) {
        let Some(p) = self.status_picker.take() else {
            return;
        };
        if self.focus == Some(Field::StatusPicker) {
            self.focus = None;
        }
        if self.id() != p.doc || self.doc().model.identity != p.identity {
            return;
        }
        match p.kind {
            StatusKind::Encoding => {
                if i == 0 {
                    self.open_status_picker(StatusKind::EncodingReopen);
                } else if i == 1 {
                    self.open_status_picker(StatusKind::EncodingSave);
                }
            }
            StatusKind::EncodingReopen => {
                let Some(enc) = ENCODINGS.get(i) else {
                    return;
                };
                if enc.encode_only {
                    return;
                }
                let id = self.id();
                if self.docs[id].as_ref().is_some_and(Document::modified)
                    && rfd::MessageDialog::new()
                        .set_title("Reopen with Encoding")
                        .set_description(format!(
                            "Reopen {} with {} and discard unsaved changes?",
                            self.name(id),
                            enc.label_long
                        ))
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show()
                        != rfd::MessageDialogResult::Yes
                {
                    return;
                }
                let result = self.docs[id].as_mut().unwrap().reopen_with_encoding(enc);
                match result {
                    Ok(old_identity) => {
                        let cfg = self
                            .settings
                            .for_doc(self.docs[id].as_ref().unwrap())
                            .indentation;
                        let doc = self.docs[id].as_mut().unwrap();
                        doc.model.configure_indentation(cfg);
                        self.tokens.forget(old_identity);
                        self.fonts.forget(old_identity);
                        self.forget_folds(id, old_identity);
                        self.wrapped.remove(&old_identity);
                        self.brackets = Default::default();
                        for g in 0..self.views.len() {
                            if self.views[g].doc == id {
                                self.detach_view_marks(g);
                                self.views[g].top = 0;
                                self.views[g].top_delta = 0;
                                self.views[g].left = 0;
                            }
                        }
                        self.notice(format!("Reopened with {}", enc.label_long));
                        self.reveal();
                    }
                    Err(e) => self.notice(e),
                }
            }
            StatusKind::EncodingSave => {
                let Some(enc) = ENCODINGS.get(i) else {
                    return;
                };
                let id = self.id();
                let changed = self.docs[id].as_mut().unwrap().set_encoding(enc);
                let has_path = self.docs[id].as_ref().is_some_and(|d| d.path.is_some());
                if has_path {
                    if self.save(id, false) {
                        self.notice(format!("Saved with {}", enc.label_long));
                    }
                } else if changed {
                    self.notice(format!("Encoding set to {}", enc.label_long));
                    self.schedule_checkpoint(Instant::now());
                }
                self.reveal();
            }
            StatusKind::Eol => {
                if let Some(&(label, eol)) = EOLS.get(i) {
                    let version = self.doc().model.version;
                    match self.model().set_eol(eol) {
                        Ok(true) => {
                            self.notice(format!("End of line sequence set to {label}"));
                            if self.doc().model.version != version {
                                self.changed();
                            } else {
                                self.reveal();
                            }
                        }
                        Ok(false) => {}
                        Err(e) => self.notice(e),
                    }
                }
            }
            StatusKind::Language => {
                let (label, next) = if i == 0 {
                    ("Auto Detect", None)
                } else if let Some(lang) = languages::all().get(i - 1).filter(|l| !l.hidden) {
                    (lang.label.as_str(), Some(lang.id.clone()))
                } else {
                    return;
                };
                let id = self.id();
                let identity = {
                    let doc = self.docs[id].as_mut().unwrap();
                    doc.language = next;
                    let cfg = self.settings.for_doc(doc).indentation;
                    doc.model.configure_indentation(cfg);
                    doc.model.identity
                };
                self.tokens.forget(identity);
                self.fonts.forget(identity);
                self.forget_folds(id, identity);
                self.brackets = Default::default();
                self.notice(format!("Language mode set to {label}"));
                self.reveal();
            }
        }
    }

    pub(super) fn scroll_status_picker(&mut self, dy: f32) -> bool {
        let Some(p) = &self.status_picker else {
            return false;
        };
        if !p.bounds.hit(self.mouse.0, self.mouse.1) {
            return false;
        }
        let query = self.fields[&Field::StatusPicker].s.clone();
        let d = self.doc();
        let has_path = d.path.is_some();
        let current_enc = d.encoding;
        let lang_override = d.language.clone();
        let detected_lang = d.language_id();
        let p = self.status_picker.as_mut().unwrap();
        let rows = p.rows(
            &query,
            has_path,
            current_enc,
            lang_override.as_deref(),
            detected_lang,
        );
        let max_scroll = rows.len().saturating_sub(VISIBLE_ROWS);
        let delta = if dy > 0. { -3isize } else { 3isize };
        p.scroll = p.scroll.saturating_add_signed(delta).min(max_scroll);
        true
    }

    pub(super) fn status_picker_key(&mut self, event: &winit::event::KeyEvent) -> bool {
        if self.status_picker.is_none() {
            return false;
        }
        let query = self.fields[&Field::StatusPicker].s.clone();
        let d = self.doc();
        let has_path = d.path.is_some();
        let current_enc = d.encoding;
        let lang_override = d.language.clone();
        let detected_lang = d.language_id();
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.status_picker = None;
                if self.focus == Some(Field::StatusPicker) {
                    self.focus = None;
                }
                true
            }
            Key::Named(NamedKey::Enter) => {
                let i = self
                    .status_picker
                    .as_ref()
                    .map_or(usize::MAX, |p| p.selected);
                if i != usize::MAX {
                    self.accept_status_choice(i);
                }
                true
            }
            Key::Named(
                key @ (NamedKey::ArrowDown
                | NamedKey::ArrowUp
                | NamedKey::PageDown
                | NamedKey::PageUp),
            ) => {
                let p = self.status_picker.as_mut().unwrap();
                let rows = p.rows(
                    &query,
                    has_path,
                    current_enc,
                    lang_override.as_deref(),
                    detected_lang,
                );
                if !rows.is_empty() {
                    let at = rows.iter().position(|r| r.index == p.selected).unwrap_or(0);
                    let next = match key {
                        NamedKey::ArrowDown => (at + 1) % rows.len(),
                        NamedKey::ArrowUp => (at + rows.len() - 1) % rows.len(),
                        NamedKey::PageDown => (at + VISIBLE_ROWS).min(rows.len() - 1),
                        _ => at.saturating_sub(VISIBLE_ROWS),
                    };
                    p.selected = rows[next].index;
                    p.ensure_visible(&rows);
                }
                true
            }
            _ => {
                // Keep search input focused so typing, Space, Backspace, Delete, Left/Right,
                // Ctrl+A/C/X/V, and IME all edit Field::StatusPicker natively.
                self.focus = Some(Field::StatusPicker);
                false
            }
        }
    }

    pub(super) fn draw_status_picker(&mut self, r: &Renderer, width: f32) {
        let Some(p) = &self.status_picker else {
            return;
        };
        let query = self.fields[&Field::StatusPicker].s.clone();
        let doc = self.doc();
        let has_path = doc.path.is_some();
        let current_enc = doc.encoding;
        let lang_override = doc.language.as_deref();
        let detected_lang = doc.language_id();
        let rows = p.rows(&query, has_path, current_enc, lang_override, detected_lang);
        let kind = p.kind;
        let active = p.selected;
        let scroll = p.scroll.min(rows.len().saturating_sub(VISIBLE_ROWS));
        let placeholder = match kind {
            StatusKind::Encoding => "Select Action",
            StatusKind::EncodingReopen => "Select File Encoding to Reopen (type to search)",
            StatusKind::EncodingSave => "Select File Encoding to Save with (type to search)",
            StatusKind::Eol => "Select End of Line Sequence",
            StatusKind::Language => "Select Language Mode (type to search)",
        };
        let current = match kind {
            StatusKind::Eol => Some(usize::from(doc.model.buffer.eol == "\r\n")),
            _ => None,
        };
        let visible = rows.len().min(VISIBLE_ROWS);
        let w = 540f32.min(width - 40.);
        let x = (width - w) / 2.;
        let total_h = 41. + 25. * visible.max(1) as f32;
        let bounds = Rect::new(x, 4., w, total_h);
        if let Some(picker) = self.status_picker.as_mut() {
            picker.scroll = scroll;
            picker.bounds = bounds;
        }
        r.fill(
            Rect::new(bounds.x - 1., bounds.y - 1., bounds.w + 2., bounds.h + 2.),
            0x454545,
        );
        r.fill(bounds, 0x262626);
        self.zones
            .push((bounds, Action::Field(Field::StatusPicker)));
        self.field(
            r,
            Rect::new(x + 6., 9., w - 12., 27.),
            Field::StatusPicker,
            placeholder,
        );
        if rows.is_empty() {
            r.label(
                Rect::new(x + 12., 43., w - 24., 20.),
                "No matching results",
                0x8c8c8c,
                false,
            );
            return;
        }
        let scrollable = rows.len() > VISIBLE_ROWS;
        let btn_w = w - 10. - if scrollable { 8. } else { 0. };
        let mut y = 39.;
        for row in rows.iter().skip(scroll).take(VISIBLE_ROWS) {
            self.button(
                r,
                Rect::new(x + 5., y, btn_w, 24.),
                row.label,
                Action::StatusChoice(row.index),
                row.index == active,
            );
            let detail = if current == Some(row.index) {
                "Current"
            } else {
                row.detail
            };
            if !detail.is_empty() {
                let dw = r.measure_ui(detail).min(btn_w * 0.55);
                r.label(
                    Rect::new(x + 5. + btn_w - dw - 8., y + 3., dw + 4., 18.),
                    detail,
                    0x9a9a9a,
                    false,
                );
            }
            y += 25.;
        }
        if scrollable {
            let track_y = 39.;
            let track_h = VISIBLE_ROWS as f32 * 25. - 1.;
            let thumb_h = (track_h * VISIBLE_ROWS as f32 / rows.len() as f32).max(20.);
            let max_scroll = (rows.len() - VISIBLE_ROWS) as f32;
            let thumb_y = track_y + (track_h - thumb_h) * (scroll as f32 / max_scroll);
            r.fill(Rect::new(x + w - 8., track_y, 5., track_h), 0x1e1e1e);
            r.fill(Rect::new(x + w - 8., thumb_y, 5., thumb_h), 0x555555);
        }
    }
}
