use crate::classify::{Tree, Verdict, classify, meaningful};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

struct Objects {
    child: std::process::Child,
    out: BufReader<std::process::ChildStdout>,
}

impl Objects {
    fn open(repo: &Path) -> std::io::Result<Objects> {
        let mut child = Command::new("git")
            .current_dir(repo)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let out = BufReader::new(child.stdout.take().expect("piped"));
        Ok(Objects { child, out })
    }

    fn get(&mut self, spec: &str) -> Option<String> {
        let stdin = self.child.stdin.as_mut()?;
        writeln!(stdin, "{spec}").ok()?;
        stdin.flush().ok()?;
        let mut head = String::new();
        self.out.read_line(&mut head).ok()?;
        if head.trim_end().ends_with("missing") {
            return None;
        }
        let size: usize = head.split_whitespace().nth(2)?.parse().ok()?;
        let mut buf = vec![0u8; size + 1];
        self.out.read_exact(&mut buf).ok()?;
        buf.pop();
        String::from_utf8(buf).ok()
    }
}

fn git(repo: &Path, args: &[&str]) -> String {
    Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub struct Edit {
    pub commit: String,
    pub path: String,
    pub verdict: Verdict,
}

struct Job {
    commit: String,
    path: String,
    old: Option<String>,
    new: Option<String>,
    status: char,
    manifest: bool,
}

pub fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).min(6);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= items.len() {
                            break;
                        }
                        mine.push((i, f(&items[i])));
                    }
                    mine
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

pub fn corpus(repo: &Path, commits: usize, only: &str) -> Vec<Edit> {
    let tree = Tree::scan(repo);
    let log = git(repo, &["log", "--no-merges", "-n", &commits.to_string(), "--format=%H"]);
    let Ok(mut objects) = Objects::open(repo) else { return Vec::new() };
    let mut jobs = Vec::new();
    for commit in log.lines() {
        let diff = git(repo, &["diff-tree", "--no-commit-id", "--name-status", "-r", "-M", "--root", commit]);
        for line in diff.lines() {
            let mut parts = line.split('\t');
            let status = parts.next().unwrap_or("").chars().next().unwrap_or('M');
            let first = parts.next().unwrap_or("");
            let path = parts.next().unwrap_or(first);
            let name = path.rsplit('/').next().unwrap_or(path);
            let manifest = matches!(name, "Cargo.toml" | "build.rs");
            if (!path.ends_with(".rs") && !manifest) || !path.starts_with(only) {
                continue;
            }
            let (old, new) = if matches!(status, 'A' | 'D') {
                (None, None)
            } else {
                (objects.get(&format!("{commit}^:{first}")), objects.get(&format!("{commit}:{path}")))
            };
            jobs.push(Job { commit: commit[..8].to_string(), path: path.to_string(), old, new, status, manifest });
        }
    }
    par_map(&jobs, |j| {
        let name = j.path.rsplit('/').next().unwrap_or(&j.path);
        let verdict = match (j.status, &j.old, &j.new) {
            ('A', _, _) if j.manifest => Verdict::Restart("a manifest or build script was added".into()),
            ('A', _, _) => Verdict::NewFile,
            ('D', _, _) => Verdict::Restart("a file was removed".into()),
            (_, Some(old), Some(new)) if j.manifest => {
                if meaningful(Path::new(name), old) == meaningful(Path::new(name), new) {
                    Verdict::Unchanged
                } else {
                    Verdict::Restart("a manifest or build script changed what it builds".into())
                }
            }
            (_, Some(old), Some(new)) => classify(&j.path, old, new, &tree),
            _ => Verdict::Unchanged,
        };
        Edit { commit: j.commit.clone(), path: j.path.clone(), verdict }
    })
}

