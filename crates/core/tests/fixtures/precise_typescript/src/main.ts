import { fmt as f, pick } from "./util";
import * as util from "./util";
import helper from "./helper";
import { MemoryStore } from "@shapes/memory";
import { DiskStore } from "@shapes/disk";
import { Csv } from "./csv";
import { Circle, Shape } from "./base";
import { run } from "./legacy";
import { thing } from "missing-package";
import type { Store } from "./store";

function double(n: number): number {
  return n * 2;
}

function make(): Csv {
  return new Csv();
}

function keep(store: Store, item: string): void {
  store.save(item);
}

export function main(): string {
  const disk = new DiskStore();
  keep(new MemoryStore(), f(1));
  keep(disk, util.fmt("x"));
  disk.log("saved");
  const shape: Shape = new Circle();
  const reader = make();
  thing.save(helper());
  return [reader.read(), shape.describe(), pick([1, 2].map(double)), run(2)].join(" ");
}
