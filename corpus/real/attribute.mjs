// Attributes a located diagnostic to the npm package it is about, without guessing.
//
// Diagnostics carry no package field. A diagnostic is attributed, in this order:
//   1. `node_modules`: its file is inside node_modules/<package> (a .d.ts TypeScript rejects);
//   2. `message`: its message names the package (`… of @nestjs/swagger is not supported yet`);
//   3. `import`: the symbol at its location (a decorator, the callee of a call, `new X`, a
//      type, or `this.member` through the member's declared type) is imported in that file
//      from a package installed in node_modules;
//   4. otherwise package is null: `local` (a symbol of the application, relative imports and
//      path aliases included) or `none` (nothing to resolve). The analysis keeps these as
//      their own bucket.
// A workspace package of the same repository (installed as a link to a directory of the
// checkout) is marked `workspace: true`: it is application code, not a dependency.

import fs from 'node:fs';
import { builtinModules } from 'node:module';
import path from 'node:path';

import ts from 'typescript';

const files = new Map();
const BUILTINS = new Set(builtinModules);

export function attribute(file, diagnostic, { appDir, repoDir }) {
  // The innermost node_modules/<package> of the path (pnpm: .pnpm/<id>/node_modules/<package>).
  const inModules = [...file.matchAll(/[/\\]node_modules[/\\]((?:@[^/\\]+[/\\])?[^/\\]+)/g)].map((m) => m[1]).filter((name) => name !== '.pnpm').pop();
  if (inModules) return { package: inModules.split(path.sep).join('/'), via: 'node_modules' };
  // `… of <package> is not supported …` (packages/index.mjs) and the version problems of
  // versions.mjs (`<package> 1.2.3 is installed; …`, `<package> runs …`, `<package> needs …`).
  // The package is followed by `is`, `at` or `by` there; `origin` of the CORS options is no package.
  const named = /` of (@[a-z0-9][\w.-]*\/[\w.-]+|[a-z0-9][\w.-]*) (?:is|at|by) /.exec(diagnostic.message)
    ?? /^(@[a-z0-9][\w.-]*\/[\w.-]+|[a-z0-9][\w.-]*) (?:\S+ is installed;|runs |needs `)/.exec(diagnostic.message);
  if (named) {
    return describe(named[1], 'message', { file, appDir, repoDir });
  }
  const source = read(file);
  if (!source) return { package: null, via: 'none' };
  let offset;
  try {
    offset = source.file.getPositionOfLineAndCharacter(diagnostic.line - 1, diagnostic.column - 1);
  } catch {
    return { package: null, via: 'none' };
  }
  const symbol = symbolAt(source.file, offset);
  if (!symbol) return { package: null, via: 'none' };
  const module = source.imports.get(symbol);
  if (!module) return { package: null, via: 'local', symbol };
  if (module.startsWith('.') || module.startsWith('/')) return { package: null, via: 'local', symbol, module };
  return describe(packageName(module), 'import', { file, appDir, repoDir, symbol, module });
}

function describe(name, via, { file, repoDir, symbol, module }) {
  const extra = { ...(symbol ? { symbol } : {}), ...(module ? { module } : {}) };
  if (name.startsWith('node:') || BUILTINS.has(name)) return { package: `node:${name.replace(/^node:/, '')}`, via, ...extra };
  const dir = installedDir(path.dirname(file), name, repoDir);
  // A bare specifier that is not installed is a path alias of the application (tsconfig paths).
  if (!dir) return via === 'message' ? { package: name, via, ...extra } : { package: null, via: 'local', ...extra };
  const real = fs.realpathSync(dir);
  const workspace = real.startsWith(fs.realpathSync(repoDir) + path.sep) && !real.includes(`${path.sep}node_modules${path.sep}`);
  return { package: name, via, ...extra, ...(workspace ? { workspace: true } : {}) };
}

function installedDir(from, name, repoDir) {
  for (let dir = from; ; dir = path.dirname(dir)) {
    const candidate = path.join(dir, 'node_modules', ...name.split('/'));
    if (fs.existsSync(path.join(candidate, 'package.json'))) return candidate;
    if (dir === path.dirname(dir) || dir === path.dirname(repoDir)) return null;
  }
}

