struct S { a: u32, b: u32 }
static X: std::sync::Mutex<Option<S>> = std::sync::Mutex::new(None);
