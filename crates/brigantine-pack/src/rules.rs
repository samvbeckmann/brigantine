//! Access and visibility rules: parsing and evaluation.
//!
//! A rule list is an OR of alternatives; each alternative is an AND of
//! terms. Terms are item codes (`code`, `code:3`), Lua calls (`$f|a|b`,
//! `$f|a:2`), accessibility-level calls (`^$f|a`) and references to other
//! sections or locations (`@Location/Section`). A term in `[...]` is
//! optional (missing it means sequence break); terms in `{...}` make the
//! alternative checkable but not collectible ("inspect"). Brackets may span
//! several comma-separated terms.

use serde_json::Value;

/// PopTracker's accessibility levels.
pub mod level {
    pub const NONE: u8 = 0;
    pub const PARTIAL: u8 = 1;
    pub const INSPECT: u8 = 3;
    pub const SEQUENCE_BREAK: u8 = 5;
    pub const NORMAL: u8 = 6;
    pub const CLEARED: u8 = 7;
}
use level::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    Plain,
    Optional,
    Inspect,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Atom {
    /// An item code needing at least `count`.
    Code { code: String, count: i64 },
    /// A Lua function. With `as_level`, its result is an accessibility level.
    Func { name: String, args: Vec<String>, count: i64, as_level: bool },
    /// Another section's or location's accessibility.
    Ref(String),
    /// `{}` or `[]` with nothing inside.
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub atom: Atom,
    pub wrap: Wrap,
}

/// One OR'ed rule list. No alternatives means always accessible.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rules {
    pub alts: Vec<Vec<Term>>,
}

/// What a Lua rule function returned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CallResult {
    Bool(bool),
    Number(f64),
    Nil,
}

/// What evaluation needs from the tracker.
pub trait Resolver {
    fn count(&mut self, code: &str) -> i64;
    fn call(&mut self, name: &str, args: &[String]) -> CallResult;
    fn reference(&mut self, path: &str) -> u8;
}

impl Rules {
    pub fn is_empty(&self) -> bool {
        self.alts.is_empty()
    }

    /// Parses a rules value: an array whose entries are comma-separated
    /// strings or arrays of terms, or a single string.
    pub fn parse(v: &[Value]) -> Self {
        let mut alts = Vec::new();
        for alt in v {
            let pieces: Vec<String> = match alt {
                Value::String(s) => s.split(',').map(str::to_owned).collect(),
                Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
                _ => continue,
            };
            alts.push(parse_alt(&pieces));
        }
        Rules { alts }
    }

    /// The best level any alternative reaches.
    pub fn eval(&self, r: &mut dyn Resolver) -> u8 {
        if self.alts.is_empty() {
            return NORMAL;
        }
        let mut best = NONE;
        for alt in &self.alts {
            best = best.max(eval_alt(alt, r));
            if best == NORMAL {
                break;
            }
        }
        best
    }
}

fn parse_alt(pieces: &[String]) -> Vec<Term> {
    let mut out = Vec::new();
    let mut open: Option<Wrap> = None;
    for raw in pieces {
        let mut t = raw.trim();
        let mut wrap = open.unwrap_or(Wrap::Plain);
        if open.is_none() {
            if let Some(rest) = t.strip_prefix('[') {
                wrap = Wrap::Optional;
                open = Some(wrap);
                t = rest;
            } else if let Some(rest) = t.strip_prefix('{') {
                wrap = Wrap::Inspect;
                open = Some(wrap);
                t = rest;
            }
        }
        let closer = match open {
            Some(Wrap::Optional) => Some(']'),
            Some(Wrap::Inspect) => Some('}'),
            _ => None,
        };
        if let Some(c) = closer {
            if let Some(rest) = t.trim_end().strip_suffix(c) {
                t = rest;
                open = None;
            }
        }
        let t = t.trim();
        let atom = if t.is_empty() {
            if wrap == Wrap::Plain {
                continue;
            }
            Atom::Empty
        } else {
            parse_atom(t)
        };
        out.push(Term { atom, wrap });
    }
    out
}

/// Splits a trailing `:N` count off.
fn split_count(t: &str) -> (&str, Option<i64>) {
    if let Some((head, tail)) = t.rsplit_once(':') {
        if let Ok(n) = tail.trim().parse::<i64>() {
            return (head, Some(n));
        }
    }
    (t, None)
}

fn parse_atom(t: &str) -> Atom {
    let (body, as_level) = match t.strip_prefix('^') {
        Some(rest) => (rest, true),
        None => (t, false),
    };
    if let Some(rest) = body.strip_prefix('$') {
        let (call, count) = split_count(rest);
        let mut parts = call.split('|');
        let name = parts.next().unwrap_or_default().trim().to_owned();
        let args = parts.map(str::to_owned).collect();
        return Atom::Func { name, args, count: count.unwrap_or(1), as_level };
    }
    if let Some(rest) = body.strip_prefix('@') {
        return Atom::Ref(rest.to_owned());
    }
    let (code, count) = split_count(body);
    Atom::Code { code: code.trim().to_owned(), count: count.unwrap_or(1) }
}

/// One term's own level, ignoring how it is wrapped.
pub(crate) fn eval_atom(a: &Atom, r: &mut dyn Resolver) -> u8 {
    match a {
        Atom::Empty => NORMAL,
        Atom::Code { code, count } => {
            if r.count(code) >= *count { NORMAL } else { NONE }
        }
        Atom::Ref(path) => r.reference(path),
        Atom::Func { name, args, count, as_level } => match r.call(name, args) {
            CallResult::Bool(b) => {
                if b { NORMAL } else { NONE }
            }
            CallResult::Nil => NONE,
            CallResult::Number(n) => {
                if *as_level {
                    (n.max(0.0) as u8).min(NORMAL)
                } else if n >= *count as f64 && n > 0.0 {
                    NORMAL
                } else {
                    NONE
                }
            }
        },
    }
}

