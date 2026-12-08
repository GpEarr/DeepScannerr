export interface I { run(): void }
export class A implements I { run() {} }
export class B { run() {} }
export const lit = { run() {} };
export function call(i: I) { i.run(); }
export function onClass(a: A) { a.run(); }
export type T = { go(): void };
export class C implements T { go() {} }
export function onType(t: T) { t.go(); }
export interface J extends I { extra(): void }
export class D implements J { run() {} extra() {} }
export class E extends A {}
export class F extends E { run() {} }