pub fn print(edits: &[Edit]) {
    let counted: Vec<&Edit> = edits.iter().filter(|e| e.verdict != Verdict::Unchanged).collect();
    let total = counted.len().max(1);
    let mut by: BTreeMap<String, usize> = BTreeMap::new();
    for e in &counted {
        let key = match &e.verdict {
            Verdict::Restart(why) => format!("restart: {}", why.split(" (").next().unwrap_or(why)),
            v => v.name(),
        };
        *by.entry(key).or_default() += 1;
    }
    let swaps = counted.iter().filter(|e| e.verdict.swaps()).count();
    println!("{} edits of files, {} swap, {} restart", counted.len(), swaps, counted.len() - swaps);
    println!("{:.1}% of edits are swapped\n", swaps as f64 * 100.0 / total as f64);
    let mut rows: Vec<_> = by.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    for (name, n) in rows {
        println!("{:>6}  {:>5.1}%  {name}", n, n as f64 * 100.0 / total as f64);
    }
}

pub fn print_by_crate(edits: &[Edit]) {
    let mut by: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for e in edits.iter().filter(|e| e.verdict != Verdict::Unchanged) {
        let top = e.path.split('/').next().unwrap_or("").to_string();
        let row = by.entry(top).or_default();
        row.0 += 1;
        row.1 += e.verdict.swaps() as usize;
    }
    let mut rows: Vec<_> = by.into_iter().collect();
    rows.sort_by(|a, b| b.1.0.cmp(&a.1.0));
    println!("\nper top-level directory (edits, swapped):");
    for (name, (n, ok)) in rows.into_iter().take(14) {
        println!("{:>6} {:>5.1}%  {name}", n, ok as f64 * 100.0 / n as f64);
    }
}

pub fn cases(dir: &Path) -> (usize, Vec<String>) {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    names.sort();
    let mut failed = Vec::new();
    for case in &names {
        let read = |n: &str| std::fs::read_to_string(case.join(n)).unwrap_or_default();
        let (old, new, expect) = (read("old.rs"), read("new.rs"), read("expect"));
        let verdict = classify("src/lib.rs", &old, &new, &Tree::of("src/lib.rs", &new)).name();
        let want = expect.trim();
        if !verdict.starts_with(want) {
            failed.push(format!("{}: wanted {want:?}, got {verdict:?}", case.file_name().unwrap_or_default().to_string_lossy()));
        }
    }
    (names.len(), failed)
}

struct Mutation {
    file: std::path::PathBuf,
    kind: &'static str,
    orig: String,
    new: String,
}

fn rebuilding(lines: &std::sync::Mutex<Vec<String>>) -> bool {
    let v = lines.lock().map(|v| v.clone()).unwrap_or_default();
    let last = |needle: &str| v.iter().rposition(|l| l.contains(needle));
    match (last("rebuilding"), last("huss: running")) {
        (Some(r), Some(k)) => r > k,
        (Some(_), None) => true,
        _ => false,
    }
}

fn settle(lines: &std::sync::Mutex<Vec<String>>) {
    let wait = std::time::Instant::now();
    while rebuilding(lines) && wait.elapsed().as_secs() < 400 {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let len = || lines.lock().map(|v| v.len()).unwrap_or(0);
    let mut seen = len();
    let mut quiet = std::time::Instant::now();
    let limit = std::time::Instant::now();
    while quiet.elapsed().as_millis() < 1500 && limit.elapsed().as_secs() < 30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let now = len();
        if now != seen {
            seen = now;
            quiet = std::time::Instant::now();
        }
    }
}