function packageName(specifier) {
  const parts = specifier.split('/');
  return specifier.startsWith('@') ? parts.slice(0, 2).join('/') : parts[0];
}

function read(file) {
  if (files.has(file)) return files.get(file);
  let entry = null;
  if (/\.[cm]?tsx?$/.test(file) && fs.existsSync(file)) {
    const text = fs.readFileSync(file, 'utf8');
    const sourceFile = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true);
    entry = { file: sourceFile, imports: importsOf(sourceFile) };
  }
  files.set(file, entry);
  return entry;
}

/** Local name -> module specifier, for every import of the file. */
function importsOf(sourceFile) {
  const imports = new Map();
  for (const statement of sourceFile.statements) {
    if (ts.isImportDeclaration(statement) && ts.isStringLiteral(statement.moduleSpecifier)) {
      const module = statement.moduleSpecifier.text;
      const clause = statement.importClause;
      if (!clause) continue;
      if (clause.name) imports.set(clause.name.text, module);
      const bindings = clause.namedBindings;
      if (bindings && ts.isNamespaceImport(bindings)) imports.set(bindings.name.text, module);
      if (bindings && ts.isNamedImports(bindings)) for (const element of bindings.elements) imports.set(element.name.text, module);
    } else if (ts.isImportEqualsDeclaration(statement) && ts.isExternalModuleReference(statement.moduleReference)
        && ts.isStringLiteral(statement.moduleReference.expression)) {
      imports.set(statement.name.text, statement.moduleReference.expression.text);
    }
  }
  return imports;
}

/** The name the diagnostic at `offset` is about (see the top of the file). */
function symbolAt(sourceFile, offset) {
  // The nodes that start at the location, outermost first (the frontend reports a node's start).
  const starting = [];
  const visit = (node) => {
    if (node.getStart(sourceFile) === offset) starting.push(node);
    if (node.pos <= offset && offset < node.end) ts.forEachChild(node, visit);
  };
  visit(sourceFile);
  // A statement (bootstrap code): what its expression or initializer calls.
  const statement = starting[0];
  if (statement && (ts.isVariableStatement(statement) || ts.isExpressionStatement(statement) || ts.isReturnStatement(statement))) {
    const name = rootName(statement);
    if (name) return name;
  }
  const preferred = starting.find((node) => ts.isDecorator(node) || ts.isCallExpression(node) || ts.isNewExpression(node) || ts.isTypeReferenceNode(node));
  if (preferred) return rootName(preferred);
  const declaration = starting.find((node) => ts.isParameter(node) || ts.isPropertyDeclaration(node));
  if (declaration?.type) return rootName(declaration.type);
  const inner = starting[starting.length - 1];
  return inner ? rootName(inner) : null;
}

function rootName(node) {
  if (!node) return null;
  if (ts.isVariableStatement(node)) return rootName(node.declarationList.declarations[0]?.initializer);
  if (ts.isReturnStatement(node)) return rootName(node.expression);
  if (ts.isDecorator(node) || ts.isExpressionStatement(node) || ts.isParenthesizedExpression(node)
      || ts.isAwaitExpression(node) || ts.isNonNullExpression(node) || ts.isAsExpression(node)) return rootName(node.expression);
  if (ts.isCallExpression(node) || ts.isNewExpression(node)) return rootName(node.expression);
  if (ts.isTypeReferenceNode(node)) return rootName(node.typeName);
  if (ts.isQualifiedName(node)) return rootName(node.left);
  if (ts.isIdentifier(node)) return node.text;
  if (ts.isPropertyAccessExpression(node) || ts.isElementAccessExpression(node)) {
    // `this.member…`: the member's declared type in the enclosing class.
    let left = node;
    while ((ts.isPropertyAccessExpression(left) || ts.isElementAccessExpression(left)) && left.expression.kind !== ts.SyntaxKind.ThisKeyword) left = left.expression;
    if ((ts.isPropertyAccessExpression(left) || ts.isElementAccessExpression(left)) && left.expression.kind === ts.SyntaxKind.ThisKeyword) {
      return ts.isPropertyAccessExpression(left) ? memberType(left, left.name.text) : null;
    }
    return rootName(node.expression);
  }
  return null;
}

