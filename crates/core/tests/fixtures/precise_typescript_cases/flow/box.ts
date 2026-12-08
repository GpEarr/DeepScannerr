export class Box {
  size: number;
  constructor(size: number) {
    this.size = size;
  }
  grow(): number {
    return this.size + 1;
  }
}
export function format(n: number): string {
  return String(n);
}
export default function start(): number {
  return 1;
}
export function measure(): number {
  return 2;
}
