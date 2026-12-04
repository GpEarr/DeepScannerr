class Tree {
  constructor(options) {
    this.options = options;
  }
  again() {
    return new this.constructor(this.options);
  }
  other() {
    const Same = this.constructor;
    return new Same(this.options);
  }
  plain() {
    return new Tree({});
  }
}
class Leaf {}
function make() {
  return new Leaf();
}
module.exports = { Tree, make };
