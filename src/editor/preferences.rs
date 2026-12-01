// Editable boolean and enum entries in a settings JSON document, including language overrides.
// preferencesRenderers.ts: EditSettingRenderer.getSettingsAtLineNumber / getActions.
use super::decoration_store::{Delta, Options};
use super::{piece_tree::PieceTree, view_settings::clean_jsonc};
use std::{
    ops::Range,
    sync::{Arc, LazyLock},
};
static ICON: LazyLock<Arc<Options>> = LazyLock::new(|| {
    Arc::new(Options::new(serde_json::json!({
        "description":"edit-preference-widget-decoration","glyphMarginClassName":"codicon codicon-settings-edit",
        "glyphMarginHoverMessage":{"value":"Edit"},"stickiness":1
    })))
});

pub fn edit_icon(line: usize) -> Delta {
    let p = super::core::Position::new(line, 1);
    Delta {
        range: super::core::Range::new(p, p),
        options: ICON.clone(),
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preference {
    pub key: String,
    pub key_line: usize,
    pub value_line: usize,
    pub last_line: usize,
    pub value: Range<usize>,
}
impl Preference {
    pub fn choices(&self) -> &'static [&'static str] {
        choices(&self.key)
    }
    pub fn replacement(&self, choice: usize) -> Option<String> {
        let value = *self.choices().get(choice)?;
        Some(if self.choices() == BOOL {
            value.to_owned()
        } else {
            serde_json::to_string(value).unwrap()
        })
    }
}
const BOOL: &[&str] = &["true", "false"];
fn choices(key: &str) -> &'static [&'static str] {
    match key {
        "editor.glyphMargin"
        | "editor.foldingHighlight"
        | "editor.wordWrapIndicator"
        | "editor.renderControlCharacters"
        | "editor.wrapOnEscapedLineFeeds"
        | "editor.smartSelect.selectSubwords"
        | "editor.smartSelect.selectLeadingAndTrailingWhitespace" => BOOL,
        "editor.wrappingStrategy" => &["simple", "advanced"],
        "editor.fullwidthCharacterWidth" => &["font", "twoCells"],
        "editor.accessibilitySupport" => &["auto", "on", "off"],
        "editor.wrappingIndent" => &["none", "same", "indent", "deepIndent"],
        "editor.folding"
        | "editor.foldingImportsByDefault"
        | "editor.unfoldOnClickAfterEndOfLine" => BOOL,
        "editor.foldingStrategy" => &["auto", "indentation"],
        "editor.trimWhitespaceOnDelete"
        | "editor.autoIndentOnPaste"
        | "editor.autoIndentOnPasteWithinString"
        | "editor.insertSpaces"
        | "editor.detectIndentation"
        | "editor.useTabStops"
        | "editor.stickyTabStops" => BOOL,
        "editor.autoClosingDelete" | "editor.autoClosingOvertype" => &["always", "auto", "never"],
        "editor.autoClosingBrackets"
        | "editor.autoClosingQuotes"
        | "editor.autoClosingComments" => {
            &["always", "languageDefined", "beforeWhitespace", "never"]
        }
        "editor.autoSurround" => &["languageDefined", "quotes", "brackets", "never"],
        "editor.autoIndent" => &["none", "keep", "brackets", "advanced", "full"],
        "editor.wordBreak" => &["normal", "keepAll"],
        "editor.lineNumbers" => &["off", "on", "relative", "interval"],
        "editor.showFoldingControls" => &["always", "never", "mouseover"],
        "editor.wordWrap" => &["off", "on", "wordWrapColumn", "bounded"],
        _ => &[],
    }
}
fn skip(bytes: &[u8], mut i: usize) -> usize {
    while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1
    }
    i
}
fn next_value<T: serde::de::DeserializeOwned>(bytes: &[u8], at: usize) -> Option<(T, usize)> {
    let mut stream = serde_json::Deserializer::from_slice(bytes.get(at..)?).into_iter::<T>();
    let v = stream.next()?.ok()?;
    Some((v, at + stream.byte_offset()))
}
fn entries(bytes: &[u8], at: usize, root: bool, found: &mut Vec<(String, usize, Range<usize>)>) {
    if bytes.get(at) != Some(&b'{') {
        return;
    }
    let mut i = skip(bytes, at + 1);
    while let Some((key, after_key)) = next_value::<String>(bytes, i) {
        let colon = skip(bytes, after_key);
        if bytes.get(colon) != Some(&b':') {
            return;
        }
        let start = skip(bytes, colon + 1);
        let Some((_, end)) = next_value::<serde::de::IgnoredAny>(bytes, start) else {
            return;
        };
        if !choices(&key).is_empty() {
            found.push((key, i, start..end));
        } else if root && key.starts_with('[') && key.ends_with(']') {
            entries(bytes, start, false, found);
        }
        i = skip(bytes, end);
        if bytes.get(i) != Some(&b',') {
            break;
        }
        i = skip(bytes, i + 1);
    }
}
pub fn preferences(buffer: &PieceTree) -> Vec<Preference> {
    let s = buffer.text();
    let clean = clean_jsonc(&s);
    let mut found = vec![];
    entries(&clean, skip(&clean, 0), true, &mut found);
    let mut last = 0;
    let mut units = 0;
    let mut offset = |byte| {
        units += s[last..byte].encode_utf16().count();
        last = byte;
        units
    };
    found
        .into_iter()
        .map(|(key, at, r)| {
            let key_line = buffer.position_at(offset(at)).line;
            let value = offset(r.start)..offset(r.end);
            Preference {
                key,
                key_line,
                value_line: buffer.position_at(value.start).line,
                last_line: buffer.position_at(value.end).line,
                value,
            }
        })
        .collect()
}
