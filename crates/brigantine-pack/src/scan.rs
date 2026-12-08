//! Finds the data files a pack loads, without running its Lua.
//!
//! A pack's `scripts/init.lua` pulls in its JSON through calls such as
//! `Tracker:AddItems("items/items.json")`, often from other scripts loaded
//! with `ScriptHost:LoadScript` or `require`. Until the Lua runtime exists
//! (milestone 3) this follows those calls statically, in source order, for
//! calls whose argument is a plain string literal. Anything computed is
//! reported as a warning.

use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadKind {
    Items,
    Maps,
    Locations,
    Layouts,
    Classes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadCall {
    pub kind: LoadKind,
    pub path: String,
}

#[derive(Debug, Default)]
pub struct LoadPlan {
    pub calls: Vec<LoadCall>,
    pub warnings: Vec<String>,
}

const CALLS: &[(&str, Option<LoadKind>)] = &[
    ("Tracker:AddItems", Some(LoadKind::Items)),
    ("Tracker:AddMaps", Some(LoadKind::Maps)),
    ("Tracker:AddLocations", Some(LoadKind::Locations)),
    ("Tracker:AddLayouts", Some(LoadKind::Layouts)),
    ("Tracker:AddClasses", Some(LoadKind::Classes)),
    ("ScriptHost:LoadScript", None),
    ("require", None),
];

/// Follows the load calls from `scripts/init.lua`. `read` returns a script's
/// text by pack-relative path (with variant overrides already applied).
pub fn plan(read: &dyn Fn(&str) -> Option<String>) -> LoadPlan {
    let mut plan = LoadPlan::default();
    let mut seen = HashSet::new();
    visit("scripts/init.lua", read, &mut plan, &mut seen);
    plan
}

fn visit(path: &str, read: &dyn Fn(&str) -> Option<String>, plan: &mut LoadPlan, seen: &mut HashSet<String>) {
    if !seen.insert(path.to_owned()) {
        return;
    }
    let Some(text) = read(path) else {
        plan.warnings.push(format!("{path}: script not found"));
        return;
    };
    for call in find_calls(&text) {
        let line = call.line;
        match (call.kind, call.arg) {
            (Some(kind), Some(arg)) => plan.calls.push(LoadCall { kind, path: arg }),
            (None, Some(arg)) if call.name == "require" => match require_candidates(&arg)
                .into_iter()
                .find(|c| read(c).is_some())
            {
                Some(found) => visit(&found, read, plan, seen),
                None => plan.warnings.push(format!("{path}:{line}: require(\"{arg}\") not found")),
            },
            (None, Some(arg)) => visit(&arg, read, plan, seen),
            (_, None) => plan.warnings.push(format!(
                "{path}:{line}: {} with a computed argument was skipped",
                call.name
            )),
        }
    }
}

/// Where `require("a.b")` looks, in order.
fn require_candidates(module: &str) -> Vec<String> {
    let m = module.replace('.', "/");
    vec![
        format!("scripts/{m}.lua"),
        format!("scripts/{m}/init.lua"),
        format!("{m}.lua"),
        format!("{m}/init.lua"),
    ]
}

struct Call {
    name: &'static str,
    kind: Option<LoadKind>,
    arg: Option<String>,
    line: usize,
}

/// Lua source reduced to code and string literals: comments removed, each
/// string literal replaced by a marker so call names inside strings are not
/// matched.
fn find_calls(src: &str) -> Vec<Call> {
    let tokens = tokenize(src);
    let mut out = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        let Tok::Code(code, line) = t else { continue };
        for &(name, kind) in CALLS {
            let mut from = 0;
            while let Some(pos) = code[from..].find(name) {
                let start = from + pos;
                let end = start + name.len();
                from = end;
                // Whole identifier only (`myrequire` is not `require`).
                let before = code[..start].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == ':') {
                    continue;
                }
                let rest = &code[end..];
                let rest_trim = rest.trim();
                if rest_trim.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let line = *line + code[..start].matches('\n').count();
                // The argument: `("lit")`, `"lit"` or `("lit" .. x)`.
                let arg = if rest_trim.is_empty() || rest_trim == "(" {
                    match tokens.get(i + 1) {
                        Some(Tok::Str(s)) => {
                            let after = tokens.get(i + 2);
                            let closes = match after {
                                Some(Tok::Code(c, _)) => {
                                    let c = c.trim_start();
                                    if rest_trim == "(" { c.starts_with(')') } else { !c.starts_with("..") }
                                }
                                None => true,
                                _ => false,
                            };
                            closes.then(|| s.clone())
                        }
                        _ => None,
                    }
                } else {
                    None
                };
                // Only a call at the very end of a code chunk can take the
                // following string token as its argument.
                out.push((i, start, Call { name, kind, arg, line }));
            }
        }
    }
    out.sort_by_key(|(chunk, pos, _)| (*chunk, *pos));
    out.into_iter().map(|(_, _, c)| c).collect()
}

#[derive(Debug)]
enum Tok {
    Code(String, usize),
    Str(String),
}

