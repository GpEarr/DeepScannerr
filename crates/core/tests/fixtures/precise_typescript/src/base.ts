export class Base {
  log(message: string): void {
    this.written = message;
  }

  written = "";
}

export abstract class Shape {
  abstract area(): number;

  describe(): string {
    return "area " + this.area();
  }
}

export class Circle extends Shape {
  area(): number {
    return 3;
  }
}

export class Square extends Shape {
  area(): number {
    return 4;
  }
}
