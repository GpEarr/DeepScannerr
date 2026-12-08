export function cb() {}
export function each(cb: () => void) { cb(); }
export function withDefault(h = cb) { h(); }
export class W {
  handler = () => {};
  later: () => void = cb;
  go() { this.handler(); this.later(); }
  static make() { return new W(); }
}
const table = { a: cb, b() {} };
export function viaTable() { table.a(); table.b(); }
const alias = cb;
let mutable = cb;
export function viaAlias() { alias(); mutable(); }
export function generic<T extends { run(): void }>(x: T) { x.run(); }
export class R { run() {} }
