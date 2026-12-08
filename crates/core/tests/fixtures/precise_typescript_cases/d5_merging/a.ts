export function fn() {}
export namespace fn { export function inner() {} }
export class K { own() {} }
export interface K { extra(): void }
declare function amb(): void;
export function use(k: K) { fn(); fn.inner(); k.own(); k.extra(); amb(); }
