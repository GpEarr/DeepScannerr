var package = 1, interface = 2, let = 3, static = 4, yield = 5;
function helper() { return 010 + package; }
function dup(a, a) { return arguments.callee; }
function main(o) {
  with (o) { helper(); }
  delete package;
  return helper() + dup(1, 2);
}
main({});
