fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    huss_transform::set_runtime("::huss_runtime");
    huss_transform::EVERYWHERE.store(true, std::sync::atomic::Ordering::Relaxed);
    huss_transform::GENERICS.store(true, std::sync::atomic::Ordering::Relaxed);
    let dir = std::path::Path::new(&a[1]).parent().unwrap();
    let out = huss_transform::transform(&text, dir, &a[2]).or_else(|| huss_transform::statics_only(&text, &a[2]));
    match out {
        None => println!("NONE"),
        Some(t) => {
            for l in t.lines().filter(|l| l.starts_with("// yawn:")).take(8) { println!("{}", &l[..l.len().min(160)]); }
            println!("cold {:?}", huss_transform::cold(&t));
        }
    }
}
