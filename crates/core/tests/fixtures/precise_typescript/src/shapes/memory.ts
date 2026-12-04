import { Store } from "../store";

export class MemoryStore implements Store {
  items: string[] = [];

  save(item: string): void {
    this.items.push(item);
  }
}