fn eval_alt(alt: &[Term], r: &mut dyn Resolver) -> u8 {
    let mut lvl = NORMAL;
    for t in alt {
        lvl = fold_term(lvl, t.wrap, eval_atom(&t.atom, r));
        if lvl == NONE {
            break;
        }
    }
    lvl
}

/// An alternative's level so far, `lvl`, after one more term at level `l`.
pub fn fold_term(lvl: u8, wrap: Wrap, l: u8) -> u8 {
    match wrap {
        Wrap::Plain => lvl.min(l),
        Wrap::Optional => lvl.min(l.max(SEQUENCE_BREAK)),
        Wrap::Inspect => lvl.min(if l == NONE { NONE } else { INSPECT }),
    }
}

/// Combines the levels of several sections into one for a pin or a
/// location: all equal gives that level; a mix of reachable and not gives
/// Partial; otherwise the best.
pub fn combine(levels: impl IntoIterator<Item = u8>) -> Option<u8> {
    let mut min = u8::MAX;
    let mut max = 0;
    let mut any = false;
    for l in levels {
        any = true;
        min = min.min(l);
        max = max.max(l);
    }
    if !any {
        return None;
    }
    Some(if min == max {
        max
    } else if min == NONE {
        PARTIAL
    } else {
        max
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    struct Fake {
        counts: HashMap<&'static str, i64>,
        refs: HashMap<&'static str, u8>,
    }
    impl Resolver for Fake {
        fn count(&mut self, code: &str) -> i64 {
            self.counts.get(code).copied().unwrap_or(0)
        }
        fn call(&mut self, name: &str, args: &[String]) -> CallResult {
            match name {
                "yes" => CallResult::Bool(true),
                "no" => CallResult::Bool(false),
                "num" => CallResult::Number(args[0].parse().unwrap()),
                _ => CallResult::Nil,
            }
        }
        fn reference(&mut self, path: &str) -> u8 {
            self.refs.get(path).copied().unwrap_or(NONE)
        }
    }

    fn fake() -> Fake {
        Fake {
            counts: HashMap::from([("bow", 1), ("key", 2)]),
            refs: HashMap::from([("Cave/Chest", SEQUENCE_BREAK)]),
        }
    }

    fn lvl(v: Value) -> u8 {
        Rules::parse(v.as_array().unwrap()).eval(&mut fake())
    }

    #[test]
    fn parses_terms() {
        let r = Rules::parse(&[json!("[a, b], {c}, $f|x|y:2, ^$g, @L/S, key:3")]);
        let a = &r.alts[0];
        assert_eq!(a.len(), 7);
        assert_eq!(a[0].wrap, Wrap::Optional);
        assert_eq!(a[1], Term { atom: Atom::Code { code: "b".into(), count: 1 }, wrap: Wrap::Optional });
        assert_eq!(a[2].wrap, Wrap::Inspect);
        assert_eq!(a[3].atom, Atom::Func { name: "f".into(), args: vec!["x".into(), "y".into()], count: 2, as_level: false });
        assert!(matches!(&a[4].atom, Atom::Func { as_level: true, .. }));
        assert_eq!(a[5].atom, Atom::Ref("L/S".into()));
        assert_eq!(a[6].atom, Atom::Code { code: "key".into(), count: 3 });
    }

    #[test]
    fn evaluates_levels() {
        assert_eq!(lvl(json!([])), NORMAL);
        assert_eq!(lvl(json!(["bow"])), NORMAL);
        assert_eq!(lvl(json!(["hookshot"])), NONE);
        assert_eq!(lvl(json!(["hookshot", "bow"])), NORMAL); // OR
        assert_eq!(lvl(json!(["bow, key:2"])), NORMAL);
        assert_eq!(lvl(json!(["bow, key:3"])), NONE);
        assert_eq!(lvl(json!(["bow, [hookshot]"])), SEQUENCE_BREAK);
        assert_eq!(lvl(json!(["{bow}"])), INSPECT);
        assert_eq!(lvl(json!(["{}"])), INSPECT);
        assert_eq!(lvl(json!(["{hookshot}"])), NONE);
        assert_eq!(lvl(json!(["$yes"])), NORMAL);
        assert_eq!(lvl(json!(["$no"])), NONE);
        assert_eq!(lvl(json!(["$num|3:2"])), NORMAL);
        assert_eq!(lvl(json!(["$num|1:2"])), NONE);
        assert_eq!(lvl(json!(["^$num|5"])), SEQUENCE_BREAK);
        assert_eq!(lvl(json!(["@Cave/Chest"])), SEQUENCE_BREAK);
        assert_eq!(lvl(json!(["$missing"])), NONE);
        // An inspect alternative loses to a full one.
        assert_eq!(lvl(json!(["{}", "bow"])), NORMAL);
        // Terms given as an array keep their commas.
        assert_eq!(Rules::parse(&[json!(["$f|a,b"])]).alts[0].len(), 1);
    }

    #[test]
    fn combines() {
        assert_eq!(combine([NORMAL, NORMAL]), Some(NORMAL));
        assert_eq!(combine([NORMAL, NONE]), Some(PARTIAL));
        assert_eq!(combine([SEQUENCE_BREAK, NORMAL]), Some(NORMAL));
        assert_eq!(combine([]), None);
    }
}
