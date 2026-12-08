use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// What huss does with an edit of one file, decided without building anything
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Unchanged,
    Body,
    Adds,
    ConstOrMacro,
    Layout,
    NewFile,
    Restart(String),
}

impl Verdict {
    pub fn swaps(&self) -> bool {
        !matches!(self, Verdict::Restart(_))
    }

    pub fn name(&self) -> String {
        match self {
            Verdict::Unchanged => "unchanged".into(),
            Verdict::Body => "swap: function body".into(),
            Verdict::Adds => "swap: items added or removed".into(),
            Verdict::ConstOrMacro => "swap: constant or macro".into(),
            Verdict::Layout => "swap: type or trait layout".into(),
            Verdict::NewFile => "swap: new file".into(),
            Verdict::Restart(why) => format!("restart: {why}"),
        }
    }
}

/// Why an edit that changes the skeleton of a file is not something a swap carries, or the names
/// of the constants, macros, types and traits it changes
pub(crate) fn why_not(old: &str, new: &str) -> Result<Vec<String>, String> {
    let (a, b) = (huss_transform::items(old), huss_transform::items(new));
    if a.is_empty() || b.is_empty() {
        return Err("the file has no item list".into());
    }
    let mut removed = a.clone();
    let mut added = Vec::new();
    for x in &b {
        match removed.iter().position(|y| y == x) {
            Some(i) => {
                removed.swap_remove(i);
            }
            None => added.push(x.clone()),
        }
    }
    let kind = |s: &str| s.split_once('@').map(|(_, n)| n.chars().next().unwrap_or('o')).unwrap_or('o');
    let name = |s: &str| s.split_once('@').map(|(_, n)| n.to_string()).unwrap_or_default();
    removed.retain(|x| kind(x) != 'x');
    added.retain(|x| kind(x) != 'x');
    let kept: BTreeSet<String> = removed
        .iter()
        .filter(|x| matches!(kind(x), 'o' | 'c' | 'r' | 's' | 'T'))
        .map(|x| name(x))
        .filter(|n| added.iter().any(|y| matches!(kind(y), 'o' | 'c' | 'r' | 's' | 'T') && name(y) == *n))
        .collect();
    let mut changed = Vec::new();
    for n in &kept {
        if !matches!(n.chars().next(), Some('c' | 'r' | 's' | 'T')) {
            return Err(format!("a static or an alias changed ({n})"));
        }
        let bare = n.split_once(':').map(|(_, x)| x.to_string()).unwrap_or_default();
        changed.push(match n.chars().next() {
            Some('r') => format!("{bare}!"),
            Some('s' | 'T') => format!("@{bare}"),
            _ => bare,
        });
    }
    if removed.iter().any(|x| kind(x) == 't') {
        return Err("an impl of a trait was removed or changed".into());
    }
    if changed.iter().any(|n| n.starts_with('@')) {
        return Ok(changed);
    }
    let mut cold_new = huss_transform::cold(new);
    for h in huss_transform::cold(old) {
        match cold_new.iter().position(|x| *x == h) {
            Some(i) => {
                cold_new.swap_remove(i);
            }
            None => return Err("a function the swap does not carry was edited".into()),
        }
    }
    Ok(changed)
}

/// The text of a file as the build compiles it, with the marks of the swap in it
pub fn mirror(pkg: &str, unit: &str, text: &str) -> String {
    huss_transform::set_excluded(&[]);
    huss_transform::set_runtime("::huss_runtime");
    huss_transform::EVERYWHERE.store(true, std::sync::atomic::Ordering::Relaxed);
    huss_transform::GENERICS.store(true, std::sync::atomic::Ordering::Relaxed);
    huss_transform::set_tag(pkg);
    huss_transform::transform(text, Path::new("/nonexistent"), unit)
        .or_else(|| huss_transform::statics_only(text, unit))
        .unwrap_or_else(|| text.to_string())
}

/// What the files of a program say together: where values of a type can live and where names are used
#[derive(Default)]
pub struct Tree {
    fields: BTreeMap<String, BTreeSet<String>>,
    roots: BTreeSet<String>,
    public: BTreeSet<String>,
    outside: BTreeMap<String, BTreeMap<String, usize>>,
    pub files: usize,
}

