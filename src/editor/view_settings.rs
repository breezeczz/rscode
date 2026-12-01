// Local subset of editorOptions.ts and configurationModels.ts used by the native text view.
use super::{folding::decoration::Controls, margin::LayoutOptions};
use serde_json::Value;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Numbers {
    Off,
    #[default]
    On,
    Relative,
    Interval,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wrap {
    #[default]
    Off,
    On,
    Column,
    Bounded,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ViewSettings {
    pub font: super::font::BaseFont,
    pub line_height: f64,
    pub row_height: i64,
    pub padding_top: i64,
    pub padding_bottom: i64,
    pub scroll_beyond: bool,
    pub allow_variable_fonts: bool,
    pub glyph: bool,
    pub numbers: Numbers,
    pub min_digits: usize,
    pub decoration_width: f32,
    pub controls: Controls,
    pub fold_highlight: bool,
    pub folding: super::folding::Settings,
    pub indentation: super::indentation::Config,
    pub use_tab_stops: bool,
    pub trim_whitespace_on_delete: bool,
    pub pair_settings: super::commands::pairs::Settings,
    pub word_separators: String,
    pub auto_indent: u8,
    pub auto_indent_on_paste: bool,
    pub paste_within_string: bool,
    pub sticky_tab_stops: bool,
    pub wrap_indicator: bool,
    pub wrap: Wrap,
    pub smart_select: super::smart_select::Options,
    pub render_controls: bool,
    pub advanced_wrap: bool,
    pub accessibility: Option<bool>,
    pub two_cell: bool,
    pub wrap_rules: super::wrapping::LineBreakRules,
    pub wrap_column: usize,
    pub render_line_highlight: u8,
    pub indent_guides: bool,
    pub occurrences_highlight: bool,
    pub bracket_pair_colorization: bool,
    pub render_whitespace: u8,
}
impl Default for ViewSettings {
    fn default() -> Self {
        Self {
            font: Default::default(),
            line_height: 0.,
            row_height: 19,
            padding_top: 0,
            padding_bottom: 0,
            scroll_beyond: true,
            allow_variable_fonts: true,
            glyph: true,
            numbers: Numbers::On,
            min_digits: 5,
            decoration_width: 10.,
            controls: Controls::Mouseover,
            fold_highlight: true,
            folding: Default::default(),
            indentation: Default::default(),
            use_tab_stops: true,
            trim_whitespace_on_delete: false,
            pair_settings: Default::default(),
            word_separators: super::commands::word::DEFAULT_SEPARATORS.into(),
            auto_indent: 4,
            auto_indent_on_paste: false,
            paste_within_string: true,
            sticky_tab_stops: false,
            wrap_indicator: false,
            wrap: Wrap::Off,
            render_controls: true,
            advanced_wrap: false,
            accessibility: None,
            two_cell: false,
            wrap_rules: Default::default(),
            smart_select: Default::default(),
            wrap_column: 80,
            render_line_highlight: 2,
            indent_guides: true,
            occurrences_highlight: true,
            bracket_pair_colorization: true,
            render_whitespace: 1,
        }
    }
}
fn boolean(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.),
        Value::String(s) => !s.is_empty() && s != "false",
        _ => true,
    }
}
fn clamped(v: &Value, default: i64, min: i64, max: i64) -> i64 {
    let value = if let Some(s) = v.as_str() {
        let s = s.trim_start();
        let n = usize::from(s.starts_with(['-', '+']));
        let digits = s[n..].bytes().take_while(u8::is_ascii_digit).count();
        s[..n + digits].parse::<f64>().ok()
    } else {
        v.as_f64()
    };
    value.map_or(default, |x| x.clamp(min as f64, max as f64) as i64)
}
impl ViewSettings {
    pub fn with_screen_reader(mut self, detected: bool) -> Self {
        if self.accessibility.unwrap_or(detected) {
            self.advanced_wrap = true;
            self.wrap_rules.indent = 0;
        }
        self
    }
    pub fn zoomed(mut self, level: i8) -> Self {
        let scale = 1. + f64::from(level.clamp(-5, 20)) * 0.1;
        self.row_height = (self.base_height(self.font.size as f64) as f64 * scale) as i64;
        self.font.size = (f64::from(self.font.size) * scale) as f32;
        self
    }
    pub fn layout(&self, digit: f32, half: f32, height: f32) -> LayoutOptions {
        LayoutOptions {
            glyph: self.glyph,
            numbers: self.numbers != Numbers::Off,
            min_digits: self.min_digits,
            digit_width: digit,
            line_height: height,
            base_decoration_width: if self.decoration_width < 0. {
                (-self.decoration_width * half).clamp(0., 1000.).trunc()
            } else {
                self.decoration_width
            },
            folding_controls: self.folding.enabled && self.controls != Controls::Never,
        }
    }
    pub fn base_height(&self, font_size: f64) -> i64 {
        let px = if self.line_height == 0. {
            1.35 * font_size
        } else if self.line_height < 8. {
            self.line_height * font_size
        } else {
            self.line_height
        };
        px.round().max(8.) as i64
    }
    fn apply(&mut self, v: &Value) {
        self.font.apply(v);
        use super::commands::pairs::{EditStrategy, Strategy, Surround};
        self.pair_settings.delete = EditStrategy::read(&v["editor.autoClosingDelete"]);
        self.pair_settings.overtype = EditStrategy::read(&v["editor.autoClosingOvertype"]);
        self.pair_settings.quotes = Strategy::read(&v["editor.autoClosingQuotes"]);
        self.pair_settings.brackets = Strategy::read(&v["editor.autoClosingBrackets"]);
        self.pair_settings.comments = Strategy::read(&v["editor.autoClosingComments"]);
        self.pair_settings.surround = match v["editor.autoSurround"].as_str() {
            Some("never") => Surround::Never,
            Some("quotes") => Surround::Quotes,
            Some("brackets") => Surround::Brackets,
            _ => Surround::Language,
        };
        if let Some(s) = v["editor.wordSeparators"].as_str() {
            self.word_separators = s.to_owned();
        }
        if let Some(x) = v.get("editor.trimWhitespaceOnDelete") {
            self.trim_whitespace_on_delete = boolean(x);
        }

        self.auto_indent = match v["editor.autoIndent"].as_str() {
            Some("none") => 0,
            Some("keep") => 1,
            Some("brackets") => 2,
            Some("advanced") => 3,
            _ => 4,
        };
        if let Some(n) = v.get("editor.tabSize") {
            self.indentation.tab_size = clamped(n, 4, 1, 100) as usize;
        }
        if let Some(n) = v.get("editor.indentSize") {
            let size = clamped(n, 0, 1, 100) as usize;
            self.indentation.indent_size = (size != 0).then_some(size);
        }
        if let Some(n) = v.get("editor.insertSpaces") {
            self.indentation.insert_spaces = boolean(n);
        }
        if let Some(n) = v.get("editor.detectIndentation") {
            self.indentation.detect = boolean(n);
        }
        if let Some(n) = v.get("editor.autoIndentOnPaste") {
            self.auto_indent_on_paste = boolean(n);
        }
        if let Some(n) = v.get("editor.autoIndentOnPasteWithinString") {
            self.paste_within_string = boolean(n);
        }
        if let Some(n) = v.get("editor.useTabStops") {
            self.use_tab_stops = boolean(n);
        }
        if let Some(n) = v.get("editor.stickyTabStops") {
            self.sticky_tab_stops = boolean(n);
        }
        let smart = v.get("editor.smartSelect");
        for (name, option) in [
            ("selectSubwords", &mut self.smart_select.subwords),
            (
                "selectLeadingAndTrailingWhitespace",
                &mut self.smart_select.trivia,
            ),
        ] {
            if let Some(value) = v
                .get(format!("editor.smartSelect.{name}"))
                .or_else(|| smart.and_then(|o| o.get(name)))
            {
                *option = boolean(value);
            }
        }
        if let Some(n) = v["editor.lineHeight"].as_f64().or_else(|| {
            v["editor.lineHeight"]
                .as_str()
                .and_then(|s| s.trim().parse().ok())
        }) {
            self.line_height = n.clamp(0., 150.);
        }
        if let Some(n) = v.get("editor.scrollBeyondLastLine") {
            self.scroll_beyond = boolean(n);
        }
        if let Some(n) = v.get("editor.allowVariableFonts") {
            self.allow_variable_fonts = boolean(n);
        }
        if let Some(p) = v["editor.padding"].as_object() {
            if let Some(n) = p.get("top") {
                self.padding_top = clamped(n, 0, 0, 1000);
            }
            if let Some(n) = p.get("bottom") {
                self.padding_bottom = clamped(n, 0, 0, 1000);
            }
        }
        if let Some(v) = v.get("editor.glyphMargin") {
            self.glyph = boolean(v);
        }
        if let Some(v) = v.get("editor.folding") {
            self.folding.enabled = boolean(v);
        }
        if let Some(v) = v.get("editor.foldingMaximumRegions") {
            self.folding.maximum_regions = clamped(v, 5000, 10, 65000) as usize;
        }
        if let Some(s) = v["editor.renderLineHighlight"].as_str() {
            self.render_line_highlight = match s {
                "none" => 0,
                "gutter" => 1,
                "all" => 3,
                _ => 2,
            };
        }
        if let Some(val) = v
            .get("editor.guides.indentation")
            .or_else(|| v["editor.guides"].get("indentation"))
        {
            self.indent_guides = boolean(val);
        }
        if let Some(val) = v.get("editor.occurrencesHighlight") {
            self.occurrences_highlight = match val.as_str() {
                Some("off") => false,
                Some(_) => true,
                None => boolean(val),
            };
        }
        if let Some(val) = v
            .get("editor.bracketPairColorization.enabled")
            .or_else(|| v["editor.bracketPairColorization"].get("enabled"))
        {
            self.bracket_pair_colorization = boolean(val);
        }
        if let Some(s) = v["editor.renderWhitespace"].as_str() {
            self.render_whitespace = match s {
                "none" => 0,
                "all" | "boundary" | "trailing" => 2,
                _ => 1,
            };
        }
        self.folding.indentation_only = v["editor.foldingStrategy"] == "indentation";
        self.folding.fold_imports = v.get("editor.foldingImportsByDefault").is_some_and(boolean);
        self.folding.unfold_after_line = v
            .get("editor.unfoldOnClickAfterEndOfLine")
            .is_some_and(boolean);
        if let Some(v) = v.get("editor.foldingHighlight") {
            self.fold_highlight = boolean(v);
        }
        if let Some(v) = v.get("editor.wordWrapIndicator") {
            self.wrap_indicator = boolean(v);
        }
        if let Some(v) = v.get("editor.lineNumbersMinChars") {
            self.min_digits = clamped(v, 5, 1, 300) as usize;
        }
        if let Some(v) = v.get("editor.lineDecorationsWidth") {
            let multiple = v
                .as_str()
                .and_then(|s| s.strip_suffix("ch"))
                .filter(|s| {
                    let (mut parts, mut valid) = (s.split('.'), true);
                    valid &= parts
                        .next()
                        .is_some_and(|p| !p.is_empty() && p.bytes().all(|x| x.is_ascii_digit()));
                    valid &= parts
                        .next()
                        .is_none_or(|p| !p.is_empty() && p.bytes().all(|x| x.is_ascii_digit()));
                    valid && parts.next().is_none()
                })
                .and_then(|s| s.parse::<f32>().ok());
            self.decoration_width = multiple.map_or_else(|| clamped(v, 10, 0, 1000) as f32, |n| -n);
        }
        self.wrap_rules.indent = match v["editor.wrappingIndent"].as_str() {
            Some("none") => 0,
            Some("indent") => 2,
            Some("deepIndent") => 3,
            _ => 1,
        };
        if let Some(value) = v.get("editor.renderControlCharacters") {
            self.render_controls = boolean(value);
        }
        self.advanced_wrap = v["editor.wrappingStrategy"] == "advanced";
        self.accessibility = match v["editor.accessibilitySupport"].as_str() {
            Some("on") => Some(true),
            Some("off") => Some(false),
            _ => None,
        };
        self.two_cell = v["editor.fullwidthCharacterWidth"] == "twoCells";
        self.wrap_rules.keep_all = v["editor.wordBreak"] == "keepAll";
        self.wrap_rules.escaped = v.get("editor.wrapOnEscapedLineFeeds").is_some_and(boolean);
        self.wrap_rules.before = v["editor.wordWrapBreakBeforeCharacters"]
            .as_str()
            .map(Into::into);
        self.wrap_rules.after = v["editor.wordWrapBreakAfterCharacters"]
            .as_str()
            .map(Into::into);
        if let Some(v) = v.get("editor.wordWrapColumn") {
            self.wrap_column = clamped(v, 80, 1, 1 << 30) as usize;
        }
        if let Some(n) = v["editor.lineNumbers"].as_str() {
            self.numbers = match n {
                "off" => Numbers::Off,
                "relative" => Numbers::Relative,
                "interval" => Numbers::Interval,
                _ => Numbers::On,
            };
        }
        if let Some(n) = v["editor.showFoldingControls"].as_str() {
            self.controls = match n {
                "always" => Controls::Always,
                "never" => Controls::Never,
                _ => Controls::Mouseover,
            };
        }
        if let Some(n) = v["editor.wordWrap"].as_str() {
            self.wrap = match n {
                "on" => Wrap::On,
                "wordWrapColumn" => Wrap::Column,
                "bounded" => Wrap::Bounded,
                _ => Wrap::Off,
            };
        }
    }
    pub fn read(user: &Value, workspace: &Value, language: &str) -> Self {
        let mut settings = Self::default();
        fn merge(map: &mut serde_json::Map<String, Value>, key: &str, value: &Value) {
            if let (Some(v), Some(obj)) = (
                map.get_mut(key).and_then(Value::as_object_mut),
                value.as_object(),
            ) {
                for (k, x) in obj {
                    merge(v, k, x);
                }
            } else {
                map.insert(key.into(), value.clone());
            }
        }
        let mut merged = serde_json::Map::new();
        let mut overrides: Vec<(Vec<&str>, Vec<&Value>)> = vec![];
        for scope in [user, workspace] {
            let Some(obj) = scope.as_object() else {
                continue;
            };
            for (key, value) in obj {
                if let Some(key) = key.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                    let mut ids = vec![];
                    for part in key.split("][") {
                        let id = part.trim();
                        if !id.is_empty() && !ids.contains(&id) {
                            ids.push(id);
                        }
                    }
                    if ids.contains(&language) {
                        if let Some((_, layers)) = overrides.iter_mut().find(|(k, _)| *k == ids) {
                            layers.push(value);
                        } else {
                            overrides.push((ids, vec![value]));
                        }
                    }
                } else if key.starts_with("editor.") {
                    merge(&mut merged, key, value);
                }
            }
        }
        overrides.sort_by_key(|(ids, _)| ids.len() == 1);
        for (_, layers) in overrides {
            for v in layers {
                if let Some(obj) = v.as_object() {
                    for (k, value) in obj {
                        merge(&mut merged, k, value);
                    }
                }
            }
        }
        settings.apply(&Value::Object(merged));
        settings.zoomed(0)
    }
    pub fn wrapping_column(&self, viewport: usize, overridden: Option<bool>) -> usize {
        let wrap = match overridden {
            Some(true) => Wrap::On,
            Some(false) => Wrap::Off,
            None => self.wrap,
        };
        let viewport = viewport
            .saturating_sub(usize::from(self.wrap_indicator))
            .max(1);
        match wrap {
            Wrap::Off => 0,
            Wrap::On => viewport,
            Wrap::Column => self.wrap_column,
            Wrap::Bounded => viewport.min(self.wrap_column),
        }
    }
}
/// The settings files use JSON with comments and optional trailing commas.
pub fn parse_jsonc(s: &str) -> Result<Value, serde_json::Error> {
    serde_json::from_slice(&clean_jsonc(s))
}
pub(super) fn clean_jsonc(s: &str) -> Vec<u8> {
    let mut bytes = s.as_bytes().to_vec();
    let bom = s.len() - s.trim_start_matches('\u{feff}').len();
    bytes[..bom].fill(b' ');
    let mut i = 0;
    let mut comma = None;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                comma = None;
                i += 1;
                while i < bytes.len() {
                    let c = bytes[i];
                    i += 1;
                    if c == b'\\' {
                        i += 1;
                    } else if c == b'"' {
                        break;
                    }
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
                    bytes[i] = b' ';
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                let start = i;
                i += 2;
                while i + 1 < bytes.len() && bytes[i..i + 2] != *b"*/" {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                for c in &mut bytes[start..i] {
                    if !matches!(*c, b'\r' | b'\n') {
                        *c = b' ';
                    }
                }
            }
            b',' => {
                comma = Some(i);
                i += 1;
            }
            b'}' | b']' => {
                if let Some(c) = comma.take() {
                    bytes[c] = b' ';
                }
                i += 1;
            }
            c => {
                if !c.is_ascii_whitespace() {
                    comma = None;
                }
                i += 1;
            }
        }
    }
    bytes
}

