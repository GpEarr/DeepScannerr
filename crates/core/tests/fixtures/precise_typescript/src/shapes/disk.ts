import { Base } from "../base";
import type { Store } from "../store";

export class DiskStore extends Base implements Store {
  save(item: string): void {
    this.log(item);
  }
}