fn mutations(root: &Path, count: usize, seed: u64) -> Vec<Mutation> {
    let mut files = Vec::new();
    crate::classify::rs_files(root, &mut files);
    files.retain(|f| !f.ends_with("main.rs") && !f.ends_with("mod.rs") && !f.ends_with("lib.rs") && !f.ends_with("build.rs"));
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for i in (1..files.len()).rev() {
        files.swap(i, (next() % (i as u64 + 1)) as usize);
    }
    let mut out = Vec::new();
    for f in files {
        if out.len() >= count {
            break;
        }
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        if text.contains("#[cfg(test)]") || text.contains("macro_rules!") {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        let fns: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                let t = l.trim_end();
                !l.starts_with(' ')
                    && !l.starts_with('\t')
                    && t.ends_with('{')
                    && t.contains("fn ")
                    && !t.contains("const fn")
                    && !t.contains("unsafe")
                    && !t.contains("-> !")
                    && (t.starts_with("fn ") || t.starts_with("pub fn ") || t.starts_with("async fn ") || t.starts_with("pub async fn ") || t.starts_with("pub(crate) fn ") || t.starts_with("pub(crate) async fn "))
            })
            .map(|(i, _)| i)
            .collect();
        let consts: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                let t = l.trim();
                (t.starts_with("const ") || t.starts_with("pub const ")) && t.contains(": u32 = ") && t.ends_with(';')
            })
            .map(|(i, _)| i)
            .collect();
        let tail = if text.ends_with('\n') { "\n" } else { "" };
        let enums: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(i, l)| {
                let t = l.trim_end();
                (t.starts_with("enum ") || t.starts_with("pub enum ") || t.starts_with("pub(crate) enum "))
                    && t.ends_with('{')
                    && !t.contains('<')
                    && (*i == 0 || !lines[i - 1].contains("repr("))
                    && lines[i + 1..]
                        .iter()
                        .take_while(|l| !l.starts_with('}'))
                        .all(|l| {
                            let v = l.trim();
                            v.is_empty() || v.starts_with("//") || v.starts_with("#[") || (v.ends_with(',') && !v.contains('(') && !v.contains('{') && !v.contains(':'))
                        })
            })
            .map(|(i, _)| i)
            .collect();
        let (kind, new) = match out.len() % 5 {
            4 if !enums.is_empty() => {
                let i = enums[(next() % enums.len() as u64) as usize];
                let mut l: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
                l.insert(i, "#[repr(u32)]".into());
                ("enum repr", l.join("\n") + tail)
            }
            4 => continue,
            3 => ("new fn", format!("{text}{}fn huss_probe_added() -> u32 {{ 7 }}\n", if tail.is_empty() { "\n" } else { "" })),
            2 if !consts.is_empty() => {
                let i = consts[(next() % consts.len() as u64) as usize];
                let mut l: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
                let Some((a, b)) = l[i].split_once(" = ") else { continue };
                let Ok(n) = b.trim_end_matches(';').trim().parse::<u32>() else { continue };
                l[i] = format!("{a} = {};", n.wrapping_add(1));
                ("const", l.join("\n") + tail)
            }
            _ if !fns.is_empty() => {
                let i = fns[(next() % fns.len() as u64) as usize];
                let mut l: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
                l.insert(i + 1, "    let _huss_probe = 1u32;".into());
                ("body", l.join("\n") + tail)
            }
            _ => continue,
        };
        out.push(Mutation { file: f, kind, orig: text, new });
    }
    out
}

struct Restore<'a>(&'a [Mutation]);

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        for m in self.0 {
            let _ = std::fs::write(&m.file, &m.orig);
        }
    }
}

const STATUS: [&str; 6] = ["swapped in", "swap failed", "the program keeps", "a change a swap", "rebuilding", "only comments"];