#[derive(Clone, Copy, Debug)]
pub struct WrapIndicator {
    pub left: f32,
    pub height: f32,
}
impl WrapIndicator {
    pub fn for_row(
        enabled: bool,
        column: usize,
        halfwidth: f32,
        continues: bool,
        height: f32,
    ) -> Option<Self> {
        (enabled && column > 0 && continues).then_some(Self {
            left: column as f32 * halfwidth,
            height,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ViewSettings;

    #[test]
    fn visual_aid_settings_parse_correctly() {
        let mut s = ViewSettings::default();
        assert_eq!(s.render_line_highlight, 2);
        assert!(s.indent_guides);
        assert!(s.occurrences_highlight);
        assert!(s.bracket_pair_colorization);
        assert_eq!(s.render_whitespace, 1);

        let v = serde_json::json!({
            "editor.renderLineHighlight": "all",
            "editor.guides.indentation": false,
            "editor.occurrencesHighlight": "off",
            "editor.bracketPairColorization.enabled": false,
            "editor.renderWhitespace": "all"
        });
        s.apply(&v);
        assert_eq!(s.render_line_highlight, 3);
        assert!(!s.indent_guides);
        assert!(!s.occurrences_highlight);
        assert!(!s.bracket_pair_colorization);
        assert_eq!(s.render_whitespace, 2);
    }
}
