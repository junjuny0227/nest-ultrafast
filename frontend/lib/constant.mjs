// Compile-time evaluation of a handler's return value.
//
// Only literals are accepted. The value is rebuilt as a real JavaScript value and then
// stringified by this Node process, so number formatting, key order (integer-like keys
// first) and escaping are JavaScript's own, not a re-implementation.

import ts from 'typescript';

export class NotConstant extends Error {
  constructor(node, reason) {
    super(reason);
    this.node = node;
  }
}

/** Evaluates a literal expression or throws NotConstant. */
export function evaluate(expression) {
  const node = unwrap(expression);
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return node.text;
  if (ts.isNumericLiteral(node)) return Number(node.text);
  if (node.kind === ts.SyntaxKind.TrueKeyword) return true;
  if (node.kind === ts.SyntaxKind.FalseKeyword) return false;
  if (node.kind === ts.SyntaxKind.NullKeyword) {
    // Nest replies `res.send()` for null/undefined only at the top level; inside
    // objects null is an ordinary JSON value. The caller rejects a top-level null.
    return null;
  }
  if (ts.isPrefixUnaryExpression(node) && ts.isNumericLiteral(unwrap(node.operand))) {
    const value = Number(unwrap(node.operand).text);
    if (node.operator === ts.SyntaxKind.MinusToken) return -value;
    if (node.operator === ts.SyntaxKind.PlusToken) return value;
  }
  if (ts.isArrayLiteralExpression(node)) {
    return node.elements.map((element) => {
      if (ts.isSpreadElement(element) || ts.isOmittedExpression(element)) {
        throw new NotConstant(element, 'spread elements and holes in arrays are not supported yet');
      }
      return evaluate(element);
    });
  }
  if (ts.isObjectLiteralExpression(node)) {
    const object = {};
    for (const property of node.properties) {
      if (!ts.isPropertyAssignment(property)) {
        throw new NotConstant(property, 'only `key: literal` properties are supported in returned objects');
      }
      const key = propertyKey(property.name);
      object[key] = evaluate(property.initializer);
    }
    return object;
  }
  throw new NotConstant(node, describe(node));
}

function propertyKey(name) {
  let key;
  if (ts.isIdentifier(name) || ts.isStringLiteral(name)) key = name.text;
  else if (ts.isNumericLiteral(name)) key = String(Number(name.text));
  else throw new NotConstant(name, 'computed and private property names are not supported yet');
  if (key === '__proto__') throw new NotConstant(name, '`__proto__` keys are not supported');
  return key;
}

function unwrap(node) {
  while (
    ts.isParenthesizedExpression(node) ||
    ts.isAsExpression(node) ||
    ts.isSatisfiesExpression(node) ||
    ts.isTypeAssertionExpression(node)
  ) {
    node = node.expression;
  }
  return node;
}

function describe(node) {
  if (ts.isTemplateExpression(node)) return 'template literals with `${}` are not supported yet';
  if (ts.isBigIntLiteral(node)) return 'BigInt values cannot be serialized by Nest';
  if (ts.isIdentifier(node)) return `\`${node.text}\` is not a literal; only literal return values are supported yet`;
  return 'only literal return values (strings, numbers, booleans, arrays and objects of them) are supported yet';
}
