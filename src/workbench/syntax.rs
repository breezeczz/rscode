use crate::editor::model::TextModel;
use crate::editor::token_theme::{Style, TokenTheme};
use irosashi::{
    Highlighter, HighlighterBuilder, ScopeListId, Session, StateStack, TokenizeOptions,
};
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};
#[derive(Clone)]
pub struct Span {
    pub font: Arc<Style>,
    pub start: usize,
    pub end: usize,
    pub color: u32,
    standard_type: u8,
}
struct Line {
    state: StateStack,
    spans: Vec<Span>,
    ignored_brackets: Vec<std::ops::Range<usize>>,
}
struct DocumentTokens {
    session: Session,
    styles: HashMap<ScopeListId, (Arc<Style>, u8)>,
    lines: Vec<Line>,
    version: u64,
    lang: String,
}
impl DocumentTokens {
    fn valid_lines(&self, m: &TextModel) -> usize {
        if self.version == m.version {
            return self.lines.len();
        }
        m.last_event
            .as_ref()
            .filter(|_| self.version + 1 == m.version)
            .and_then(|e| e.changes.iter().map(|c| c.range.start.line - 1).min())
            .unwrap_or(0)
            .min(self.lines.len())
    }
}
#[derive(Default)]
pub struct Tokens {
    docs: HashMap<u64, DocumentTokens>,
    custom: Vec<serde_json::Value>,
    theme: Option<Arc<TokenTheme>>,
    pub theme_version: u64,
}
fn engine() -> Option<&'static Highlighter> {
    static ENGINE: OnceLock<Option<Highlighter>> = OnceLock::new();
    ENGINE
        .get_or_init(|| {
            let mut builder = HighlighterBuilder::without_bundled_assets();
            for (name, bytes) in rscode::languages::grammars().ok()? {
                builder = builder.grammar(&name, bytes).ok()?;
            }
            builder
                .theme(
                    "2026-dark",
                    include_bytes!("../../assets/2026-dark.json").as_slice(),
                )
                .ok()?
                .build()
                .ok()
        })
        .as_ref()
}
fn grammar_for(lang: &str) -> Option<&'static str> {
    rscode::languages::by_id(lang).and_then(|l| l.grammar.as_deref())
}
// StandardTokenType uses the innermost scope with a standard token-type match.
fn standard_scope(scopes: &[String]) -> u8 {
    static TYPE: OnceLock<regress::Regex> = OnceLock::new();
    let pattern = TYPE
        .get_or_init(|| regress::Regex::new(r"\b(comment|string|regex|meta\.embedded)\b").unwrap());
    scopes
        .iter()
        .rev()
        .find_map(|s| pattern.find(s).map(|m| &s[m.range()]))
        .map_or(0, |kind| match kind {
            "comment" => 1,
            "string" => 2,
            "regex" => 3,
            _ => 0,
        })
}
impl Tokens {
    pub fn configure(&mut self, custom: Vec<serde_json::Value>) {
        if self.theme.is_some() && self.custom == custom {
            return;
        }
        let raw: serde_json::Value =
            serde_json::from_str(include_str!("../../assets/2026-dark.json")).unwrap();
        let mut rules = vec![
            serde_json::json!({"settings":{"foreground":raw["colors"]["editor.foreground"],"background":raw["colors"]["editor.background"]}}),
        ];
        rules.extend(raw["tokenColors"].as_array().unwrap().iter().cloned());
        rules.extend(custom.iter().cloned());
        self.configure_rules(&rules);
        self.custom = custom;
    }
    pub(super) fn configure_rules(&mut self, rules: &[serde_json::Value]) {
        self.theme = Some(Arc::new(TokenTheme::parse(rules)));
        self.theme_version += 1;
        self.docs.clear();
    }
    pub fn has_fonts(&self) -> bool {
        self.theme.as_ref().is_some_and(|t| t.has_font_rules)
    }
    pub fn theme(&self) -> Option<Arc<TokenTheme>> {
        self.theme.clone()
    }
    pub fn use_theme(&mut self, t: Arc<TokenTheme>) {
        self.theme = Some(t);
        self.docs.clear();
    }

    pub fn cheap_line(&self, m: &TextModel, ext: &str, line: usize) -> bool {
        let Some(lang) = grammar_for(ext) else {
            return true;
        };
        if m.large {
            return true;
        }
        let first_invalid = self
            .docs
            .get(&m.identity)
            .filter(|d| d.lang == lang)
            .map_or(1, |d| d.valid_lines(m) + 1);
        line < first_invalid
            || line == first_invalid && m.buffer.line_end(line) - m.buffer.line_start(line) < 2048
    }

