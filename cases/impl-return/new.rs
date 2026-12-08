fn ac(p: &str) -> impl Iterator<Item = String> { std::iter::once(p.to_string()).chain(std::iter::once("2".to_string())) }
