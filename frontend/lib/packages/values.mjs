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

const LOAD_TIME_FORMS = 'literals, object and array literals, classes, enums, module-level `const`s and functions (which it does not call)';

/**
 * Why `node`, an argument of a decorator on `host` (a class declaration), could act or
 * throw while its file loads, as a Problem, or null when evaluating it only reads values
 * that exist then. Decorator arguments run once, when the class is defined; a package
 * decorator that only records metadata is left out of the build, so its arguments must
 * not do anything Node would see: they are literals, object and array literals (no array
 * spread: it iterates), template strings of primitives, functions (not called while the
 * file loads), and reads of module-level bindings that are initialized when `host`'s
 * decorators run (`project.loads`, ../loadorder.mjs), or properties of values that cannot
 * be `null` or `undefined` then (an enum, a class, a namespace import, an object literal
 * `const`). `allowCall(call)` names further calls that only read (`getSchemaPath(X)`).
 */
export function loadTimeProblem(project, node, host, { allowCall = () => false } = {}) {
  const { checker } = project;
  const binding = (identifier, symbol) => {
    if (identifier.text === 'undefined' && isGlobal(checker, identifier)) return null;
    const declaration = symbol?.valueDeclaration ?? symbol?.declarations?.[0];
    if (!declaration) return new Problem(identifier, `\`${identifier.text}\` is not a value here`);
    // The language's and Node's globals, and the exports of packages, exist before any
    // file of the application loads.
    if (ts.isSourceFile(declaration) || declaration.getSourceFile().isDeclarationFile) return null;
    if (!isModuleLevel(declaration)) {
      return new Problem(identifier, `\`${identifier.text}\` is not a value of the module scope: nest-ultrafast accepts ${LOAD_TIME_FORMS} here`);
    }
    const state = project.loads.valueAt(host, declaration);
    if (state === 'ReferenceError') {
      return new Problem(identifier, `\`${identifier.text}\` is not initialized yet when this decorator runs (it is declared later, or in a file that is still loading)`);
    }
    if (state === 'undefined') {
      return new Problem(identifier, `\`${identifier.text}\` is \`undefined\` when this decorator runs: its file is still loading (a circular import)`);
    }
    return null;
  };
  const visit = (n) => {
    n = unwrap(n);
    if (
      ts.isStringLiteral(n) ||
      ts.isNoSubstitutionTemplateLiteral(n) ||
      ts.isNumericLiteral(n) ||
      ts.isBigIntLiteral(n) ||
      ts.isRegularExpressionLiteral(n) ||
      [ts.SyntaxKind.TrueKeyword, ts.SyntaxKind.FalseKeyword, ts.SyntaxKind.NullKeyword].includes(n.kind)
    ) {
      return null;
    }
    if (ts.isPrefixUnaryExpression(n) && [ts.SyntaxKind.MinusToken, ts.SyntaxKind.PlusToken].includes(n.operator) && ts.isNumericLiteral(unwrap(n.operand))) return null;
    // Not called while the file loads.
    if (ts.isArrowFunction(n) || ts.isFunctionExpression(n)) return null;
    if (ts.isTemplateExpression(n)) {
      for (const span of n.templateSpans) {
        const problem = visit(span.expression);
        if (problem) return problem;
        if (!isPrimitive(checker.getTypeAtLocation(span.expression))) {
          return new Problem(span.expression, 'a template string reads only strings, numbers and booleans here');
        }
      }
      return null;
    }
    if (ts.isArrayLiteralExpression(n)) {
      for (const element of n.elements) {
        if (ts.isOmittedExpression(element)) continue;
        if (ts.isSpreadElement(element)) return new Problem(element, 'spread elements are not supported here');
        const problem = visit(element);
        if (problem) return problem;
      }
      return null;
    }
    if (ts.isObjectLiteralExpression(n)) {
      for (const property of n.properties) {
        let problem;
        if (ts.isPropertyAssignment(property)) {
          if (ts.isComputedPropertyName(property.name) && !ts.isStringLiteralLike(unwrap(property.name.expression)) && !ts.isNumericLiteral(unwrap(property.name.expression))) {
            problem = new Problem(property.name, 'computed keys are supported as string or number literals only here');
          } else {
            problem = visit(property.initializer);
          }
        } else if (ts.isShorthandPropertyAssignment(property)) {
          problem = binding(property.name, checker.getShorthandAssignmentValueSymbol(property));
        } else if (ts.isSpreadAssignment(property)) {
          problem = visit(property.expression);
        } else {
          problem = new Problem(property, 'methods and accessors are not supported in an object here');
        }
        if (problem) return problem;
      }
      return null;
    }
    if (ts.isIdentifier(n)) return binding(n, resolveSymbol(checker, n));
    const keyed = ts.isElementAccessExpression(n) && (ts.isStringLiteralLike(unwrap(n.argumentExpression)) || ts.isNumericLiteral(unwrap(n.argumentExpression)));
    if ((ts.isPropertyAccessExpression(n) && !n.questionDotToken) || (keyed && !n.questionDotToken)) {
      const problem = visit(n.expression);
      if (problem) return problem;
      if (!nonNullish(checker, n.expression)) {
        return new Problem(n.expression, `\`${shorten(n.expression.getText())}\` could be \`null\` or \`undefined\` when this decorator runs: nest-ultrafast reads properties of enums, classes, namespace imports and object literal \`const\`s here`);
      }
      // `ns.X` of a namespace import names a binding of another file; a static getter runs code.
      const symbol = ts.isPropertyAccessExpression(n) ? resolveSymbol(checker, n) : null;
      const declaration = symbol?.valueDeclaration ?? symbol?.declarations?.[0];
      if (declaration && ts.isGetAccessorDeclaration(declaration)) return new Problem(n, `\`${shorten(n.getText())}\` is a getter, which runs code here`);
      if (declaration && isModuleLevel(declaration) && !declaration.getSourceFile().isDeclarationFile) return binding(n.name, symbol);
      return null;
    }
    if (ts.isCallExpression(n) && !n.questionDotToken && allowCall(n)) {
      for (const argument of n.arguments) {
        const problem = ts.isSpreadElement(argument) ? new Problem(argument, 'spread arguments are not supported here') : visit(argument);
        if (problem) return problem;
      }
      return null;
    }
    return new Problem(n, `\`${shorten(n.getText())}\` runs code when the class is defined: nest-ultrafast accepts ${LOAD_TIME_FORMS} here`);
  };
  return visit(node);
}

