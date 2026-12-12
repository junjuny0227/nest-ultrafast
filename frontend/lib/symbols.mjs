// Symbol resolution: which declaration an identifier really refers to. Decorators are
// recognized by where they are declared (`@nestjs/common`), not by their local name, so
// `import { Get as Read }` and namespace imports work and look-alikes do not.

import ts from 'typescript';

/** The resolved symbol behind an identifier or `ns.member`, following imports. */
export function resolveSymbol(checker, expression) {
  const node = ts.isPropertyAccessExpression(expression) ? expression.name : expression;
  let symbol = checker.getSymbolAtLocation(node);
  if (symbol && symbol.flags & ts.SymbolFlags.Alias) {
    symbol = checker.getAliasedSymbol(symbol);
  }
  return symbol ?? null;
}

/** `{ pkg, name }` if the symbol is declared inside one of the given packages. */
export function packageExport(checker, expression, packages) {
  const symbol = resolveSymbol(checker, expression);
  const declaration = symbol?.declarations?.[0];
  if (!declaration) return null;
  const file = declaration.getSourceFile().fileName.split('\\').join('/');
  const pkg = packages.find((name) => file.includes(`/node_modules/${name}/`));
  return pkg ? { pkg, name: symbol.name } : null;
}

/**
 * `{ module, name }` if the symbol is an export of one of Node's built-in modules as
 * `@types/node` declares it (`declare module 'crypto' { ... }`, `'node:crypto'`).
 */
export function nodeBuiltinExport(checker, expression) {
  const symbol = resolveSymbol(checker, expression);
  const declaration = symbol?.declarations?.[0];
  if (!declaration) return null;
  const file = declaration.getSourceFile().fileName.split('\\').join('/');
  if (!file.includes('/node_modules/@types/node/')) return null;
  for (let node = declaration.parent; node; node = node.parent) {
    if (ts.isModuleDeclaration(node) && ts.isStringLiteral(node.name)) {
      return { module: node.name.text.replace(/^node:/, ''), name: symbol.name };
    }
  }
  return null;
}

/** A decorator: its callee, call arguments, and the Nest export it resolves to. */
export function describeDecorator(checker, decorator) {
  const expression = decorator.expression;
  const call = ts.isCallExpression(expression) ? expression : null;
  const callee = call ? call.expression : expression;
  return {
    node: decorator,
    callee,
    args: call ? [...call.arguments] : null,
    nest: packageExport(checker, callee, ['@nestjs/common']),
    text: callee.getText(),
  };
}

/** The class declaration an expression (e.g. `AppModule`) refers to, if any. */
export function classDeclarationOf(checker, expression) {
  if (!ts.isIdentifier(expression)) return null;
  const symbol = resolveSymbol(checker, expression);
  return symbol?.declarations?.find(ts.isClassDeclaration) ?? null;
}

export function isFromPackage(node) {
  return node.getSourceFile().fileName.split('\\').join('/').includes('/node_modules/');
}

/** A string literal (`'x'` or `` `x` ``) or null. */
export function stringLiteral(node) {
  return node && (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) ? node.text : null;
}
