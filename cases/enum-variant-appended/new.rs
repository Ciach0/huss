enum E { A, B, C }
fn f(e: &E) -> u32 { match e { E::A => 1, E::B => 2, E::C => 3 } }
