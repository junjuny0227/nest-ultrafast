import { IsInt } from 'class-validator';

export class CreateDto {
  @IsInt()
  age!: number;
  note?: string;
}

export class Plain {
  a!: number;
  b!: string;
}

export enum Status {
  Open,
  Closed,
}

export type Id = number;

export interface Shape {
  a: number;
}

export interface Event {
  id: number;
}

export type Schema = { a: number };
export const Schema = { kind: 'a schema' };
