//! Tier A: the fine-channel atlas loads of a fragment, counted statically in the product terrain module (REND-079, TEST-225). A fragment entry's count is the number of
//! `textureLoad(atlas, ...)` sites it reaches, each function counted once per call site: the bound is 8 loads for a node that blends its own cells with its parent's quadrant
//! (inside the morph band of level 11) and 4 for every other node, so the atlas is read once per fragment and the quadrant read only by a blending node.

use std::collections::BTreeMap;

/// The functions of a WGSL module: name -> body (the text between the braces of its definition), comments removed.
fn functions(source: &str) -> BTreeMap<String, String> {
    let code: String = source.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    let mut out = BTreeMap::new();
    let mut rest = code.as_str();
    while let Some(at) = rest.find("fn ") {
        let before_ok = at == 0 || !rest.as_bytes()[at - 1].is_ascii_alphanumeric() && rest.as_bytes()[at - 1] != b'_';
        let after = &rest[at + 3..];
        let name: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let Some(open) = after.find('{') else { break };
        if !before_ok || name.is_empty() || !after[name.len()..].trim_start().starts_with('(') {
            rest = &rest[at + 3..];
            continue;
        }
        let mut depth = 0usize;
        let mut end = open;
        for (i, ch) in after[open..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.insert(name, after[open + 1..end].to_string());
        rest = &after[end..];
    }
    out
}

/// The calls a body makes to the module's functions, one entry per call site.
fn calls(body: &str, names: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &body[start..i];
            let prev_ok = start == 0 || bytes[start - 1] != b'.';
            if prev_ok && body[i..].trim_start().starts_with('(') && names.contains_key(word) {
                out.push(word.to_string());
            }
        } else {
            i += 1;
        }
    }
    out
}

/// The atlas loads `f` reaches, counting each call site once, without the functions of `skip`.
fn loads(f: &str, fns: &BTreeMap<String, String>, skip: &[&str], depth: usize) -> usize {
    assert!(depth < 64, "a call cycle through {f}");
    let body = &fns[f];
    let own = body.matches("textureLoad(atlas,").count();
    own + calls(body, fns).iter().filter(|c| !skip.contains(&c.as_str())).map(|c| loads(c, fns, skip, depth + 1)).sum::<usize>()
}

/// The fragment entries of a module.
fn fragment_entries(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = source.lines().peekable();
    while let Some(l) = lines.next() {
        if l.trim_start().starts_with("@fragment") {
            let sig = if l.contains("fn ") { l.to_string() } else { lines.next().unwrap_or("").to_string() };
            let name: String =
                sig.split("fn ").nth(1).unwrap_or("").chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            out.push(name);
        }
    }
    out
}

// spec: REND-079, TEST-225
#[test]
fn the_counter_counts_each_call_site_once_and_skips_what_it_is_told() {
    let src = "fn a() { textureLoad(atlas, p, 0); textureLoad(atlas, q, 0); }\nfn b() { a(); a(); }\nfn c() { b(); x.a(); }\n@fragment\nfn fs() { c(); a(); }\n";
    let fns = functions(src);
    assert_eq!(loads("a", &fns, &[], 0), 2);
    assert_eq!(loads("b", &fns, &[], 0), 4, "two call sites of a");
    assert_eq!(loads("c", &fns, &[], 0), 4, "a method call is not a call of the module's function");
    assert_eq!(loads("fs", &fns, &[], 0), 6);
    assert_eq!(loads("fs", &fns, &["a"], 0), 0);
    assert_eq!(fragment_entries(src), ["fs"]);
}

// spec: REND-079, TEST-225
#[test]
fn a_fragment_reads_the_atlas_at_most_once_eight_loads_in_the_level_11_band_and_four_elsewhere() {
    // The terrain module and the terrain module with the atmosphere's lit entry (`fs_lit_atmo_view`, the numerics review's gap): every module that holds the atlas reads.
    let mut modules = vec![("compact-terrain".to_string(), planet_render::compact_terrain_shader(16))];
    modules.extend(
        planet_render::atmosphere_shaders().into_iter().filter(|(_, s)| s.contains("fn atlas_cells(")).map(|(n, s)| (n.to_string(), s)),
    );
    assert!(
        modules.len() >= 2,
        "the atmosphere's terrain module holds the atlas reads too: {:?}",
        modules.iter().map(|m| &m.0).collect::<Vec<_>>()
    );
    let mut entries_seen = Vec::new();
    for (name, src) in &modules {
        entries_seen.extend(count_module(name, src));
    }
    // The atmosphere's lit entry is `fs_lit_atmo` (it calls `fs_lit_atmo_view`).
    assert!(entries_seen.iter().any(|e| e == "fs_lit_atmo"), "the atmosphere's lit entry is counted: {entries_seen:?}");
}

/// The bound for one module: its fragment entries that read the atlas (returned by name).
fn count_module(name: &str, src: &str) -> Vec<String> {
    let fns = functions(src);
    assert!(
        fns.contains_key("atlas_read") && fns.contains_key("atlas_quadrant") && fns.contains_key("atlas_cells"),
        "the atlas reads of STRM-090"
    );
    assert_eq!(loads("atlas_read", &fns, &[], 0), 4, "{name}: the own cells: four texels");
    assert_eq!(loads("atlas_quadrant", &fns, &[], 0), 4, "{name}: the parent's quadrant: four texels");
    let entries = fragment_entries(src);
    let reading: Vec<(String, usize, usize)> = entries
        .iter()
        .map(|e| (e.clone(), loads(e, &fns, &[], 0), loads(e, &fns, &["atlas_quadrant"], 0)))
        .filter(|(_, all, _)| *all > 0)
        .collect();
    assert!(!reading.is_empty(), "{name}: no fragment entry reads the atlas: {entries:?}");
    for (entry, all, without_quadrant) in &reading {
        assert_eq!(
            *all, 8,
            "{name} {entry}: {all} atlas loads per fragment in the level-11 band (bound 8: the atlas is read once per fragment)"
        );
        assert_eq!(*without_quadrant, 4, "{name} {entry}: {without_quadrant} atlas loads per fragment outside the band (bound 4)");
    }
    reading.into_iter().map(|r| r.0).collect()
}
