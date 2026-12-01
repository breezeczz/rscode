use super::*;
use crate::editor::{
    commands::{
        indentation::{self, Action as EditAction},
        LineAction, Settings,
    },
    indentation::{pick_description, PickMode},
};
use winit::keyboard::{Key, NamedKey};
const ACTIONS: &[(Cmd, &str)] = &[
    (Cmd::IndentSize(PickMode::Spaces), "Indent Using Spaces"),
    (Cmd::IndentSize(PickMode::Tabs), "Indent Using Tabs"),
    (
        Cmd::IndentSize(PickMode::Display),
        "Change Tab Display Size",
    ),
    (Cmd::DetectIndent, "Detect Indentation from Content"),
    (
        Cmd::IndentEdit(EditAction::Convert(true)),
        "Convert Indentation to Spaces",
    ),
    (
        Cmd::IndentEdit(EditAction::Convert(false)),
        "Convert Indentation to Tabs",
    ),
    (Cmd::Line(LineAction::Trim), "Trim Trailing Whitespace"),
];
pub(super) struct Picker {
    doc: usize,
    identity: u64,
    mode: Option<PickMode>,
    selected: usize,
    query: String,
}
impl Picker {
    fn choices(&self) -> Vec<(usize, String)> {
        let query = self.query.to_lowercase();
        if self.mode.is_some() {
            (1..=8)
                .map(|n| (n - 1, n.to_string()))
                .filter(|(_, s)| s.contains(&query))
                .collect()
        } else {
            ACTIONS
                .iter()
                .enumerate()
                .filter(|(_, (_, s))| s.to_lowercase().contains(&query))
                .map(|(i, (_, s))| (i, (*s).to_owned()))
                .collect()
        }
    }
    fn filter(&mut self) {
        self.selected = self.choices().first().map_or(usize::MAX, |r| r.0);
    }
}
impl App {
    pub(super) fn type_pair_or_indent(&mut self, ch: &str) -> Result<bool, String> {
        let id = self.id();
        let view = self.view_settings(id);
        let auto = view.auto_indent;
        let d = self.docs[id].as_mut().unwrap();
        let ext = d.language_ext().to_owned();
        let settings = Settings::for_language(Some(&ext)).model_options(d.model.indentation);
        if matches!(ch, "}" | ")" | "]")
            && d.model.cursors.iter().all(|c| {
                self.tokens.cheap_line(
                    &d.model,
                    &ext,
                    d.model.buffer.position_at(c.range().end).line,
                )
            })
            && indentation::type_decrease(&mut d.model, ch, &settings, auto, |m, n| {
                self.tokens.indentation_tokens(m, &ext, n)
            })?
        {
            return Ok(true);
        }
        let v = &mut self.views[self.group];
        let input = crate::editor::commands::pairs::Input {
            language: crate::editor::commands::pairs::Language::native(&ext),
            config: &view.pair_settings,
            separators: &view.word_separators,
            owner: v.tabs.id,
        };
        let mut syntax = super::edit_pairs::PairSyntax {
            tokens: &mut self.tokens,
            brackets: &mut self.brackets,
            ext: &ext,
        };
        if let Some(events) = input.type_char(
            &mut d.model,
            &mut v.closed,
            u16::from(ch.as_bytes()[0]),
            &mut syntax,
            false,
        )? {
            for e in events {
                self.track_event(id, &e);
            }
            return Ok(true);
        }
        if !matches!(ch, "}" | ")" | "]") {
            return Ok(false);
        }
        indentation::electric(&mut d.model, ch, &settings, |m, p, opening| {
            let active = m.cursors[0].active;
            let pos = m.buffer.position_at(active);
            let probe = pos.column.saturating_sub(1).min(
                (m.buffer.line_end(pos.line) - m.buffer.line_start(pos.line)).saturating_sub(1),
            );
            if self
                .tokens
                .indentation_tokens(m, &ext, pos.line)
                .ignored
                .iter()
                .any(|r| r.contains(&probe))
            {
                return None;
            }
            use crate::editor::brackets::legacy::{Scanner, MAX_AST_LENGTH};
            if m.buffer.len() > MAX_AST_LENGTH {
                return Scanner::new(
                    &m.buffer,
                    |at, u| self.tokens.bracket_allowed(m, &ext, at, u),
                    Some(Instant::now() + std::time::Duration::from_millis(500)),
                )
                .matching_open(p, opening);
            }
            self.brackets
                .update(m, &ext, |model, first, i| {
                    self.tokens.scan_brackets(model, &ext, first, i)
                })
                .matching_open(p, opening)
        })
    }
    pub(super) fn indent_edit(&mut self, action: EditAction) {
        let id = self.id();
        let view = self.view_settings(id);
        let doc = self.docs[id].as_mut().unwrap();
        let ext = doc.language_ext().to_owned();
        let settings = Settings::for_language(Some(&ext)).model_options(doc.model.indentation);
        let version = doc.model.version;
        let result = indentation::execute(
            &mut doc.model,
            action,
            &settings,
            view.use_tab_stops,
            view.auto_indent,
            |m, n| self.tokens.indentation_tokens(m, &ext, n),
        );
        if let Err(e) = result {
            self.notice(e);
        } else if self.doc().model.version != version {
            self.changed();
        } else {
            self.reveal();
        }
    }
    pub(super) fn open_indent_picker(&mut self, mode: Option<PickMode>) {
        let m = &self.doc().model;
        self.indent_picker = Some(Picker {
            doc: self.id(),
            identity: m.identity,
            mode,
            selected: if mode.is_some() {
                m.indentation.initial_pick()
            } else {
                0
            },
            query: String::new(),
        });
        self.status_picker = None;
        self.focus = None;
        self.palette = false;
        self.menu = None;
    }
    pub(super) fn accept_indent_choice(&mut self, i: usize) {
        let Some(p) = self.indent_picker.take() else {
            return;
        };
        if self.id() != p.doc || self.doc().model.identity != p.identity {
            return;
        }
        if let Some(mode) = p.mode {
            if i < 8 {
                mode.apply(&mut self.model().indentation, i + 1);
                self.reveal();
            }
        } else if let Some(&(cmd, _)) = ACTIONS.get(i) {
            self.command(cmd);
        }
    }
    pub(super) fn indent_picker_key(&mut self, event: &winit::event::KeyEvent) -> bool {
        let Some(p) = &mut self.indent_picker else {
            return false;
        };
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.indent_picker = None,
            Key::Named(NamedKey::Enter) => {
                let i = p.selected;
                if i != usize::MAX {
                    self.accept_indent_choice(i);
                }
            }
            Key::Named(NamedKey::ArrowDown | NamedKey::ArrowUp) => {
                let choices = p.choices();
                if !choices.is_empty() {
                    let at = choices.iter().position(|r| r.0 == p.selected).unwrap_or(0);
                    let step = if event.logical_key == Key::Named(NamedKey::ArrowDown) {
                        1
                    } else {
                        choices.len() - 1
                    };
                    p.selected = choices[(at + step) % choices.len()].0;
                }
            }
            Key::Named(NamedKey::Backspace) => {
                p.query.pop();
                p.filter();
            }
            Key::Character(s) => {
                p.query.push_str(s);
                p.filter();
            }
            _ => {}
        }
        true
    }
    pub(super) fn draw_indent_picker(&mut self, r: &Renderer, width: f32) {
        let Some(p) = &self.indent_picker else {
            return;
        };
        let choices = p.choices();
        let current = self.doc().model.indentation.tab_size;
        let configured = self.view_settings(self.id()).indentation.tab_size;
        let mode = p.mode;
        let active = p.selected;
        let title = if !p.query.is_empty() {
            p.query.as_str()
        } else if mode.is_some() {
            "Select Tab Size for Current File"
        } else {
            "Select Action"
        };
        let w = 500f32.min(width - 40.);
        let x = (width - w) / 2.;
        let section_count = if mode.is_none() {
            usize::from(choices.iter().any(|r| r.0 < 3))
                + usize::from(choices.iter().any(|r| r.0 >= 3))
        } else {
            0
        };
        r.fill(
            Rect::new(
                x,
                4.,
                w,
                41. + 25. * choices.len() as f32 + 18. * section_count as f32,
            ),
            0x262626,
        );
        r.fill(Rect::new(x + 6., 9., w - 12., 27.), 0x3c3c3c);
        r.label(
            Rect::new(x + 12., 13., w - 24., 20.),
            title,
            0xcccccc,
            false,
        );
        let mut y = 39.;
        let mut last_section = None;
        for (i, label) in choices {
            let section = if i < 3 { "change view" } else { "convert file" };
            if mode.is_none() && last_section != Some(section) {
                r.label(
                    Rect::new(x + 11., y, w - 22., 17.),
                    section,
                    0xaaaaaa,
                    false,
                );
                y += 18.;
                last_section = Some(section);
            }
            let desc = if mode.is_some() {
                pick_description(i + 1, current, configured)
            } else {
                ""
            };
            self.button(
                r,
                Rect::new(x + 5., y, w - 10., 24.),
                &label,
                Action::IndentChoice(i),
                i == active,
            );
            if !desc.is_empty() {
                r.label(
                    Rect::new(x + 35., y + 3., w - 45., 18.),
                    desc,
                    0xa0a0a0,
                    false,
                );
            }
            y += 25.;
        }
    }
}
