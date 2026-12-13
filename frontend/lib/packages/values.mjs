// Literal values of package options, evaluated at build time.
//
// A package's options are only accepted when the build can know them without running
// the application: literals (strings, numbers, booleans, `null`, `undefined`), arrays
// and object literals of them, `const`s holding them, and file system paths built
// with `path`'s `join`/`resolve`/`dirname` from those, `__dirname`,
// `fileURLToPath(import.meta.url)` and `process.cwd()`. Anything else is a located
// problem that names what was found, which the package module turns into its
// diagnostic.
//
// A path that depends on where the compiled module or the process is (`import.meta.url`,
// `process.cwd()`) is not a string here but a `FsPathValue`: Node computes it when the
// application starts, and so does the binary (`nest_ultrafast_runtime::packages::FsPath`).

import path from 'node:path';

import ts from 'typescript';

import { isEsmFile } from '../loadorder.mjs';
import { nodeBuiltinExport, resolveSymbol } from '../symbols.mjs';

/** Where `process.cwd()` is while paths are computed; replaced at the end. */
const CWD = '/__nest_ultrafast_cwd__';

/** A path relative to the compiled module (`base: 'module'`) or to the working directory. */
export class FsPathValue {
  constructor(base, absolute) {
    this.base = base;
    this.absolute = absolute;
  }
}

/** A problem: the node and what is wrong with it. */
export class Problem {
  constructor(node, message) {
    this.node = node;
    this.message = message;
  }
}

export function unwrap(node) {
  while (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isSatisfiesExpression(node) || ts.isNonNullExpression(node)) {
    node = node.expression;
  }
  return node;
}

/**
 * The initializer a `const` identifier stands for, followed through other `const`s,
 * or the node itself.
 */
export function followConst(checker, node) {
  for (let depth = 0; depth < 32; depth++) {
    node = unwrap(node);
    if (!ts.isIdentifier(node)) return node;
    const declaration = resolveSymbol(checker, node)?.declarations?.[0];
    if (!declaration || !ts.isVariableDeclaration(declaration) || !declaration.initializer) return node;
    if (!(declaration.parent.flags & ts.NodeFlags.Const) || !ts.isIdentifier(declaration.name)) return node;
    node = declaration.initializer;
  }
  return node;
}

/**
 * The entries of an object literal (`{ key: value }`, shorthand `{ key }`), following
 * `const`s: `[{ key, keyNode, node }]`, or a Problem.
 */
export function objectEntries(project, node) {
  const object = followConst(project.checker, node);
  if (!ts.isObjectLiteralExpression(object)) return new Problem(node, 'must be an object literal here');
  const entries = [];
  for (const property of object.properties) {
    if (ts.isPropertyAssignment(property)) {
      const key = ts.isIdentifier(property.name) || ts.isStringLiteral(property.name) ? property.name.text : null;
      if (key === null) return new Problem(property.name, 'computed keys are not supported here');
      entries.push({ key, keyNode: property.name, node: property.initializer });
    } else if (ts.isShorthandPropertyAssignment(property)) {
      entries.push({ key: property.name.text, keyNode: property.name, node: property.name });
    } else if (ts.isSpreadAssignment(property)) {
      return new Problem(property, 'spread properties are not supported here');
    } else {
      return new Problem(property, 'methods and accessors are not supported here');
    }
  }
  return entries;
}

/**
 * The value of an expression: a JavaScript value (`undefined` included), an array or
 * plain object of them, an `FsPathValue`, or a Problem.
 */
export function literal(project, node) {
  const { checker } = project;
  const value = followConst(checker, node);
  if (ts.isStringLiteral(value) || ts.isNoSubstitutionTemplateLiteral(value)) return value.text;
  if (ts.isNumericLiteral(value)) return Number(value.text.replace(/_/g, ''));
  if (ts.isPrefixUnaryExpression(value) && value.operator === ts.SyntaxKind.MinusToken && ts.isNumericLiteral(unwrap(value.operand))) {
    return -Number(unwrap(value.operand).text.replace(/_/g, ''));
  }
  if (value.kind === ts.SyntaxKind.TrueKeyword) return true;
  if (value.kind === ts.SyntaxKind.FalseKeyword) return false;
  if (value.kind === ts.SyntaxKind.NullKeyword) return null;
  if (ts.isIdentifier(value) && value.text === 'undefined' && isGlobal(checker, value)) return undefined;
  if (ts.isRegularExpressionLiteral(value)) return new Problem(node, 'a regular expression is not supported here');
  if (ts.isArrowFunction(value) || ts.isFunctionExpression(value)) return new Problem(node, 'a function is not supported here');
  if (ts.isArrayLiteralExpression(value)) {
    const items = [];
    for (const element of value.elements) {
      if (ts.isSpreadElement(element) || ts.isOmittedExpression(element)) return new Problem(element, 'spread elements and holes are not supported here');
      const item = literal(project, element);
      if (item instanceof Problem) return item;
      items.push(item);
    }
    return items;
  }
  if (ts.isObjectLiteralExpression(value)) {
    const entries = objectEntries(project, value);
    if (entries instanceof Problem) return entries;
    const object = {};
    for (const { key, node: valueNode } of entries) {
      const item = literal(project, valueNode);
      if (item instanceof Problem) return item;
      object[key] = item;
    }
    return object;
  }
  const where = pathValue(project, value);
  if (where !== null) return where;
  return new Problem(node, `\`${shorten(node.getText())}\` is not a literal`);
}

