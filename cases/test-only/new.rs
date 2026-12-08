fn f() {}
#[cfg(test)]
mod t { #[test] fn x() { assert!(1 == 1); } }
