fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    match syn::parse_file(&text) {
        Ok(f) => println!("ok {} items", f.items.len()),
        Err(e) => println!("ERR {:?} {}", e.span().start(), e),
    }
}
