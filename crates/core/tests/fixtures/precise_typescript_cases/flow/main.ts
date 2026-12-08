import { Box } from "./box";
import { fmt as f } from "./index";
import begin from "./box";
import * as all from "./index";

export function main(): string {
  const box = new Box(1);
  begin();
  all.fmt(2); all.kit.measure();
  return f(box.grow());
}
