use super::*;
use crate::editor::commands::{
    delete,
    pairs::{self, EditStrategy, Language, Strategy},
    word::PairDeletion,
};
pub(super) struct PairSyntax<'a> {
    pub tokens: &'a mut syntax::Tokens,
    pub brackets: &'a mut crate::editor::brackets::Controller,
    pub ext: &'a str,
}
impl pairs::Syntax for PairSyntax<'_> {
    fn cheap(&self, m: &TextModel, line: usize) -> bool {
        self.tokens.cheap_line(m, self.ext, line)
    }
    fn token(&mut self, m: &TextModel, at: usize, neutral: Option<u16>) -> u8 {
        self.tokens.pair_token(m, self.ext, at, neutral)
    }
    fn unmatched(&mut self, m: &TextModel, at: usize, open: &[u16]) -> bool {
        let [u] = open else {
            return false;
        };
        if m.buffer.len() > crate::editor::brackets::legacy::MAX_AST_LENGTH {
            return false;
        }
        self.brackets
            .update(m, self.ext, |m, n, i| {
                self.tokens.scan_brackets(m, self.ext, n, i)
            })
            .unmatched_after(at, *u)
    }
}
impl App {
    pub(super) fn commit_text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        if self.focus.is_some()
            || self.indent_picker.is_some()
            || self.status_picker.is_some()
            || self.palette
        {
            self.put(s, false);
            return;
        }
        if s.len() != 1 || !self.pair_trigger(s.as_bytes()[0]) {
            self.put(s, true);
            return;
        }
        let id = self.id();
        let view = self.view_settings(id);
        let before = pairs::Composition::capture(&self.doc().model);
        let d = self.docs[id].as_mut().unwrap();
        if let Err(e) = d.model.insert(s, true) {
            self.notice(e);
            return;
        }
        let inserted = d.model.last_event.as_ref().unwrap().clone();
        let ext = d.language_ext().to_owned();
        let v = &mut self.views[self.group];
        let input = pairs::Input {
            language: Language::native(&ext),
            config: &view.pair_settings,
            owner: v.tabs.id,
            separators: &view.word_separators,
        };
        let mut syntax = PairSyntax {
            tokens: &mut self.tokens,
            brackets: &mut self.brackets,
            ext: &ext,
        };
        match input.composition_end(&mut d.model, &mut v.closed, before, &mut syntax) {
            Ok(true) => self.track_event(id, &inserted),
            Err(e) => self.notice(e),
            _ => {}
        }
        self.changed();
    }
    fn pair_language(&self) -> &'static Language {
        Language::native(self.doc().language_ext())
    }
    pub(super) fn pair_trigger(&self, ch: u8) -> bool {
        matches!(ch, b'}' | b']' | b')') || self.pair_language().accepts(u16::from(ch))
    }
    pub(super) fn validate_closed_pairs(&mut self) {
        let Some(v) = self.views.get_mut(self.group) else {
            return;
        };
        let Some(d) = self.docs.get_mut(v.doc).and_then(Option::as_mut) else {
            return;
        };
        if !v.closed.is_empty() {
            let cursors = d.model.cursors.clone();
            v.closed.validate(&mut d.model, &cursors);
        }
    }
    pub(super) fn delete_character(&mut self, right: bool) {
        let id = self.id();
        let opts = self.view_settings(id);
        let p = &opts.pair_settings;
        let options = delete::Options {
            use_tab_stops: opts.use_tab_stops,
            sticky_tab_stops: opts.sticky_tab_stops,
            trim_whitespace: opts.trim_whitespace_on_delete,
            auto_delete: p.delete,
            close_brackets: p.brackets != Strategy::Never,
            close_quotes: p.quotes != Strategy::Never,
        };
        self.validate_closed_pairs();
        let lang = self.pair_language();
        let closed = self.views[self.group].closed.ranges(&self.doc().model);
        if let Err(e) = delete::run(self.model(), right, &options, &lang.pairs, &closed) {
            self.notice(e);
        } else {
            self.changed();
        }
    }
    pub(super) fn word_pair_deletion(&self, config: &pairs::Settings) -> PairDeletion {
        PairDeletion {
            mode: match config.delete {
                EditStrategy::Never => "never",
                EditStrategy::Auto => "auto",
                EditStrategy::Always => "always",
            }
            .into(),
            quotes: if config.quotes == Strategy::Never {
                "never"
            } else {
                "enabled"
            }
            .into(),
            brackets: if config.brackets == Strategy::Never {
                "never"
            } else {
                "enabled"
            }
            .into(),
            pairs: self
                .pair_language()
                .pairs
                .iter()
                .map(|p| {
                    (
                        String::from_utf16_lossy(&p.open),
                        String::from_utf16_lossy(&p.close),
                    )
                })
                .collect(),
            closed: self.views[self.group]
                .closed
                .ranges(&self.doc().model)
                .iter()
                .map(|r| r.start)
                .collect(),
        }
    }
}