    pub(super) fn pair_token(
        &mut self,
        m: &TextModel,
        ext: &str,
        at: usize,
        neutral: Option<u16>,
    ) -> u8 {
        if grammar_for(ext).is_none() || m.large {
            return 0;
        }
        let p = m.buffer.position_at(at);
        self.get(m, ext, p.line);
        let Some(d) = self.docs.get_mut(&m.identity) else {
            return 0;
        };
        if let Some(u) = neutral {
            let a = m.buffer.line_start(p.line);
            let z = m.buffer.line_end(p.line);
            if z - a >= 20000 {
                return 0;
            }
            let mut units = m.buffer.slice(a..z);
            units.insert(p.column - 1, u);
            let s = String::from_utf16_lossy(&units);
            let byte = String::from_utf16_lossy(&units[..p.column - 1]).len();
            let state = if p.line == 1 {
                d.session.initial_state()
            } else {
                d.lines[p.line - 2].state.clone()
            };
            let result =
                d.session
                    .tokenize_line(&s, &state, p.line == 1, TokenizeOptions::default());
            return result
                .tokens
                .iter()
                .find(|t| t.start <= byte && byte < t.end)
                .map_or(0, |t| standard_scope(&d.session.scopes_vec(t.scopes)));
        }
        let at = p.column.saturating_sub(2);
        d.lines[p.line - 1]
            .spans
            .iter()
            .find(|s| s.start <= at && at < s.end)
            .map_or(0, |s| s.standard_type)
    }
    pub fn indentation_tokens(
        &mut self,
        m: &TextModel,
        ext: &str,
        n: usize,
    ) -> crate::editor::commands::indentation::Tokens {
        if grammar_for(ext).is_none() {
            return Default::default();
        }
        self.get(m, ext, n);
        self.docs
            .get(&m.identity)
            .filter(|d| d.version == m.version)
            .and_then(|d| d.lines.get(n - 1))
            .map_or_else(Default::default, |l| {
                crate::editor::commands::indentation::Tokens {
                    ignored: l
                        .spans
                        .iter()
                        .filter(|s| s.standard_type != 0)
                        .map(|s| s.start..s.end)
                        .collect(),
                    strings: l
                        .spans
                        .iter()
                        .filter(|s| s.standard_type == 2)
                        .map(|s| s.start..s.end)
                        .collect(),
                }
            })
    }
    pub fn bracket_allowed(&mut self, m: &TextModel, ext: &str, offset: usize, unit: u16) -> bool {
        let canonical = rscode::languages::canonical_id(ext);
        if matches!(canonical, "json" | "jsonc" | "jsonl") && matches!(unit, 40 | 41) {
            return false;
        }
        if grammar_for(ext).is_none() || m.large {
            return true;
        }
        let pos = m.buffer.position_at(offset);
        self.get(m, ext, pos.line);
        self.docs
            .get(&m.identity)
            .and_then(|d| d.lines.get(pos.line - 1))
            .is_none_or(|l| {
                let at = pos.column - 1;
                let i = l.ignored_brackets.partition_point(|r| r.end <= at);
                l.ignored_brackets.get(i).is_none_or(|r| !r.contains(&at))
            })
    }
    pub fn scan_brackets(
        &mut self,
        model: &TextModel,
        ext: &str,
        first: usize,
        index: &mut crate::editor::brackets::BracketPairs,
    ) {
        self.scan_brackets_while(model, ext, first, index, || true);
    }
    pub fn scan_brackets_while(
        &mut self,
        model: &TextModel,
        ext: &str,
        first: usize,
        index: &mut crate::editor::brackets::BracketPairs,
        keep: impl Fn() -> bool,
    ) {
        let b = &model.buffer;
        let canonical = rscode::languages::canonical_id(ext);
        let json = matches!(canonical, "json" | "jsonc" | "jsonl");
        let grammar = grammar_for(ext);
        if grammar.is_some() && !model.large {
            for line in (1..=b.line_count()).step_by(128) {
                if !keep() {
                    return;
                }
                self.get(model, ext, (line + 127).min(b.line_count()));
            }
        }
        let lines = self
            .docs
            .get(&model.identity)
            .filter(|d| d.version == model.version && grammar == Some(d.lang.as_str()));
        let mut line = first;
        b.visit_lines(b.line_start(first)..b.len(), |offset, units| {
            if !keep() {
                return false;
            }
            let mut ignored = lines
                .and_then(|d| d.lines.get(line - 1))
                .map_or(&[][..], |l| l.ignored_brackets.as_slice());
            for (i, &unit) in units.iter().enumerate() {
                if !matches!(unit, 40 | 41 | 91 | 93 | 123 | 125)
                    || (json && matches!(unit, 40 | 41))
                {
                    continue;
                }
                while ignored.first().is_some_and(|r| r.end <= i) {
                    ignored = &ignored[1..]
                }
                if !ignored.first().is_some_and(|r| r.contains(&i)) {
                    index.token(offset + i, unit);
                }
            }
            line += 1;
            true
        });
    }
    pub fn cached_lines(&self, id: u64) -> usize {
        self.docs.get(&id).map_or(0, |d| d.lines.len())
    }
    pub fn cached(&self, id: u64, version: u64, line: usize) -> &[Span] {
        self.docs
            .get(&id)
            .filter(|d| d.version == version)
            .and_then(|d| d.lines.get(line - 1))
            .map_or(&[], |l| &l.spans)
    }
    pub fn ignored_brackets(
        &self,
        id: u64,
        version: u64,
        line: usize,
    ) -> &[std::ops::Range<usize>] {
        self.docs
            .get(&id)
            .filter(|d| d.version == version)
            .and_then(|d| d.lines.get(line - 1))
            .map_or(&[], |l| &l.ignored_brackets)
    }
    pub fn forget_documents(&mut self) {
        self.docs.clear();
    }
    pub fn forget(&mut self, id: u64) {
        self.docs.remove(&id);
    }
    pub fn get(&mut self, model: &TextModel, ext: &str, line: usize) -> &[Span] {
        if model.large {
            return &[];
        }
        let Some(lang) = grammar_for(ext) else {
            return &[];
        };
        if self
            .docs
            .get(&model.identity)
            .is_none_or(|d| d.lang != lang)
        {
            let Some(engine) = engine() else { return &[] };
            let Ok(session) = engine.session(lang) else {
                return &[];
            };
            if self.theme.is_none() {
                self.configure(vec![]);
            }
            self.docs.insert(
                model.identity,
                DocumentTokens {
                    session,
                    styles: HashMap::new(),
                    lines: vec![],
                    version: model.version,
                    lang: lang.into(),
                },
            );
        }
        let d = self.docs.get_mut(&model.identity).unwrap();
        if d.version != model.version {
            let keep = d.valid_lines(model);
            d.lines.truncate(keep);
            d.version = model.version;
        }
        while d.lines.len() < line {
            let n = d.lines.len() + 1;
            let b = &model.buffer;
            let start = b.line_start(n);
            let end = b.line_end(n);
            let state = d
                .lines
                .last()
                .map(|l| l.state.clone())
                .unwrap_or_else(|| d.session.initial_state());
            if end - start > 20000 {
                d.lines.push(Line {
                    state,
                    spans: vec![],
                    ignored_brackets: vec![],
                });
                continue;
            }
            let s = String::from_utf16_lossy(&b.slice(start..end));
            let result = d
                .session
                .tokenize_line(&s, &state, n == 1, TokenizeOptions::default());
            let mut spans = vec![];
            let mut ignored_brackets = vec![];
            let mut at = 0;
            let mut units = 0;
            for t in result.tokens {
                if t.start < t.end && t.end <= s.len() && t.start >= at {
                    units += s[at..t.start].encode_utf16().count();
                    let a = units;
                    units += s[t.start..t.end].encode_utf16().count();
                    at = t.end;
                    let has_bracket = s[t.start..t.end]
                        .bytes()
                        .any(|c| matches!(c, b'(' | b')' | b'[' | b']' | b'{' | b'}'));
                    let (style, kind) = d.styles.entry(t.scopes).or_insert_with(|| {
                        let scopes = d.session.scopes_vec(t.scopes);
                        (
                            Arc::new(self.theme.as_ref().unwrap().resolved(&scopes)),
                            standard_scope(&scopes),
                        )
                    });
                    if *kind != 0 && has_bracket {
                        ignored_brackets.push(a..units);
                    }
                    spans.push(Span {
                        start: a,
                        end: units,
                        color: style.foreground.unwrap_or(0xbbbebfff) >> 8,
                        font: style.clone(),
                        standard_type: *kind,
                    });
                }
            }
            d.lines.push(Line {
                state: result.state,
                spans,
                ignored_brackets,
            });
        }
        &d.lines[line - 1].spans
    }
}