pub fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name();
        if p.is_dir() {
            if !matches!(name.to_str(), Some("target" | ".git" | "node_modules" | ".yawn" | "dist")) {
                rs_files(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

impl Tree {
    pub fn of(unit: &str, text: &str) -> Tree {
        let mirrored = mirror("tree", unit, text);
        let mut t = Tree::default();
        let ty = huss_transform::types(&mirrored);
        for (k, v) in ty.fields {
            t.fields.entry(k).or_default().extend(v);
        }
        t.roots.extend(ty.roots);
        t.public.extend(ty.public);
        for (k, v) in huss_transform::outside(&mirrored) {
            *t.outside.entry(k).or_default().entry(unit.to_string()).or_default() += v;
        }
        t.files = 1;
        t
    }

    pub fn scan(root: &Path) -> Tree {
        let mut files = Vec::new();
        rs_files(root, &mut files);
        let parts = crate::report::par_map(&files, |f| {
            let text = std::fs::read_to_string(f).ok()?;
            let unit = f.strip_prefix(root).unwrap_or(f).to_string_lossy().replace('\\', "/");
            let mirrored = mirror("tree", &unit, &text);
            Some((unit, huss_transform::types(&mirrored), huss_transform::outside(&mirrored)))
        });
        let mut t = Tree::default();
        for (unit, ty, outside) in parts.into_iter().flatten() {
            for (k, v) in ty.fields {
                t.fields.entry(k).or_default().extend(v);
            }
            t.roots.extend(ty.roots);
            t.public.extend(ty.public);
            for (k, v) in outside {
                *t.outside.entry(k).or_default().entry(unit.clone()).or_default() += v;
            }
            t.files += 1;
        }
        t
    }
}

/// What huss would do with the edit of a file from `old` to `new`
pub fn classify(unit: &str, old: &str, new: &str, tree: &Tree) -> Verdict {
    if old == new {
        return Verdict::Unchanged;
    }
    let (om, nm) = (mirror("tree", unit, old), mirror("tree", unit, new));
    let marks = |t: &str| -> Vec<String> {
        t.lines()
            .filter(|l| l.starts_with(huss_transform::SKELETON) || l.starts_with(huss_transform::SIGS))
            .map(str::to_string)
            .collect()
    };
    let (a, b) = (marks(&om), marks(&nm));
    if a.is_empty() {
        return Verdict::Restart("the file is not one the swap tracks".into());
    }
    let changed = if a == b { Vec::new() } else {
        match why_not(&om, &nm) {
            Ok(c) => c.into_iter().map(|n| n.strip_prefix('+').map(|s| format!("@{s}")).unwrap_or(n)).collect(),
            Err(why) => return Verdict::Restart(why),
        }
    };
    if changed.is_empty() {
        return if a == b { Verdict::Body } else { Verdict::Adds };
    }
    let seeds: BTreeSet<String> =
        changed.iter().filter_map(|n| n.strip_prefix('@').map(str::to_string)).collect();
    if !seeds.is_empty() {
        let mut touched = seeds.clone();
        loop {
            let before = touched.len();
            for (name, inside) in &tree.fields {
                if inside.iter().any(|i| touched.contains(i)) {
                    touched.insert(name.clone());
                }
            }
            if touched.len() == before {
                break;
            }
        }
        let mut alive = tree.roots.clone();
        loop {
            let before = alive.len();
            for n in alive.clone() {
                if let Some(inside) = tree.fields.get(&n) {
                    alive.extend(inside.iter().cloned());
                }
            }
            if alive.len() == before {
                break;
            }
        }
        if let Some(held) = touched.iter().find(|n| alive.contains(*n)) {
            return Verdict::Restart(format!("a type is held by a static or by the state of the app ({held})"));
        }
        return Verdict::Layout;
    }
    for n in &changed {
        let bare = n.trim_end_matches('!');
        let public = new.contains(&format!("pub const {bare}")) || new.contains(&format!("pub(crate) const {bare}")) || new.contains(&format!("macro_export"));
        let used: usize = tree
            .outside
            .get(bare)
            .map(|files| files.iter().filter(|(u, _)| public || u.as_str() == unit).map(|(_, c)| *c).sum())
            .unwrap_or(0);
        if used > 1 {
            return Verdict::Restart(format!("a constant or macro is named outside swapped bodies ({n})"));
        }
    }
    Verdict::ConstOrMacro
}

/// A manifest or a build script without what does not change the build: comments and blank lines
pub fn meaningful(path: &Path, text: &str) -> String {
    let toml = path.extension().is_some_and(|e| e == "toml");
    let mut out = String::new();
    for line in text.lines() {
        let mut line = line.trim();
        if toml {
            if !line.contains('"') && !line.contains('\'') {
                line = line.split('#').next().unwrap_or("").trim();
            }
        } else if line.starts_with("//") {
            continue;
        }
        if line.is_empty() {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}
