// Copyright (c) Microsoft Corporation. MIT license.
// vscode-json-languageservice jsonSelectionRanges.js / jsonParser.js and jsonc-parser scanner.js.
// Keep the AST paths containing requested positions. Completed unrelated subtrees can be discarded.
use super::{offsets, PieceTree, Range};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Object,
    EndObject,
    Array,
    EndArray,
    Colon,
    Comma,
    String,
    Literal,
    Unknown,
    Eof,
}
#[derive(Clone, Copy)]
struct Lexeme {
    kind: Token,
    start: usize,
    end: usize,
}
struct Scanner<'a> {
    b: &'a PieceTree,
    block: Vec<u16>,
    origin: usize,
    keep: &'a dyn Fn() -> bool,
}
impl Scanner<'_> {
    fn unit(&mut self, i: usize) -> Option<u16> {
        if i >= self.b.len() {
            return None;
        }
        if i < self.origin || i - self.origin >= self.block.len() {
            if !(self.keep)() {
                return None;
            }
            self.origin = i;
            self.block = self.b.slice(i..(i + 8192).min(self.b.len()));
        }
        self.block.get(i - self.origin).copied()
    }
    fn scan(&mut self, mut i: usize) -> Lexeme {
        use Token::*;
        loop {
            let start = i;
            let Some(c) = self.unit(i) else {
                return Lexeme {
                    kind: Eof,
                    start: i,
                    end: i,
                };
            };
            i += 1;
            let kind = match c {
                32 | 9 | 10 | 13 => continue,
                123 => Object,
                125 => EndObject,
                91 => Array,
                93 => EndArray,
                58 => Colon,
                44 => Comma,
                47 if self.unit(i) == Some(47) => {
                    i += 1;
                    while self.unit(i).is_some_and(|u| !matches!(u, 10 | 13)) {
                        i += 1;
                    }
                    continue;
                }
                47 if self.unit(i) == Some(42) => {
                    i += 1;
                    while let Some(u) = self.unit(i) {
                        i += 1;
                        if u == 42 && self.unit(i) == Some(47) {
                            i += 1;
                            break;
                        }
                    }
                    continue;
                }
                47 => Unknown,
                34 => {
                    while let Some(u) = self.unit(i) {
                        if matches!(u, 10 | 13) {
                            break;
                        }
                        i += 1;
                        if u == 34 {
                            break;
                        }
                        if u == 92 && self.unit(i).is_some() {
                            i += 1;
                        }
                    }
                    String
                }
                45 if !matches!(self.unit(i), Some(48..=57)) => Unknown,
                45 | 48..=57 => {
                    let first = if c == 45 {
                        let n = self.unit(i);
                        i += 1;
                        n
                    } else {
                        Some(c)
                    };
                    if first != Some(48) {
                        while matches!(self.unit(i), Some(48..=57)) {
                            i += 1;
                        }
                    }
                    let mut exponent = true;
                    if self.unit(i) == Some(46) {
                        i += 1;
                        exponent = matches!(self.unit(i), Some(48..=57));
                        while matches!(self.unit(i), Some(48..=57)) {
                            i += 1;
                        }
                    }
                    if exponent && matches!(self.unit(i), Some(69 | 101)) {
                        i += 1;
                        if matches!(self.unit(i), Some(43 | 45)) {
                            i += 1;
                        }
                        while matches!(self.unit(i), Some(48..=57)) {
                            i += 1;
                        }
                    }
                    Literal
                }
                _ => {
                    while self.unit(i).is_some_and(|u| {
                        !matches!(
                            u,
                            9 | 10 | 13 | 32 | 34 | 44 | 47 | 58 | 91 | 93 | 123 | 125
                        )
                    }) {
                        i += 1;
                    }
                    let literal = match i - start {
                        4 => matches!(
                            &self.b.slice(start..i)[..],
                            [110, 117, 108, 108] | [116, 114, 117, 101]
                        ),
                        5 => self.b.slice(start..i) == [102, 97, 108, 115, 101],
                        _ => false,
                    };
                    if literal {
                        Literal
                    } else {
                        Unknown
                    }
                }
            };
            return Lexeme {
                kind,
                start,
                end: i,
            };
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Object,
    Array,
    String,
    Literal,
    Property,
}
struct Node {
    kind: Kind,
    start: usize,
    end: usize,
    parent: Option<usize>,
    after: usize,
    comma_end: Option<usize>,
}
struct Parser<'a> {
    scan: Scanner<'a>,
    token: Lexeme,
    nodes: Vec<Node>,
    positions: Vec<usize>,
}
impl Parser<'_> {
    fn next(&mut self) {
        self.token = self.scan.scan(self.token.end);
    }
    fn add(&mut self, kind: Kind, parent: Option<usize>) -> usize {
        let i = self.nodes.len();
        self.nodes.push(Node {
            kind,
            start: self.token.start,
            end: self.token.end,
            parent,
            after: i + 1,
            comma_end: None,
        });
        i
    }
    fn finish(&mut self, i: usize, end: usize) {
        let start = self.nodes[i].start;
        let j = self.positions.partition_point(|&p| p < start);
        if self.positions.get(j).is_none_or(|p| *p > end) {
            self.nodes.truncate(i);
            return;
        }
        let parent = self.nodes[i].parent;
        let comma = self.nodes[i].kind == Kind::Property
            || parent.is_some_and(|p| self.nodes[p].kind == Kind::Array);
        let next = comma
            .then(|| self.scan.scan(end))
            .filter(|t| t.kind == Token::Comma);
        let after = self.nodes.len();
        let n = &mut self.nodes[i];
        n.end = end;
        n.after = after;
        n.comma_end = next.map(|t| t.end);
    }
    fn finish_value(&mut self, i: usize, end: usize) -> Option<usize> {
        let parent = self.nodes[i].parent;
        self.finish(i, end);
        if let Some(p) = parent.filter(|&p| self.nodes[p].kind == Kind::Property) {
            let object = self.nodes[p].parent;
            self.finish(p, end);
            object
        } else {
            parent
        }
    }
    fn value(&mut self, parent: Option<usize>) -> Option<usize> {
        let k = match self.token.kind {
            Token::Object => Kind::Object,
            Token::Array => Kind::Array,
            Token::String => Kind::String,
            Token::Literal => Kind::Literal,
            _ => return None,
        };
        let i = self.add(k, parent);
        let end = self.token.end;
        self.next();
        if matches!(k, Kind::Object | Kind::Array) {
            Some(i)
        } else {
            self.finish_value(i, end)
        }
    }
    fn skip_invalid(&mut self, close: Token) {
        while !matches!(self.token.kind, Token::Comma | Token::Eof) && self.token.kind != close {
            self.next();
        }
    }
    fn parse(&mut self) {
        self.next();
        let mut current = self.value(None);
        while let Some(i) = current {
            if !(self.scan.keep)() {
                return;
            }
            let object = self.nodes[i].kind == Kind::Object;
            let close = if object {
                Token::EndObject
            } else {
                Token::EndArray
            };
            if self.token.kind == close || self.token.kind == Token::Eof {
                let end = self.token.end;
                if self.token.kind != Token::Eof {
                    self.next();
                }
                current = self.finish_value(i, end);
                continue;
            }
            if self.token.kind == Token::Comma {
                self.next();
                continue;
            }
            if object {
                if !matches!(self.token.kind, Token::String | Token::Unknown) {
                    self.skip_invalid(close);
                    continue;
                }
                let prop = self.add(Kind::Property, Some(i));
                let key = self.add(Kind::String, Some(prop));
                let end = self.token.end;
                self.finish(key, end);
                self.next();
                if self.token.kind == Token::Colon {
                    self.next();
                } else if self.token.kind == Token::String
                    && self.scan.b.position_at(end).line
                        < self.scan.b.position_at(self.token.start).line
                {
                    self.finish(prop, end);
                    continue;
                }
                if matches!(
                    self.token.kind,
                    Token::String | Token::Object | Token::Array | Token::Literal
                ) {
                    current = self.value(Some(prop));
                } else {
                    self.finish(prop, self.token.end);
                    self.skip_invalid(close);
                }
            } else if matches!(
                self.token.kind,
                Token::String | Token::Object | Token::Array | Token::Literal
            ) {
                current = self.value(Some(i));
            } else {
                self.skip_invalid(close);
            }
        }
    }
    fn ranges(&self, at: usize) -> Vec<Range> {
        let mut out = vec![];
        let mut i = 0;
        let mut deepest = None;
        while let Some(n) = self.nodes.get(i) {
            if n.start > at {
                break;
            }
            if at <= n.end {
                deepest = Some(i);
                i += 1;
            } else {
                i = n.after;
            }
            // At a shared boundary the original findNodeAtOffset uses the first matching sibling.
            if deepest.is_some_and(|d| i >= self.nodes[d].after) {
                break;
            }
        }
        while let Some(i) = deepest {
            let n = &self.nodes[i];
            if matches!(n.kind, Kind::Object | Kind::Array | Kind::String)
                && n.end > n.start + 2
                && n.start < at
                && at < n.end
            {
                out.push(offsets(self.scan.b, n.start + 1, n.end - 1));
            }
            out.push(offsets(self.scan.b, n.start, n.end));
            if let Some(end) = n.comma_end {
                out.push(offsets(self.scan.b, n.start, end));
            }
            deepest = n.parent;
        }
        if out.is_empty() {
            out.push(offsets(self.scan.b, at, at));
        }
        out
    }
}
pub fn selection_ranges(
    b: &PieceTree,
    positions: &[usize],
    keep: impl Fn() -> bool,
) -> Option<Vec<Vec<Range>>> {
    let mut sorted = positions.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut parser = Parser {
        scan: Scanner {
            b,
            block: vec![],
            origin: 0,
            keep: &keep,
        },
        token: Lexeme {
            kind: Token::Eof,
            start: 0,
            end: 0,
        },
        nodes: vec![],
        positions: sorted,
    };
    parser.parse();
    keep().then(|| positions.iter().map(|&at| parser.ranges(at)).collect())
}
