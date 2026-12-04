export class Box {
  m(x: number): void;
  m(x: string): void;
  m(x: any): void {}
}
export function use(b: Box) {
  b.m(1);
}
export function top(x: number): void;
export function top(x: string): void;
export function top(x: any): void {}
export function useTop() { top(1); top("a"); }
export interface Multi { m(x: number): void; m(x: string): void; }
export function useMulti(q: Multi) { q.m("s"); }
