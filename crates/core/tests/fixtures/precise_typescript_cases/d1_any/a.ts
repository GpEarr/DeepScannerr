import { save } from "not-installed";
import { load } from "./lib";
export function go() { save(); load(); }
export function f(x: any) { x.run(); }
export function g(this: any) { this.run(); }
export function h(x: unknown) { (x as any).run(); }
