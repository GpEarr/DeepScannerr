class A {
  void F(int x) {
    if (A1(x)) { B(); } else if (c) { D(); } else { E(); }
    foreach (var i in G()) { H(i); }
    for (int i = 0; i < 3; i++) { continue; }
    while (K()) { break; }
    do { L(); } while (M());
    try { N(); } catch (IOException error) when (error.X) { throw new X("x"); } catch { } finally { O(); }
    switch (x) { case 1: P(); break; default: Q(); break; }
    var y = x switch { 1 => R(), _ => S() };
    return;
  }
}
