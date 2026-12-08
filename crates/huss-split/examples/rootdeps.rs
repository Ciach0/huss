use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let root = ["src/lib.rs", "src/main.rs"].iter().map(|f| dir.join(f)).find(|f| f.is_file()).unwrap();
    let m = huss_split::load(&root).unwrap();
    let an = huss_split::analyze(&m, 300);
    let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (i, u) in an.units.iter().enumerate() {
        if i == 0 { continue; }
        for (at, raw) in &u.refs.paths {
            if let huss_split::Resolved::Here(p) = an.resolve(at, raw) {
                let top = p.first().cloned().unwrap_or_default();
                let owner_root = p.len() == 1 && !an.is_file_module(&p) ;
                if owner_root {
                    by.entry(p.join("::")).or_default().push(u.name.clone());
                }
            }
        }
        let _ = i;
    }
    for (k, v) in by { let mut v = v; v.sort(); v.dedup(); println!("{k}: {} units: {:?}", v.len(), &v[..v.len().min(4)]); }
}