fn tokenize(src: &str) -> Vec<Tok> {
    let chars: Vec<char> = src.chars().collect();
    let mut toks = Vec::new();
    let mut code = String::new();
    let mut code_line = 1;
    let mut line = 1;
    let mut i = 0;
    let flush = |code: &mut String, toks: &mut Vec<Tok>, code_line: usize| {
        toks.push(Tok::Code(std::mem::take(code), code_line));
    };
    while i < chars.len() {
        let c = chars[i];
        // Comments.
        if c == '-' && chars.get(i + 1) == Some(&'-') {
            i += 2;
            if let Some(level) = long_bracket(&chars, i) {
                let (end, lines) = skip_long(&chars, i, level);
                line += lines;
                for _ in 0..lines {
                    code.push('\n');
                }
                i = end;
            } else {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            continue;
        }
        // Strings.
        if c == '"' || c == '\'' {
            flush(&mut code, &mut toks, code_line);
            let mut s = String::new();
            i += 1;
            while i < chars.len() && chars[i] != c && chars[i] != '\n' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    s.push(match chars[i] {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                } else {
                    s.push(chars[i]);
                }
                i += 1;
            }
            i += 1;
            toks.push(Tok::Str(s));
            code_line = line;
            continue;
        }
        if c == '[' {
            if let Some(level) = long_bracket(&chars, i) {
                flush(&mut code, &mut toks, code_line);
                let open = i + level + 2;
                let (end, lines) = skip_long(&chars, i, level);
                let close = end.saturating_sub(level + 2);
                toks.push(Tok::Str(chars[open.min(close)..close].iter().collect()));
                line += lines;
                code_line = line;
                i = end;
                continue;
            }
        }
        if c == '\n' {
            line += 1;
        }
        code.push(c);
        i += 1;
    }
    flush(&mut code, &mut toks, code_line);
    toks
}

/// At `[` followed by `=`* and `[`, the number of `=`.
fn long_bracket(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i) != Some(&'[') {
        return None;
    }
    let mut j = i + 1;
    while chars.get(j) == Some(&'=') {
        j += 1;
    }
    (chars.get(j) == Some(&'[')).then_some(j - i - 1)
}

/// Skips a long bracket starting at `i`; returns the index after it and the
/// newlines inside.
fn skip_long(chars: &[char], i: usize, level: usize) -> (usize, usize) {
    let close: Vec<char> = std::iter::once(']')
        .chain(std::iter::repeat_n('=', level))
        .chain(std::iter::once(']'))
        .collect();
    let mut j = i + level + 2;
    let mut lines = 0;
    while j < chars.len() {
        if chars[j..].starts_with(&close) {
            return (j + close.len(), lines);
        }
        if chars[j] == '\n' {
            lines += 1;
        }
        j += 1;
    }
    (chars.len(), lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn run(files: &[(&str, &str)]) -> LoadPlan {
        let map: HashMap<String, String> = files.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        plan(&|p| map.get(p).cloned())
    }

    fn paths(p: &LoadPlan) -> Vec<(LoadKind, &str)> {
        p.calls.iter().map(|c| (c.kind, c.path.as_str())).collect()
    }

    #[test]
    fn follows_scripts_in_order() {
        let p = run(&[
            (
                "scripts/init.lua",
                "-- Tracker:AddItems(\"commented.json\")\nTracker:AddItems(\"items/items.json\")\nScriptHost:LoadScript(\"scripts/locs.lua\")\nrequire \"lib.more\"\nTracker:AddLayouts('layouts/tracker.json')\n--[[ Tracker:AddMaps(\"no.json\") ]]\nprint(\"Tracker:AddMaps('x.json')\")",
            ),
            ("scripts/locs.lua", "Tracker:AddMaps ( \"maps/maps.json\" )\nTracker:AddLocations(\"locations/a.json\")"),
            ("scripts/lib/more.lua", "Tracker:AddLocations([[locations/b.json]])"),
        ]);
        assert_eq!(
            paths(&p),
            vec![
                (LoadKind::Items, "items/items.json"),
                (LoadKind::Maps, "maps/maps.json"),
                (LoadKind::Locations, "locations/a.json"),
                (LoadKind::Locations, "locations/b.json"),
                (LoadKind::Layouts, "layouts/tracker.json"),
            ]
        );
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    }

    #[test]
    fn warns_on_computed_paths() {
        let p = run(&[(
            "scripts/init.lua",
            "for _, f in ipairs(files) do Tracker:AddLocations(\"locations/\" .. f) end\nTracker:AddItems(path)",
        )]);
        assert!(p.calls.is_empty());
        assert_eq!(p.warnings.len(), 2, "{:?}", p.warnings);
    }

    #[test]
    fn loads_each_script_once() {
        let p = run(&[
            ("scripts/init.lua", "ScriptHost:LoadScript(\"scripts/a.lua\")\nScriptHost:LoadScript(\"scripts/a.lua\")"),
            ("scripts/a.lua", "Tracker:AddItems(\"i.json\")"),
        ]);
        assert_eq!(p.calls.len(), 1);
    }
}
