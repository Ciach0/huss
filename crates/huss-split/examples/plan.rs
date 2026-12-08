use std::path::PathBuf;

fn main() {
    let threshold: usize = std::env::var("T").ok().and_then(|t| t.parse().ok()).unwrap_or(1000);
    for arg in std::env::args().skip(1) {
        let dir = PathBuf::from(&arg);
        let root = ["src/lib.rs", "src/main.rs"].iter().map(|f| dir.join(f)).find(|f| f.is_file());
        let Some(root) = root else {
            println!("{arg}: no root");
            continue;
        };
        let module = match huss_split::load(&root) {
            Ok(m) => m,
            Err(e) => {
                println!("{arg}: {e}");
                continue;
            }
        };
        let a = huss_split::analyze(&module, threshold);
        let p = huss_split::plan(&a);
        let mut sizes: Vec<(usize, bool)> =
            p.groups.iter().enumerate().map(|(k, g)| (g.lines, k == p.root)).collect();
        sizes.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        println!(
            "{arg}: {} lines, {} units -> {} crates, root crate {} lines; largest {:?}",
            module.lines,
            a.units.len(),
            p.groups.len(),
            p.groups[p.root].lines,
            sizes.iter().take(6).map(|(l, r)| format!("{l}{}", if *r { "*" } else { "" })).collect::<Vec<_>>()
        );
        if std::env::var_os("WHY").is_some() {
            for g in &p.groups {
                if g.units.len() > 1 {
                    println!(
                        "    group {} lines{}: {}",
                        g.lines,
                        if std::ptr::eq(g, &p.groups[p.root]) { " (root)" } else { "" },
                        g.units.iter().map(|&i| a.units[i].name.as_str()).collect::<Vec<_>>().join(", ")
                    );
                }
            }
        }
    }
}
