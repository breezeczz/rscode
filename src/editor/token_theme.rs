// Copyright (c) Microsoft Corporation. MIT license.
// microsoft/vscode-textmate v9.3.2: parseTheme, resolveParsedThemeRules,
// ThemeTrieElement, ScopeStack matching and FontAttribute.with.
use serde_json::Value;
use std::{cmp::Ordering, collections::BTreeMap, sync::Arc};
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Style {
    pub flags: Option<u8>,
    pub foreground: Option<u32>,
    pub background: Option<u32>,
    pub family: Option<Arc<str>>,
    pub size: Option<f64>,
    pub height: Option<f64>,
}
impl Style {
    pub fn typography(&self) -> bool {
        self.family.is_some() || self.size.is_some() || self.height.is_some()
    }
    fn overwrite(&mut self, s: &Self) {
        if s.flags.is_some() {
            self.flags = s.flags;
        }
        if s.foreground.is_some() {
            self.foreground = s.foreground;
        }
        if s.background.is_some() {
            self.background = s.background;
        }
        if s.family.is_some() {
            self.family = s.family.clone();
        }
        if s.size.is_some() {
            self.size = s.size;
        }
        if s.height.is_some() {
            self.height = s.height;
        }
    }
    fn read(v: &Value) -> Self {
        let flags = v["fontStyle"].as_str().map(|s| {
            s.split(' ').fold(0, |bits, s| {
                bits | match s {
                    "italic" => 1,
                    "bold" => 2,
                    "underline" => 4,
                    "strikethrough" => 8,
                    _ => 0,
                }
            })
        });
        Self {
            flags,
            foreground: v["foreground"].as_str().and_then(hex),
            background: v["background"].as_str().and_then(hex),
            family: v["fontFamily"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(Arc::from),
            size: v["fontSize"].as_f64().filter(|&x| x != 0.),
            height: v["lineHeight"].as_f64().filter(|&x| x != 0.),
        }
    }
}
fn hex(s: &str) -> Option<u32> {
    let s = s.strip_prefix('#')?;
    if !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(s, 16).ok()?;
    match s.len() {
        3 | 4 => {
            let mut out = 0;
            for c in s.chars() {
                out = (out << 8) | (c.to_digit(16)? * 17);
            }
            Some(if s.len() == 3 { out << 8 | 255 } else { out })
        }
        6 => Some((value << 8) | 255),
        8 => Some(value),
        _ => None,
    }
}
fn lex(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
#[derive(Clone, Default)]
struct Rule {
    depth: usize,
    parents: Vec<String>,
    style: Style,
}
fn specificity(a: &Rule, b: &Rule) -> Ordering {
    b.depth.cmp(&a.depth).then_with(|| {
        let mut a_iter = a.parents.iter().filter(|s| s.as_str() != ">");
        let mut b_iter = b.parents.iter().filter(|s| s.as_str() != ">");
        while let (Some(a), Some(b)) = (a_iter.next(), b_iter.next()) {
            let order = b.encode_utf16().count().cmp(&a.encode_utf16().count());
            if order != Ordering::Equal {
                return order;
            }
        }
        b.parents.len().cmp(&a.parents.len())
    })
}
fn scope_matches(scope: &str, pattern: &str) -> bool {
    scope == pattern
        || scope
            .strip_prefix(pattern)
            .is_some_and(|tail| tail.starts_with('.'))
}
fn parents_match(scopes: &[String], patterns: &[String]) -> bool {
    let mut i = scopes.len();
    let mut patterns = patterns.iter();
    while let Some(pattern) = patterns.next() {
        let direct = pattern == ">";
        let pattern = if direct {
            let Some(p) = patterns.next() else {
                return false;
            };
            p
        } else {
            pattern
        };
        loop {
            let Some(j) = i.checked_sub(1) else {
                return false;
            };
            i = j;
            if scope_matches(&scopes[j], pattern) {
                break;
            }
            if direct {
                return false;
            }
        }
    }
    true
}
#[derive(Default)]
struct Trie {
    main: Rule,
    parents: Vec<Rule>,
    children: BTreeMap<String, Trie>,
}
impl Trie {
    fn insert(&mut self, scope: &str, parents: Vec<String>, style: Style) {
        let mut node = self;
        let mut depth = 0;
        for s in scope.split('.') {
            let parent = &node.main;
            let inherited = &node.parents;
            node = node.children.entry(s.to_owned()).or_insert_with(|| Trie {
                main: parent.clone(),
                parents: inherited.clone(),
                children: Default::default(),
            });
            depth += 1;
        }
        if parents.is_empty() {
            node.main.depth = depth;
            node.main.style.overwrite(&style);
        } else if let Some(rule) = node.parents.iter_mut().find(|r| r.parents == parents) {
            rule.depth = depth;
            rule.style.overwrite(&style);
        } else {
            let mut inherited = node.main.style.clone();
            inherited.overwrite(&style);
            node.parents.push(Rule {
                parents,
                style: inherited,
                depth,
            });
        }
    }
    fn finish(&mut self) {
        self.parents.push(std::mem::take(&mut self.main));
        self.parents.sort_by(specificity);
        for n in self.children.values_mut() {
            n.finish();
        }
    }
    fn matching(&self, scope: &str, path: &[String]) -> Option<&Style> {
        let mut n = self;
        for segment in scope.split('.') {
            if let Some(child) = n.children.get(segment) {
                n = child
            } else {
                break;
            }
        }
        n.parents
            .iter()
            .find(|r| parents_match(path, &r.parents))
            .map(|r| &r.style)
    }
}
pub struct TokenTheme {
    root: Trie,
    defaults: Style,
    pub has_font_rules: bool,
}
impl TokenTheme {
    pub fn parse(rules: &[Value]) -> Self {
        let mut parsed = Vec::new();
        for rule in rules {
            let Some(settings) = rule.get("settings").filter(|v| v.is_object()) else {
                continue;
            };
            let style = Style::read(settings);
            let scopes: Vec<&str> = match &rule["scope"] {
                Value::String(s) => s.trim_matches(',').split(',').collect(),
                Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
                _ => vec![""],
            };
            for scope in scopes {
                let mut terms = scope.trim().split(' ').rev();
                let scope = terms.next().unwrap_or("").to_owned();
                let parents: Vec<_> = terms.map(str::to_owned).collect();
                parsed.push((scope, parents, style.clone()));
            }
        }
        parsed.sort_by(|(a, x, _), (b, y, _)| {
            lex(a, b).then(x.len().cmp(&y.len())).then_with(|| {
                x.iter()
                    .zip(y)
                    .map(|(a, b)| lex(a, b))
                    .find(|o| *o != Ordering::Equal)
                    .unwrap_or(Ordering::Equal)
            })
        });
        let mut defaults = Style {
            flags: Some(0),
            foreground: Some(0x000000ff),
            background: Some(0xffffffff),
            ..Default::default()
        };
        let mut rules = parsed.into_iter().peekable();
        while rules.peek().is_some_and(|(s, _, _)| s.is_empty()) {
            let (_, _, s) = rules.next().unwrap();
            defaults.overwrite(&s);
            defaults.family = s.family;
            defaults.size = s.size;
            defaults.height = s.height;
        }
        let mut root = Trie::default();
        root.main.style = Style {
            family: defaults.family.clone(),
            size: defaults.size,
            height: defaults.height,
            ..Default::default()
        };
        let mut has_font_rules = defaults.typography();
        for (scope, parents, style) in rules {
            has_font_rules |= style.typography();
            root.insert(&scope, parents, style);
        }
        root.finish();
        Self {
            root,
            defaults,
            has_font_rules,
        }
    }
    pub fn matched(&self, scopes: &[String]) -> Option<&Style> {
        match scopes.split_last() {
            Some((last, parents)) => self.root.matching(last, parents),
            None => Some(&self.defaults),
        }
    }
    pub fn resolved(&self, scopes: &[String]) -> Style {
        let mut out = self.defaults.clone();
        for i in 0..scopes.len() {
            if let Some(s) = self.matched(&scopes[..=i]) {
                out.overwrite(s);
            }
        }
        out
    }
}
