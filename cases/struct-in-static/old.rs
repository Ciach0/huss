struct S { a: u32 }
static X: std::sync::Mutex<Option<S>> = std::sync::Mutex::new(None);