function memberType(node, name) {
  let owner = node.parent;
  while (owner && !ts.isClassLike(owner)) owner = owner.parent;
  if (!owner) return null;
  for (const member of owner.members) {
    if (ts.isPropertyDeclaration(member) && member.name.getText() === name && member.type) return rootName(member.type);
    if (ts.isConstructorDeclaration(member)) {
      for (const parameter of member.parameters) {
        if (parameter.name.getText() === name && parameter.type) return rootName(parameter.type);
      }
    }
  }
  return null;
}

/**
 * The packages the application's own source imports for use at run time, by number of
 * files: every non-test .ts file under `srcDir`; an import counts when one of its bindings
 * is used outside a type position (a decorator, a call, `new`, a value) or it is a bare
 * side-effect import. `import type` and bindings used only as types do not count. Node
 * built-ins, path aliases and the repository's own workspace packages are left out.
 * Diagnostics can hide each other (NU0000 and an unreadable bootstrap stop the frontend
 * early), so this is what an app needs regardless of where the frontend stopped.
 */
export function runtimeImports(srcDir, repoDir) {
  const packages = {};
  let count = 0;
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        if (!['node_modules', 'dist', 'test', 'tests', '__tests__', 'e2e', '__mocks__'].includes(entry.name)) walk(full);
      } else if (/\.(m|c)?ts$/.test(entry.name) && !/\.d\.[mc]?ts$/.test(entry.name) && !/\.(spec|test|e2e-spec)\.[mc]?ts$/.test(entry.name)) {
        count += 1;
        for (const name of runtimePackagesOf(full, repoDir)) packages[name] = (packages[name] ?? 0) + 1;
      }
    }
  };
  if (fs.existsSync(srcDir)) walk(srcDir);
  return { files: count, packages: Object.fromEntries(Object.entries(packages).sort(([a], [b]) => a.localeCompare(b))) };
}

function runtimePackagesOf(file, repoDir) {
  const sourceFile = ts.createSourceFile(file, fs.readFileSync(file, 'utf8'), ts.ScriptTarget.Latest, true);
  const valueNames = new Set();
  const visit = (node) => {
    if (ts.isImportDeclaration(node) || ts.isTypeNode(node) || ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node)) return;
    if (ts.isHeritageClause(node) && node.token === ts.SyntaxKind.ImplementsKeyword) return;
    if (ts.isIdentifier(node)) valueNames.add(node.text);
    ts.forEachChild(node, visit);
  };
  visit(sourceFile);
  const found = new Set();
  for (const statement of sourceFile.statements) {
    if (!ts.isImportDeclaration(statement) || !ts.isStringLiteral(statement.moduleSpecifier)) continue;
    const module = statement.moduleSpecifier.text;
    if (module.startsWith('.') || module.startsWith('/')) continue;
    const clause = statement.importClause;
    let runtime = !clause;
    if (clause && !clause.isTypeOnly) {
      const names = [];
      if (clause.name) names.push(clause.name.text);
      const bindings = clause.namedBindings;
      if (bindings && ts.isNamespaceImport(bindings)) names.push(bindings.name.text);
      if (bindings && ts.isNamedImports(bindings)) for (const element of bindings.elements) if (!element.isTypeOnly) names.push(element.name.text);
      runtime = names.some((name) => valueNames.has(name));
    }
    if (!runtime) continue;
    const name = packageName(module);
    if (name.startsWith('node:') || BUILTINS.has(name)) continue;
    const dir = installedDir(path.dirname(file), name, repoDir);
    if (!dir) continue;
    const real = fs.realpathSync(dir);
    if (real.startsWith(fs.realpathSync(repoDir) + path.sep) && !real.includes(`${path.sep}node_modules${path.sep}`)) continue;
    found.add(name);
  }
  return found;
}
