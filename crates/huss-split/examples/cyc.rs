fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let root = ["src/lib.rs", "src/main.rs"].iter().map(|f| dir.join(f)).find(|f| f.is_file()).unwrap();
    let m = huss_split::load(&root).unwrap();
    let an = huss_split::analyze(&m, 300);
    let p = huss_split::plan(&an);
    let g = &p.groups[p.root];
    let inside: std::collections::BTreeSet<usize> = g.units.iter().copied().collect();
    for &u in &g.units {
        let to: Vec<&str> = p.edges[u].iter().filter(|j| inside.contains(j)).map(|&j| an.units[j].name.as_str()).collect();
        println!("{} ({}) -> {:?}", an.units[u].name, an.units[u].lines, &to[..to.len().min(8)]);
    }
}
