// Copyright (c) Microsoft Corporation. MIT license.
// indentationGuesser.ts, TextModel.resolveOptions/detectIndentation and TextModelResolvedOptions.
use super::piece_tree::PieceTree;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub tab_size: usize,
    pub indent_size: Option<usize>,
    pub insert_spaces: bool,
    pub detect: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            tab_size: 4,
            indent_size: None,
            insert_spaces: true,
            detect: true,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelOptions {
    pub tab_size: usize,
    pub indent_size: Option<usize>,
    pub insert_spaces: bool,
}
impl Default for ModelOptions {
    fn default() -> Self {
        Self {
            tab_size: 4,
            indent_size: None,
            insert_spaces: true,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickMode {
    Spaces,
    Tabs,
    Display,
}
impl PickMode {
    pub fn apply(self, o: &mut ModelOptions, n: usize) {
        o.tab_size = n;
        if self != Self::Display {
            o.indent_size = Some(n);
            o.insert_spaces = self == Self::Spaces;
        }
    }
}
pub fn pick_description(n: usize, current: usize, configured: usize) -> &'static str {
    match (n == current, n == configured) {
        (true, true) => "Configured Tab Size",
        (true, false) => "Current Tab Size",
        (false, true) => "Default Tab Size",
        _ => "",
    }
}
impl ModelOptions {
    pub fn initial_pick(self) -> usize {
        self.tab_size.clamp(1, 8) - 1
    }
    pub fn indent(self) -> usize {
        self.indent_size.unwrap_or(self.tab_size)
    }
    pub fn status(self) -> String {
        if !self.insert_spaces {
            format!("Tab Size: {}", self.tab_size)
        } else if self.indent() == self.tab_size {
            format!("Spaces: {}", self.indent())
        } else {
            format!("Spaces: {} (Tab Size: {})", self.indent(), self.tab_size)
        }
    }
}
#[derive(Default, Clone, Copy)]
struct Leading {
    start: usize,
    len: usize,
    spaces: usize,
    tabs: usize,
}
impl Leading {
    fn indentation(self) -> usize {
        self.spaces + self.tabs
    }
    fn read(b: &PieceTree, n: usize) -> Option<Self> {
        let start = b.line_start(n);
        let len = b.line_end(n) - start;
        let mut line = Self {
            start,
            len,
            ..Default::default()
        };
        // Only read the prefix, including on lines beyond the upstream 64 Ki UTF-16 threshold.
        if len > 0 && !matches!(b.unit(start), Some(32 | 9)) {
            return Some(line);
        }
        let mut at = 0;
        while at < len {
            let next = (at + 1024).min(len);
            for c in b.slice(start + at..start + next) {
                match c {
                    32 => line.spaces += 1,
                    9 => line.tabs += 1,
                    _ => return Some(line),
                }
            }
            at = next;
        }
        None
    }
}
fn spaces_diff(b: &PieceTree, a: Leading, z: Leading) -> (usize, bool) {
    let common = a.indentation().min(z.indentation());
    let (mut spaces, mut tabs) = (0, 0);
    if a.tabs == 0 && z.tabs == 0 {
        spaces = common;
    } else if a.spaces == 0 && z.spaces == 0 {
        tabs = common;
    } else {
        for i in 0..common {
            let c = b.unit(a.start + i);
            if c != b.unit(z.start + i) {
                break;
            }
            if c == Some(32) {
                spaces += 1;
            } else {
                tabs += 1;
            }
        }
    }
    let (a_spaces, b_spaces) = (a.spaces - spaces, z.spaces - spaces);
    let (a_tabs, b_tabs) = (a.tabs - tabs, z.tabs - tabs);
    if a_spaces > 0 && a_tabs > 0 || b_spaces > 0 && b_tabs > 0 {
        return (0, false);
    }
    let td = a_tabs.abs_diff(b_tabs);
    let sd = a_spaces.abs_diff(b_spaces);
    if td == 0 {
        let aligned = sd > 0
            && b_spaces > 0
            && b_spaces <= a.len
            && b_spaces < z.len
            && b.unit(z.start + b_spaces) != Some(32)
            && b.unit(a.start + b_spaces - 1) == Some(32)
            && b.unit(a.start + a.len - 1) == Some(44);
        (sd, aligned)
    } else if sd.is_multiple_of(td) {
        (sd / td, false)
    } else {
        (0, false)
    }
}
pub fn guess(b: &PieceTree, default_tab: usize, default_spaces: bool) -> (usize, bool) {
    let mut previous = Leading::default();
    let (mut tabs, mut spaces) = (0, 0);
    let mut counts = [0usize; 9];
    for n in 1..=b.line_count().min(10000) {
        let Some(line) = Leading::read(b, n) else {
            continue;
        };
        if line.tabs > 0 {
            tabs += 1;
        } else if line.spaces > 1 {
            spaces += 1;
        }
        let (diff, aligned) = spaces_diff(b, previous, line);
        if aligned && !(default_spaces && default_tab == diff) {
            continue;
        }
        if let Some(score) = counts.get_mut(diff) {
            *score += 1;
        }
        previous = line;
    }
    let insert = if tabs == spaces {
        default_spaces
    } else {
        tabs < spaces
    };
    let mut tab = default_tab;
    if insert {
        let mut high = 0;
        for n in [2, 4, 6, 8, 3, 5, 7] {
            if counts[n] > high {
                high = counts[n];
                tab = n;
            }
        }
        if tab == 4 && counts[4] > 0 && counts[2] > 0 && counts[2] * 3 >= counts[4] * 2 {
            tab = 2;
        }
    }
    (tab, insert)
}
impl Config {
    pub fn resolve(self, b: &PieceTree, first: bool) -> ModelOptions {
        if self.detect {
            let (tab_size, insert_spaces) = guess(b, self.tab_size, self.insert_spaces);
            ModelOptions {
                tab_size,
                insert_spaces,
                indent_size: (!first).then_some(tab_size),
            }
        } else {
            ModelOptions {
                tab_size: self.tab_size,
                indent_size: self.indent_size,
                insert_spaces: self.insert_spaces,
            }
        }
    }
}
