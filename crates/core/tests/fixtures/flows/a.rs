fn f(x: i32) -> Result<(), E> {
    if a(x) { b(); } else if let Some(v) = c() { d(v); } else { e(); }
    for i in g() { h(i); }
    while k() { break; }
    loop { continue; }
    match x { 1 => p(), 2 | 3 => { q(); } _ => r() }
    let v = s()?;
    t(v).await?;
    return Err(E::new("x"));
}
