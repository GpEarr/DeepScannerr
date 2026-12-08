export function dec() { return (t: any, k?: any) => {}; }
export function init() { return 1; }
export class S {
  @dec()
  method() {}
  field = init();
  static count = init();
}
const top = init();