/** Whether `node` (already checked by `loadTimeProblem`) cannot be `null` or `undefined` when it is read. */
function nonNullish(checker, node) {
  node = unwrap(node);
  if (ts.isIdentifier(node) || ts.isPropertyAccessExpression(node)) {
    const symbol = resolveSymbol(checker, node);
    const declaration = symbol?.valueDeclaration ?? symbol?.declarations?.[0];
    if (!declaration) return false;
    if (ts.isSourceFile(declaration) || ts.isModuleDeclaration(declaration)) return true;
    if (ts.isClassDeclaration(declaration) || ts.isEnumDeclaration(declaration) || ts.isFunctionDeclaration(declaration)) return true;
    // An enum member is a string or a number.
    if (ts.isEnumMember(declaration)) return true;
    if (ts.isVariableDeclaration(declaration) && declaration.parent.flags & ts.NodeFlags.Const && declaration.initializer) return objectLike(declaration.initializer);
    // A property of an object literal `const` (`LIMITS.page`), whose value is an object too.
    if (ts.isPropertyAssignment(declaration) && ts.isPropertyAccessExpression(node) && nonNullish(checker, node.expression)) return objectLike(declaration.initializer);
    return false;
  }
  return objectLike(node);
}

function objectLike(node) {
  node = unwrap(node);
  return ts.isObjectLiteralExpression(node) || ts.isArrayLiteralExpression(node) || ts.isClassExpression(node) || ts.isArrowFunction(node) || ts.isFunctionExpression(node);
}

/** A declaration of the module scope: a top-level class, enum, function or variable. */
function isModuleLevel(declaration) {
  if (ts.isVariableDeclaration(declaration)) {
    return ts.isIdentifier(declaration.name) && ts.isVariableStatement(declaration.parent.parent) && ts.isSourceFile(declaration.parent.parent.parent);
  }
  if (ts.isClassDeclaration(declaration) || ts.isEnumDeclaration(declaration) || ts.isFunctionDeclaration(declaration)) return ts.isSourceFile(declaration.parent);
  return false;
}

function isPrimitive(type) {
  if (type.isUnion()) return type.types.every(isPrimitive);
  return Boolean(type.flags & (ts.TypeFlags.StringLike | ts.TypeFlags.NumberLike | ts.TypeFlags.BooleanLike | ts.TypeFlags.BigIntLike | ts.TypeFlags.Null | ts.TypeFlags.Undefined));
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
