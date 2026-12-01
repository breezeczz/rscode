// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// linesOperations.ts: AbstractCaseAction and the seven case conversions.
use super::LineAction;
use regress::{Match, Regex};
use std::sync::LazyLock;
fn regex(p: &str) -> Regex {
    Regex::with_flags(p, "mu").expect("upstream case expression")
}
static TITLE: LazyLock<Regex> = LazyLock::new(|| regex(r"(^|[^\p{L}\p{N}']|((^|\P{L})'))\p{L}"));
static BOUNDARY: LazyLock<Regex> = LazyLock::new(|| regex(r"(\p{Ll})(\p{Lu})"));
static SINGLE: LazyLock<Regex> = LazyLock::new(|| regex(r"(\p{Lu}|\p{N})(\p{Lu}\p{Ll})"));
static UNDERSCORE: LazyLock<Regex> = LazyLock::new(|| regex(r"(\S)_(\S)"));
static VALID_START: LazyLock<Regex> = LazyLock::new(|| regex(r"^(\p{Lu}[^\p{Lu}])"));
static CAPS: LazyLock<Regex> = LazyLock::new(|| regex(r"^\p{Lu}+$"));
fn replace(s: &str, re: &Regex, mut f: impl FnMut(&Match, &str) -> String) -> String {
    let mut out = String::new();
    let mut last = 0;
    for m in re.find_iter(s) {
        out.push_str(&s[last..m.start()]);
        out.push_str(&f(&m, s));
        last = m.end();
    }
    out.push_str(&s[last..]);
    out
}
fn separated(s: &str, re: &Regex, sep: char) -> String {
    replace(s, re, |m, s| {
        format!(
            "{}{sep}{}",
            &s[m.group(1).unwrap()],
            &s[m.group(2).unwrap()]
        )
    })
}
fn upper_first(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_uppercase().to_string() + chars.as_str()
    })
}
pub fn transform(action: LineAction, s: &str) -> String {
    use LineAction::*;
    match action {
        Upper => s.to_uppercase(),
        Lower => s.to_lowercase(),
        Title => replace(&s.to_lowercase(), &TITLE, |m, s| {
            s[m.range()].to_uppercase()
        }),
        Snake | Kebab => {
            let sep = if action == Snake { '_' } else { '-' };
            let s = if action == Kebab {
                separated(s, &UNDERSCORE, sep)
            } else {
                s.to_owned()
            };
            separated(&separated(&s, &BOUNDARY, sep), &SINGLE, sep).to_lowercase()
        }
        Camel => {
            let multiline = s.contains(['\r', '\n']);
            let mut words =
                s.split(|c: char| c == '_' || c == '-' || (!multiline && c.is_whitespace()));
            let first = words.next().unwrap_or("");
            let mut out = replace(first, &VALID_START, |m, s| s[m.range()].to_lowercase());
            for word in words {
                out.push_str(&upper_first(word));
            }
            out
        }
        Pascal => {
            let mut out = String::new();
            for part in s.split_inclusive('.') {
                for word in part.split(['_', ' ', '\t', '-']) {
                    let title = upper_first(word);
                    if title.encode_utf16().count() > 1 && CAPS.find(&title).is_some() {
                        let mut cs = title.chars();
                        out.push(cs.next().unwrap());
                        out.push_str(&cs.as_str().to_lowercase());
                    } else {
                        out.push_str(&title)
                    }
                }
            }
            out
        }
        _ => unreachable!(),
    }
}
