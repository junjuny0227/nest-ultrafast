import { IsInt } from 'class-validator';

export class CreateDto {
  age!: number;
}

export class Base {
  id!: number;
}

export class ExtendedDto extends Base {
  name!: string;
}

/** Imported with `import type`: TypeScript writes `Function` where it is a parameter's type. */
export class TypeOnlyDto {
  @IsInt()
  age!: number;
}

export interface Shape {
  age: number;
}

export enum Level {
  Low,
  High,
}

export enum Color {
  Red = 'red',
}
