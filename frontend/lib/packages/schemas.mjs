// What the readers of zod and valibot schemas share (M21, ../standard-schema.mjs): a
// schema is read at build time from the top-level `const` it is the initializer of, as a
// static tree, so the runtime validates with the same schema Node builds.

import ts from 'typescript';

import { isFromPackage, resolveSymbol } from '../symbols.mjs';
import { unwrap } from './values.mjs';

/** What every object but `Object.create(null)` inherits (`key in input` finds them). */
const OBJECT_NAMES = new Set(Object.getOwnPropertyNames(Object.prototype));
/** What an array inherits besides (valibot takes an array as an object). */
const ARRAY_NAMES = new Set(Object.getOwnPropertyNames(Array.prototype).filter((name) => name !== 'length'));

/**
 * The key of a property of a shape or entries object literal: its name as JavaScript
 * reads it, or `{ problem }`. Keys an object inherits (`toString`, and with `arrays` an
 * array's methods) are refused: the schema would read the inherited value where Node
 * reads it with `key in input`.
 */
export function shapeKey(property, { arrays = false } = {}) {
  const name = property.name;
  let key;
  if (ts.isIdentifier(name) || ts.isStringLiteral(name) || ts.isNoSubstitutionTemplateLiteral(name)) key = name.text;
  else if (ts.isNumericLiteral(name)) key = String(Number(name.text.replace(/_/g, '')));
  else return { problem: 'a computed key is not supported in a schema here' };
  if (key === '__proto__' || OBJECT_NAMES.has(key) || (arrays && ARRAY_NAMES.has(key))) {
    return { problem: `the key \`${key}\` is inherited from a JavaScript prototype, so the schema would read the inherited value: it is not supported` };
  }
  if (/[\uD800-\uDFFF]/.test(key)) return { problem: 'a key with a lone surrogate is not supported in a schema here' };
  return { key };
}

/** Whether `key` is an array index (`0` to `2 ** 32 - 2`, written canonically). */
function arrayIndex(key) {
  const n = Number(key);
  return String(n) === key && Number.isInteger(n) && n >= 0 && n < 2 ** 32 - 1;
}

/** Entries `[key, value]` in JavaScript's property order: array indices first, ascending. */
export function propertyOrder(entries) {
  const indices = entries.filter(([key]) => arrayIndex(key)).sort(([a], [b]) => Number(a) - Number(b));
  return [...indices, ...entries.filter(([key]) => !arrayIndex(key))];
}

/** A number literal (`-1.5` too), or null. */
export function numberLiteral(node) {
  node = unwrap(node);
  if (ts.isPrefixUnaryExpression(node) && node.operator === ts.SyntaxKind.MinusToken && ts.isNumericLiteral(unwrap(node.operand))) {
    return -Number(unwrap(node.operand).text.replace(/_/g, ''));
  }
  if (ts.isNumericLiteral(node)) return Number(node.text.replace(/_/g, ''));
  return null;
}

/**
 * The top-level `const` an identifier names, with its initializer: `{ declaration }`, or
 * `{ problem }`.
 */
export function schemaConst(checker, identifier) {
  const symbol = resolveSymbol(checker, identifier);
  const declaration = symbol?.declarations?.find(ts.isVariableDeclaration);
  if (!declaration || isFromPackage(declaration)) {
    return { problem: `\`${identifier.getText()}\` must name a top-level \`const\` of the application initialized with the schema` };
  }
  const list = declaration.parent;
  const statement = list?.parent;
  if (!(list.flags & ts.NodeFlags.Const) || !ts.isVariableStatement(statement) || !ts.isSourceFile(statement.parent) || !ts.isIdentifier(declaration.name) || !declaration.initializer) {
    return { problem: `\`${identifier.getText()}\` must name a top-level \`const\` initialized with the schema (read at build time): a \`let\`, a destructured or a nested declaration is not supported` };
  }
  return { declaration };
}
