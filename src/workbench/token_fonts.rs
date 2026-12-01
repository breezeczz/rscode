// TokenizationFontDecorationProvider: UTF-16 font annotations from the TextMate scope stack.
use super::*;
use crate::editor::{
    core::Range,
    decoration_store::{DecorationId, Delta, Options},
    token_theme::{Style, TokenTheme},
};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc, Arc,
};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct FontRun {
    pub start: usize,
    pub end: usize,
    pub style: Arc<Style>,
}
fn same_font(a: &Style, b: &Style) -> bool {
    a.family == b.family && a.size == b.size && a.height == b.height
}
pub(super) fn annotations(
    tokens: &mut syntax::Tokens,
    model: &TextModel,
    ext: &str,
    keep: impl Fn() -> bool,
) -> Option<Vec<FontRun>> {
    let mut result: Vec<FontRun> = vec![];
    for n in 1..=model.buffer.line_count() {
        if !keep() {
            return None;
        }
        let line = model.buffer.line_start(n);
        for span in tokens.get(model, ext, n) {
            if !span.font.typography() {
                continue;
            }
            let start = line + span.start;
            let end = line + span.end;
            if let Some(last) = result
                .last_mut()
                .filter(|r| r.end == start && same_font(&r.style, &span.font))
            {
                last.end = end;
            } else {
                result.push(FontRun {
                    start,
                    end,
                    style: span.font.clone(),
                });
            }
        }
    }
    Some(result)
}
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Key {
    model: u64,
    version: u64,
    theme: u64,
    ext: String,
}
struct Work {
    key: Key,
    model: TextModel,
    theme: Arc<TokenTheme>,
    sequence: u64,
}
#[derive(Default)]
struct DocumentFonts {
    pending: bool,
    key: Option<Key>,
    ids: Vec<DecorationId>,
    worker: Option<mpsc::Sender<Work>>,
    sequence: Arc<AtomicU64>,
}
impl Drop for DocumentFonts {
    fn drop(&mut self) {
        self.sequence.fetch_add(1, Ordering::Relaxed);
    }
}
#[derive(Default)]
pub(super) struct Fonts {
    docs: HashMap<u64, DocumentFonts>,
}
impl Fonts {
    pub fn pending(&self, id: u64) -> bool {
        self.docs.get(&id).is_some_and(|d| d.pending)
    }
    pub(super) fn forget(&mut self, id: u64) {
        self.docs.remove(&id);
    }
}
fn install(m: &mut TextModel, old: &mut Vec<DecorationId>, runs: Vec<FontRun>) {
    let mut opts = HashMap::new();
    let entries=runs.into_iter().map(|r|{
        let s=&r.style;
        let options=opts.entry((s.family.clone(),s.size.map(f64::to_bits),s.height.map(f64::to_bits))).or_insert_with(||{
            let family=s.family.as_deref().unwrap_or("").trim().to_lowercase();
            let class=format!("font-decoration-{}-{}",if family.is_empty(){"default"}else{family.as_str()},s.size.unwrap_or(0.)).chars().map(|c|if c.is_ascii_alphanumeric()||matches!(c,'_'|'-'){c}else{'-'}).collect::<String>();
            Arc::new(Options::new(serde_json::json!({"description":"FontOptionDecoration","inlineClassName":class,"fontFamily":s.family.as_deref(),"fontSize":s.size.map(|n|format!("{n}em")),"lineHeight":s.height})))
        });
        Delta{range:Range::new(m.buffer.position_at(r.start),m.buffer.position_at(r.end)),options:options.clone()}
    }).collect::<Vec<_>>();
    *old = m.decorations.delta(&m.buffer, 0, old, &entries, false);
}
impl App {
    pub(super) fn sync_token_fonts(&mut self, g: usize) {
        let id = self.views[g].doc;
        let d = self.docs[id].as_mut().unwrap();
        let lang = d.language_id();
        if d.model.large
            || !self.tokens.has_fonts()
            || rscode::languages::by_id(lang).is_none_or(|l| l.grammar.is_none())
        {
            if let Some(mut state) = self.fonts.docs.remove(&d.model.identity) {
                install(&mut d.model, &mut state.ids, vec![]);
            }
            return;
        }
        let key = Key {
            model: d.model.identity,
            version: d.model.version,
            theme: self.tokens.theme_version,
            ext: lang.into(),
        };
        let state = self.fonts.docs.entry(key.model).or_default();
        if state.key.as_ref() == Some(&key) {
            return;
        }
        state.key = Some(key.clone());
        let sequence = state.sequence.fetch_add(1, Ordering::Relaxed) + 1;
        state.pending = d.model.buffer.len() >= 100_000;
        if !state.pending {
            let runs = annotations(&mut self.tokens, &d.model, lang, || true).unwrap();
            install(&mut d.model, &mut state.ids, runs);
            return;
        }
        let tx = state.worker.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<Work>();
            let latest = state.sequence.clone();
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                let mut tokens = syntax::Tokens::default();
                let mut theme_rev = None;
                while let Ok(mut work) = rx.recv() {
                    for newer in rx.try_iter() {
                        work = newer;
                    }
                    if theme_rev != Some(work.key.theme) {
                        tokens.use_theme(work.theme);
                        theme_rev = Some(work.key.theme);
                    }
                    if let Some(runs) = annotations(&mut tokens, &work.model, &work.key.ext, || {
                        latest.load(Ordering::Relaxed) == work.sequence
                    }) {
                        if proxy
                            .send_event(Job::TokenFonts(id, work.key, runs))
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            });
            tx
        });
        let _ = tx.send(Work {
            key,
            model: d.model.tokenization_snapshot(),
            theme: self.tokens.theme().unwrap(),
            sequence,
        });
    }
    pub(super) fn receive_fonts(&mut self, id: usize, key: Key, runs: Vec<FontRun>) {
        let Some(d) = self.docs.get_mut(id).and_then(Option::as_mut) else {
            return;
        };
        if d.model.identity != key.model
            || d.model.version != key.version
            || self.tokens.theme_version != key.theme
        {
            return;
        }
        if let Some(state) = self
            .fonts
            .docs
            .get_mut(&key.model)
            .filter(|s| s.key.as_ref() == Some(&key))
        {
            install(&mut d.model, &mut state.ids, runs);
            state.pending = false;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_rust_and_json_font_annotations() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/token-fonts.json")).unwrap();
        for c in data["grammars"].as_array().unwrap() {
            let lines: Vec<String> = serde_json::from_value(c["lines"].clone()).unwrap();
            let model = TextModel::new(&lines.join("\n"));
            let mut tokens = syntax::Tokens::default();
            tokens.configure_rules(c["rules"].as_array().unwrap());
            let runs = annotations(
                &mut tokens,
                &model,
                if c["lang"] == "rust" { "rs" } else { "json" },
                || true,
            )
            .unwrap();
            let mut rows = vec![vec![]; lines.len()];
            for run in runs {
                let line = model.buffer.position_at(run.start).line;
                let start = model.buffer.line_start(line);
                rows[line - 1].push(serde_json::json!([
                    run.start - start,
                    run.end - start,
                    run.style.family.as_deref(),
                    run.style.size,
                    run.style.height
                ]));
            }
            assert_eq!(serde_json::json!(rows), c["rows"], "{}", c["lang"]);
        }
    }
}
