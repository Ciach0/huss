fn ac(p: &str) -> impl Iterator<Item = String> { std::iter::once(p.to_string()).chain(std::iter::once("1".to_string())) }
