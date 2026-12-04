export function f() {}
export function call() {}
export function target() {}
export function g(this: unknown, obj: Record<string, () => void>, name: string) {
  f.call(null);
  f.bind(null)();
  f.apply(null, []);
  obj[name]();
  eval("target()");
  import(name);
}
