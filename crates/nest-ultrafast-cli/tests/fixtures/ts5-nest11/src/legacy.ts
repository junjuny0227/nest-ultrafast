// Code that type-checks only under TypeScript 5's defaults. Each line names the
// TypeScript 6 error it gets when the tsconfig is read with TypeScript 6's defaults.

// TS2882: TypeScript 5 does not check side-effect imports (noUncheckedSideEffectImports).
import 'ts5-fixture-side-effect-only';
// TS2344: without esModuleInterop, `import * as` of an `export =` function is the function.
import * as express from 'express';
// TS2307: moduleResolution node10 (TypeScript 5's default for commonjs) ignores `exports`.
import type { Path } from 'path-to-regexp/dist/index';

export type ExpressApp = ReturnType<typeof express>;
export type RoutePath = Path;

// TS2304: every node_modules/@types package is included when `types` is unset (the
// tests install @types/ts5-globals, which declares TS5_GLOBAL).
export const global = TS5_GLOBAL;

// TS2339: `strict` is off when unset, so a catch variable is `any`, not `unknown`.
export function message(action: () => void): string {
  try {
    action();
    return '';
  } catch (error) {
    return error.message;
  }
}
