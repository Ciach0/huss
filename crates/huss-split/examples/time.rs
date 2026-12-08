use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let root = ["src/lib.rs", "src/main.rs"].iter().map(|f| dir.join(f)).find(|f| f.is_file()).unwrap();
    let t = Instant::now();
    let m = huss_split::load(&root).unwrap();
    eprintln!("load {:?}", t.elapsed());
    let t = Instant::now();
    let an = huss_split::analyze(&m, 1000);
    eprintln!("analyze {:?}", t.elapsed());
    let t = Instant::now();
    let p = huss_split::plan(&an);
    eprintln!("plan {:?}", t.elapsed());
    let t = Instant::now();
    let out = std::env::temp_dir().join("split-time");
    let _ = huss_split::generate(&m, &an, &p, "example", &out, true);
    eprintln!("generate {:?}", t.elapsed());
}
