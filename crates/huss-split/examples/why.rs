fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let root = ["src/lib.rs", "src/main.rs"].iter().map(|f| dir.join(f)).find(|f| f.is_file()).unwrap();
    let m = huss_split::load(&root).unwrap();
    let an = huss_split::analyze(&m, 1000);
    let want = &a[2];
    for u in an.units.iter().filter(|u| u.path.join("::") == *want || u.path.last().is_some_and(|l| l == want)) {
        println!("unit {} path {:?}", u.name, u.path);
        for (at, raw) in &u.refs.paths {
            if let huss_split::Resolved::Here(p) = an.resolve(at, raw) {
                if p.len() <= 1 { println!("  path {} -> {:?}", raw.join("::"), p); }
            }
        }
        println!("  macros {:?}", u.refs.macros);
        println!("  impls {:?}", u.refs.impls);
    }
}
