function f(x) {
  if (a(x)) { b(); } else if (c) { d(); } else { e(); }
  for (const i of g()) { h(i); }
  for (let i = 0; i < 3; i++) { continue; }
  while (k()) { break; }
  do { l(); } while (m());
  try { n(); } catch (error) { throw new Error("x"); } finally { o(); }
  switch (x) { case 1: p(); break; default: q(); }
  return r(x);
}
