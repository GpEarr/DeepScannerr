const cjs = require("./cjs");
const { one, two: deux } = require("./cjs");
function go() { cjs.one(); cjs.two(); cjs.three(); one(); deux(); }
module.exports = go;
