export class A { run() {} }
export class B { run() {} }
export class C { run() {} }
export function u(x: A | B) { x.run(); }
export function o(a?: A) { a?.run(); }
export function cast(x: unknown) { (x as A | B).run(); }
export function nn(a: A | null) { a!.run(); }
export function el(a: A) { a["run"](); }
