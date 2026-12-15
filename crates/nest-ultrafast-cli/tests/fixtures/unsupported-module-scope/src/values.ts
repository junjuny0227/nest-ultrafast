// Module-level forms that stay diagnostics.
export let counter = 0;
export const { a, b } = { a: 1, b: 2 };
export function helper(...rest: number[]) {
  return rest.length;
}
export const enum Flag {
  On = 1,
}
export enum Computed {
  Size = 'abc'.length,
}
export const EARLY = later();
function later() {
  return LATE.value;
}
const LATE = { value: 1 };
export const SECRET = process.env.SECRET ?? 'dev';
