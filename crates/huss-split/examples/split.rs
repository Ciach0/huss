use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("crate dir"));
    let out = PathBuf::from(args.next().expect("out dir"));
    let threshold: usize = args.next().and_then(|t| t.parse().ok()).unwrap_or(1000);
    let root = ["src/lib.rs", "src/main.rs"].iter().map(|f| dir.join(f)).find(|f| f.is_file()).expect("no root");
    let module = huss_split::load(&root).expect("load");
    let a = huss_split::analyze(&module, threshold);
    let p = huss_split::plan(&a);
    let pkg = std::env::var("PKG").unwrap_or_else(|_| "krate".into());
    let crates = huss_split::generate(&module, &a, &p, &pkg, &out, root.file_name().is_some_and(|n| n == "main.rs")).expect("generate");
    let mut bad = 0;
    for entry in walk(&out) {
        if entry.extension().is_some_and(|e| e == "rs")
            && let Ok(text) = std::fs::read_to_string(&entry)
            && let Err(e) = syn::parse_file(&text)
        {
            bad += 1;
            if bad < 4 {
                eprintln!("parse error in {}: {e}", entry.display());
            }
        }
    }
    eprintln!("{} crates, {} files that do not parse", crates.len(), bad);
    if std::env::var_os("QUIET").is_some() {
        return;
    }
    for c in &crates {
        println!("{}{} <- {:?} [{}]", c.name, if c.is_root { " (root)" } else { "" }, c.deps, c.units.join(", "));
        println!("  {}", c.root_file.display());
    }
}

fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}
