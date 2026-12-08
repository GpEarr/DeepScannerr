function dec() { return () => {}; }
function init() { return 1; }
class S {
  @dec()
  method() {}
  field = init();
}
module.exports = { S };
