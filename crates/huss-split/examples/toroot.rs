fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let root = ["src/lib.rs", "src/main.rs"].iter().map(|f| dir.join(f)).find(|f| f.is_file()).unwrap();
    let m = huss_split::load(&root).unwrap();
    let an = huss_split::analyze(&m, 1000);
    let p = huss_split::plan(&an);
    for (i, e) in p.edges.iter().enumerate() {
        if i != 0 && e.contains(&0) { println!("{} -> (root) [{}]", an.units[i].path.join("::"), an.units[i].refs.pinned.join(",")); }
    }
    println!("root deps: {}", p.edges[0].len());
}
