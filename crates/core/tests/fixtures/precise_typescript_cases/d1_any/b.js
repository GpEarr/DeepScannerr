function plain(x) { x.run(); this.run(); }
function typed(/** @type {import("./lib").Job} */ x) { x.run(); }
module.exports = { plain, typed };
