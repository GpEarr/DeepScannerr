export class Base {
  constructor() {
    this.setup();
  }
  setup(): void {}
  static make(): Base {
    return new this();
  }
}
export class Leaf extends Base {
  constructor() {
    super();
    super.setup();
    this.setup?.();
    Base.make();
  }
  setup(): void {}
}
export const helper = {
  go(): number {
    return this.twice(1);
  },
  twice(n: number): number {
    return n * 2;
  },
};
export function tagged(strings: TemplateStringsArray): string {
  return strings[0];
}
export function use(): string {
  helper.go();
  const made = new Leaf();
  made.setup();
  return tagged`x`;
}