/** A path computation (`join(...)`, `__dirname`, ...), a Problem, or null for none. */
function pathValue(project, node) {
  const { checker } = project;
  if (ts.isIdentifier(node) && (node.text === '__dirname' || node.text === '__filename') && isGlobal(checker, node)) {
    const file = node.getSourceFile();
    if (isEsmFile(project.program, file)) return new Problem(node, `\`${node.text}\` is not defined in an ES module`);
    const compiled = compiledFile(project, file);
    return new FsPathValue('module', node.text === '__dirname' ? path.dirname(compiled) : compiled);
  }
  if (!ts.isCallExpression(node)) return null;
  const callee = unwrap(node.expression);
  // `process.cwd()`
  if (ts.isPropertyAccessExpression(callee) && callee.name.text === 'cwd' && ts.isIdentifier(callee.expression) && callee.expression.text === 'process' && isGlobal(checker, callee.expression)) {
    return node.arguments.length === 0 ? new FsPathValue('cwd', CWD) : new Problem(node, '`process.cwd()` takes no arguments');
  }
  const builtin = ts.isIdentifier(callee) || ts.isPropertyAccessExpression(callee) ? nodeBuiltinExport(checker, callee) : null;
  if (!builtin) return null;
  const args = [];
  for (const arg of node.arguments) {
    if (ts.isSpreadElement(arg)) return new Problem(arg, 'spread arguments are not supported here');
    if (builtin.module === 'url' && builtin.name === 'fileURLToPath') {
      if (isImportMetaUrl(arg)) {
        return new FsPathValue('module', compiledFile(project, node.getSourceFile()));
      }
      return new Problem(arg, '`fileURLToPath()` of anything but `import.meta.url` is not supported here');
    }
    const value = literal(project, arg);
    if (value instanceof Problem) return value;
    if (typeof value !== 'string' && !(value instanceof FsPathValue)) return new Problem(arg, 'must be a string or a path here');
    args.push(value);
  }
  if (builtin.module !== 'path' || !['join', 'resolve', 'dirname'].includes(builtin.name)) return null;
  const strings = args.map((a) => (a instanceof FsPathValue ? a.absolute : a));
  if (builtin.name === 'dirname') {
    if (args.length !== 1) return new Problem(node, '`dirname()` takes one path');
    const [only] = args;
    return only instanceof FsPathValue ? new FsPathValue(only.base, path.posix.dirname(only.absolute)) : path.posix.dirname(only);
  }
  if (builtin.name === 'join') {
    const later = args.slice(1).find((a) => a instanceof FsPathValue);
    if (later) return new Problem(node, '`join()` with a computed path after the first argument is not supported here');
    const [first] = args;
    const joined = path.posix.join(...strings);
    return first instanceof FsPathValue ? new FsPathValue(first.base, joined) : joined;
  }
  // `resolve()`: the last absolute argument decides the base, else `process.cwd()`.
  let base = 'cwd';
  for (let i = args.length - 1; i >= 0; i--) {
    const arg = args[i];
    if (arg instanceof FsPathValue) {
      base = arg.base;
      break;
    }
    if (path.posix.isAbsolute(arg)) {
      base = null;
      break;
    }
  }
  const resolved = path.posix.resolve(CWD, ...strings);
  return base === null ? resolved : new FsPathValue(base, resolved);
}

/**
 * The IR form of a path option (`{ base, path }`): a path from the compiled module
 * is relative to the application's directory, one from `process.cwd()` (or a
 * relative string) to the working directory.
 */
export function fsPath(project, value) {
  if (value instanceof FsPathValue) {
    if (value.base === 'module') return { base: 'app', path: path.posix.relative(toPosix(project.appDir), value.absolute) || '.' };
    return { base: 'cwd', path: path.posix.relative(CWD, value.absolute) || '.' };
  }
  return path.posix.isAbsolute(value) ? { base: 'absolute', path: value } : { base: 'cwd', path: value };
}

/** Where TypeScript writes the JavaScript of a source file. */
function compiledFile(project, sourceFile) {
  const { program } = project;
  const commandLine = { options: program.getCompilerOptions(), fileNames: [...program.getRootFileNames()], errors: [] };
  const outputs = ts.getOutputFileNames(commandLine, sourceFile.fileName, !ts.sys.useCaseSensitiveFileNames);
  return toPosix(outputs.find((name) => /\.[cm]?js$/.test(name)) ?? sourceFile.fileName.replace(/\.([cm]?)ts$/, '.$1js'));
}

function toPosix(file) {
  return file.split(path.sep).join('/');
}

function isImportMetaUrl(node) {
  node = unwrap(node);
  return (
    ts.isPropertyAccessExpression(node) &&
    node.name.text === 'url' &&
    ts.isMetaProperty(node.expression) &&
    node.expression.keywordToken === ts.SyntaxKind.ImportKeyword
  );
}

/** A global of the language or of `@types/node`, not a local of the same name. */
function isGlobal(checker, identifier) {
  const declaration = resolveSymbol(checker, identifier)?.declarations?.[0];
  if (!declaration) return identifier.text === 'undefined';
  const file = declaration.getSourceFile();
  return file.isDeclarationFile && /\/node_modules\/(?:typescript\/lib|@types\/node)\//.test(toPosix(file.fileName));
}

function shorten(text) {
  const flat = text.replace(/\s+/g, ' ');
  return flat.length > 60 ? `${flat.slice(0, 57)}...` : flat;
}
