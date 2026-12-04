class A {
  void f(int x) {
    if (a(x)) { b(); } else if (c) { d(); } else { e(); }
    for (int i : g()) { h(i); }
    for (int i = 0; i < 3; i++) { continue; }
    while (k()) { break; }
    do { l(); } while (m());
    try (R r = open()) { n(); } catch (IOException | RuntimeException error) { throw new X("x"); } finally { o(); }
    try { n(); } catch (Exception e) { }
    switch (x) { case 1: p(); break; default: q(); }
    switch (x) { case 1 -> p(); default -> q(); }
    return;
  }
}
