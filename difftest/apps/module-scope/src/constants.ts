// Module-level tables and enums, read by methods of other files.
export const PREFIX = 'item';
export const LIMITS = { min: 1, max: 5, label: `${PREFIX}s` };
export const LEVELS = ['low', 'mid', 'high'];
export const DOUBLED = LIMITS.max * 2;
export const ORDERED = { b: 1, a: 2, 2: 'two', 1: 'one' };
export const SAME = LIMITS;
export const COUNTER = { hits: 0 };

export enum Color {
  Red = 'RED',
  Green = 'GREEN',
}

export enum Level {
  Low,
  Mid = 5,
  High,
  Top = Mid * 3,
}

export enum Mixed {
  A = 1,
  B = 'b',
  C = 1,
}

export enum Odd {
  Minus = -1,
  Half = 0.5,
  Big = 1e21,
}

export const enum Flag {
  Off,
  On,
}
