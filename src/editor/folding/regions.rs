// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// src/vs/editor/contrib/folding/browser/foldingRanges.ts
use serde::{Deserialize, Serialize};

pub const MAX_REGIONS: usize = u16::MAX as usize;
pub const MAX_LINE: usize = 0x00ff_ffff;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
#[repr(u8)]
pub enum FoldSource {
    #[default]
    Provider,
    UserDefined,
    Recovered,
}
impl From<FoldSource> for u8 {
    fn from(s: FoldSource) -> Self {
        s as u8
    }
}
impl TryFrom<u8> for FoldSource {
    type Error = &'static str;
    fn try_from(n: u8) -> Result<Self, Self::Error> {
        match n {
            0 => Ok(Self::Provider),
            1 => Ok(Self::UserDefined),
            2 => Ok(Self::Recovered),
            _ => Err("unknown fold source"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoldRange {
    #[serde(rename = "startLineNumber")]
    pub start: usize,
    #[serde(rename = "endLineNumber")]
    pub end: usize,
    #[serde(rename = "isCollapsed")]
    pub collapsed: bool,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub source: FoldSource,
}
impl FoldRange {
    pub fn provider(start: usize, end: usize) -> Self {
        Self {
            start,
            end,
            kind: None,
            source: FoldSource::Provider,
            collapsed: false,
        }
    }
}
#[derive(Default, Clone)]
struct BitField(Vec<u32>);
impl BitField {
    fn new(size: usize) -> Self {
        Self(vec![0; size.div_ceil(32)])
    }
    fn get(&self, i: usize) -> bool {
        self.0[i / 32] & (1 << (i % 32)) != 0
    }
    fn set(&mut self, i: usize, value: bool) {
        let mask = 1 << (i % 32);
        let word = &mut self.0[i / 32];
        if value {
            *word |= mask
        } else {
            *word &= !mask
        }
    }
}
#[derive(Default, Clone)]
pub struct FoldingRegions {
    starts: Vec<u32>,
    ends: Vec<u32>,
    types: Option<Vec<Option<String>>>,
    collapsed: BitField,
    user: BitField,
    recovered: BitField,
}
impl FoldingRegions {
    pub fn from_ranges(ranges: &[FoldRange]) -> Result<Self, &'static str> {
        if ranges.len() > MAX_REGIONS {
            return Err("too many folding regions");
        }
        let mut stack = Vec::new();
        let mut result = Self {
            starts: Vec::with_capacity(ranges.len()),
            ends: Vec::with_capacity(ranges.len()),
            types: ranges
                .iter()
                .any(|r| r.kind.as_ref().is_some_and(|t| !t.is_empty()))
                .then(|| ranges.iter().map(|r| r.kind.clone()).collect()),
            collapsed: BitField::new(ranges.len()),
            user: BitField::new(ranges.len()),
            recovered: BitField::new(ranges.len()),
        };
        for (i, r) in ranges.iter().enumerate() {
            if r.start > MAX_LINE || r.end > MAX_LINE {
                return Err("fold line exceeds 24 bits");
            }
            while let Some(&p) = stack.last() {
                if result.start(p) <= r.start && result.end(p) >= r.end {
                    break;
                }
                stack.pop();
            }
            let parent = stack.last().copied().unwrap_or(MAX_REGIONS) as u32;
            result.starts.push(r.start as u32 | ((parent & 0xff) << 24));
            result.ends.push(r.end as u32 | ((parent & 0xff00) << 16));
            result.set_collapsed(i, r.collapsed);
            result.set_source(i, r.source);
            stack.push(i);
        }
        Ok(result)
    }
    pub fn len(&self) -> usize {
        self.starts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }
    pub fn start(&self, i: usize) -> usize {
        self.starts[i] as usize & MAX_LINE
    }
    pub fn end(&self, i: usize) -> usize {
        self.ends[i] as usize & MAX_LINE
    }
    pub fn parent(&self, i: usize) -> Option<usize> {
        let p = ((self.starts[i] >> 24) | ((self.ends[i] >> 16) & 0xff00)) as usize;
        (p != MAX_REGIONS).then_some(p)
    }
    pub fn collapsed(&self, i: usize) -> bool {
        self.collapsed.get(i)
    }
    pub fn has_type(&self, kind: &str) -> bool {
        self.types
            .as_ref()
            .is_some_and(|types| types.iter().any(|t| t.as_deref() == Some(kind)))
    }
    pub fn set_collapsed_all_of_type(&mut self, kind: &str, state: bool) -> bool {
        let mut found = false;
        for i in 0..self.len() {
            if self.kind(i) == Some(kind) {
                self.set_collapsed(i, state);
                found = true;
            }
        }
        found
    }
    pub fn set_collapsed(&mut self, i: usize, c: bool) {
        self.collapsed.set(i, c)
    }
    pub fn source(&self, i: usize) -> FoldSource {
        if self.user.get(i) {
            FoldSource::UserDefined
        } else if self.recovered.get(i) {
            FoldSource::Recovered
        } else {
            FoldSource::Provider
        }
    }
    pub fn set_source(&mut self, i: usize, s: FoldSource) {
        self.user.set(i, s == FoldSource::UserDefined);
        self.recovered.set(i, s == FoldSource::Recovered);
    }
    pub fn kind(&self, i: usize) -> Option<&str> {
        self.types.as_ref()?.get(i)?.as_deref()
    }
    pub fn range(&self, i: usize) -> FoldRange {
        FoldRange {
            start: self.start(i),
            end: self.end(i),
            kind: self.kind(i).map(str::to_owned),
            collapsed: self.collapsed(i),
            source: self.source(i),
        }
    }
    pub fn ranges(&self) -> impl Iterator<Item = FoldRange> + '_ {
        (0..self.len()).map(|i| self.range(i))
    }
    pub fn find(&self, line: usize) -> Option<usize> {
        let mut i = self
            .starts
            .partition_point(|&s| s as usize & MAX_LINE <= line)
            .checked_sub(1)?;
        loop {
            if self.end(i) >= line {
                return Some(i);
            }
            i = self.parent(i)?;
        }
    }
    pub fn at_header(&self, line: usize) -> Option<usize> {
        self.find(line).filter(|&i| self.start(i) == line)
    }
}

pub fn sanitize_and_merge(
    provided: &[FoldRange],
    previous: &[FoldRange],
    max_line: usize,
    selected: &[usize],
) -> Vec<FoldRange> {
    let (mut a, mut b) = (0, 0);
    let mut stack: Vec<usize> = vec![];
    let mut last_start = 0;
    let mut out = vec![];
    while a < provided.len() || b < previous.len() {
        let next = if previous
            .get(b)
            .is_some_and(|old| provided.get(a).is_none_or(|new| new.start >= old.start))
        {
            let old = &previous[b];
            b += 1;
            if let Some(new) = provided.get(a).filter(|r| r.start == old.start) {
                a += 1;
                if old.source == FoldSource::UserDefined {
                    old.clone()
                } else {
                    let mut r = new.clone();
                    r.source = FoldSource::Provider;
                    r.collapsed = old.collapsed
                        && (r.end == old.end
                            || !selected
                                .iter()
                                .any(|&l| r.start < l && l <= r.end.saturating_add(1)));
                    r
                }
            } else {
                let mut r = old.clone();
                if r.collapsed && r.source == FoldSource::Provider {
                    r.source = FoldSource::Recovered;
                }
                r
            }
        } else {
            let new = &provided[a];
            a += 1;
            if previous[b..]
                .iter()
                .take_while(|r| r.start <= new.end)
                .any(|r| r.source == FoldSource::UserDefined && r.end > new.end)
            {
                continue;
            }
            new.clone()
        };
        while stack.last().is_some_and(|&end| end < next.start) {
            stack.pop();
        }
        if next.end > next.start
            && next.start > last_start
            && next.end <= max_line
            && stack.last().is_none_or(|&end| end >= next.end)
        {
            last_start = next.start;
            stack.push(next.end);
            out.push(next);
        }
    }
    out
}
