// Classes created with `new` that extend each other.
export class Shape {
  static kinds = 0;
  name: string;
  sides = 0;

  constructor(name: string) {
    Shape.kinds++;
    this.name = name;
  }

  get label() {
    return `${this.name}/${this.sides}`;
  }
}

export class Square extends Shape {
  sides = 4;
  size: number;

  constructor(size: number) {
    super('square');
    this.size = size;
  }

  get area() {
    return this.size * this.size;
  }
}

export class Cube extends Square {
  constructor() {
    super(2);
  }

  get label() {
    return `cube of ${this.area}`;
  }
}
