fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let root = ["src/lib.rs", "src/main.rs"].iter().map(|f| dir.join(f)).find(|f| f.is_file()).unwrap();
    let m = huss_split::load(&root).unwrap();
    let an = huss_split::analyze(&m, 1000);
    for (at, raw) in &an.globs {
        if let huss_split::Resolved::Here(p) = an.resolve(at, raw) {
            let mut p = p; p.pop();
            let n = an.units.iter().filter(|u| u.path.starts_with(&p)).count();
            println!("{} -> {} ({} units)", at.join("::"), p.join("::"), n);
        }
    }
}
