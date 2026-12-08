fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let root = ["src/lib.rs", "src/main.rs"].iter().map(|f| dir.join(f)).find(|f| f.is_file()).unwrap();
    let m = huss_split::load(&root).unwrap();
    let an = huss_split::analyze(&m, 1000);
    let at: Vec<String> = a[2].split("::").filter(|s| !s.is_empty()).map(String::from).collect();
    let raw: Vec<String> = a[3].split("::").map(String::from).collect();
    match an.resolve(&at, &raw) {
        huss_split::Resolved::Here(p) => println!("here {p:?}"),
        huss_split::Resolved::External => println!("external"),
    }
    println!("aliases with modules: {:?}", an.aliases.keys().filter(|(p, _)| p.first().is_some_and(|s| s == "modules")).collect::<Vec<_>>());
}