/// Edits files of a program the way a person would, one after another, while `huss run` has it
/// open, and says how many of the edits the running program took without a restart
pub fn verify(root: &Path, args: &[String], count: usize, seed: u64, warmup: u64) -> bool {
    let muts = mutations(root, count, seed);
    if muts.is_empty() {
        println!("no files to edit under {}", root.display());
        return false;
    }
    let _restore = Restore(&muts);
    let exe = std::env::current_exe().unwrap_or_else(|_| "huss".into());
    let Ok(mut child) = Command::new(exe)
        .arg("run")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
    else {
        println!("could not start huss run");
        return false;
    };
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = lines.clone();
    let stderr = child.stderr.take().expect("piped");
    let mut dump = std::env::var("HUSS_VERIFY_LOG").ok().and_then(|p| std::fs::File::create(p).ok());
    std::thread::spawn(move || {
        for l in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(f) = dump.as_mut() {
                use std::io::Write;
                let _ = writeln!(f, "{} {l}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
            }
            if let Ok(mut v) = sink.lock() {
                v.push(l);
            }
        }
    });
    let count_of = |lines: &std::sync::Mutex<Vec<String>>| {
        lines.lock().map(|v| v.iter().filter(|l| STATUS.iter().any(|s| l.contains(s))).count()).unwrap_or(0)
    };
    let started = std::time::Instant::now();
    loop {
        if lines.lock().map(|v| v.iter().any(|l| l.contains("huss: running"))).unwrap_or(false) {
            break;
        }
        if child.try_wait().ok().flatten().is_some() || started.elapsed().as_secs() > 1800 {
            println!("the program did not start");
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    std::thread::sleep(std::time::Duration::from_secs(warmup));
    let mut rows: Vec<(String, String, bool, f64)> = Vec::new();
    for m in &muts {
        let before = count_of(&lines);
        let from = lines.lock().map(|v| v.len()).unwrap_or(0);
        let _ = std::fs::write(&m.file, &m.new);
        let begun = std::time::Instant::now();
        while count_of(&lines) == before && begun.elapsed().as_secs() < 120 && child.try_wait().ok().flatten().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        settle(&lines);
        let last = lines.lock().map(|v| v.iter().rev().find(|l| STATUS.iter().any(|s| l.contains(s))).cloned().unwrap_or_default()).unwrap_or_default();
        let swapped = last.contains("swapped in");
        let said = last
            .split("swapped in ")
            .nth(1)
            .and_then(|t| t.trim_end_matches('s').trim().parse::<f64>().ok());
        rows.push((m.file.display().to_string(), m.kind.to_string(), swapped, said.unwrap_or(begun.elapsed().as_secs_f64())));
        let before = count_of(&lines);
        let _ = std::fs::write(&m.file, &m.orig);
        let begun = std::time::Instant::now();
        while count_of(&lines) == before && begun.elapsed().as_secs() < 120 && child.try_wait().ok().flatten().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        settle(&lines);
        if !swapped {
            let said = lines
                .lock()
                .map(|v| {
                    v.iter()
                        .skip(from)
                        .filter(|l| l.contains("swap failed") || l.contains("cannot carry") || l.contains("keeps running"))
                        .map(|l| l.chars().take(260).collect::<String>())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            println!("NOT SWAPPED {} ({}): {}", m.file.display(), m.kind, said.join(" | "));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let mut kinds: BTreeMap<String, (usize, usize, f64)> = BTreeMap::new();
    for (_, kind, ok, secs) in &rows {
        let r = kinds.entry(kind.clone()).or_default();
        r.0 += 1;
        r.1 += *ok as usize;
        if *ok {
            r.2 += secs;
        }
    }
    for r in rows.iter().filter(|r| r.2 && r.3 > 2.0 && r.1 != "enum repr") {
        println!("SLOW {:.1}s {} ({})", r.3, r.0, r.1);
    }
    let swapped = rows.iter().filter(|r| r.2).count();
    println!("\\n{} of {} edits taken without a restart", swapped, rows.len());
    for (kind, (n, ok, secs)) in kinds {
        let mut all: Vec<f64> = rows.iter().filter(|r| r.2 && r.1 == kind).map(|r| r.3).collect();
        all.sort_by(|a, b| a.total_cmp(b));
        let median = all.get(all.len() / 2).copied().unwrap_or(0.0);
        let worst = all.last().copied().unwrap_or(0.0);
        println!(
            "{kind:>8}: {ok}/{n}, {:.1}s on average, {median:.1}s median, {worst:.1}s worst",
            if ok > 0 { secs / ok as f64 } else { 0.0 }
        );
    }
    swapped == rows.len()
}
