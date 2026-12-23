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
import { packageDirOf } from '../versions.mjs';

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
 *
 * With `{ fold: true }` it also folds constant expressions (`foldConstant`): `*` and `+`
 * of numbers (`+` joins strings too), enum members, properties of `const` object literals,
 * template strings of constants, and @nestjs/throttler's `seconds()` to `weeks()`. Readers
 * opt in; without it every such expression stays a Problem, as before.
 */
export function literal(project, node, options = {}) {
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
      const item = literal(project, element, options);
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
      const item = literal(project, valueNode, options);
      if (item instanceof Problem) return item;
      object[key] = item;
    }
    return object;
  }
  if (options.fold) {
    const folded = foldConstant(project, value, options);
    if (folded !== NOT_CONSTANT) return folded;
  }
  const where = pathValue(project, value);
  if (where !== null) return where;
  return new Problem(node, `\`${shorten(node.getText())}\` is not a literal`);
}

const NOT_CONSTANT = Symbol('not a constant expression');

/**
 * @nestjs/throttler's time helpers (dist/utilities.js, the same in 6.6.0 to 6.8.0),
 * written as the package writes them so that each multiplication rounds as Node's does.
 */
const THROTTLER_TIME = {
  seconds: (howMany) => howMany * 1000,
  minutes: (howMany) => 60 * howMany * THROTTLER_TIME.seconds(1),
  hours: (howMany) => 60 * howMany * THROTTLER_TIME.minutes(1),
  days: (howMany) => 24 * howMany * THROTTLER_TIME.hours(1),
  weeks: (howMany) => 7 * howMany * THROTTLER_TIME.days(1),
};

/**
 * The value of a constant expression `node` (after `followConst`) that `literal` folds
 * with `{ fold: true }`, a Problem, or `NOT_CONSTANT` when `node` is none of these forms:
 *
 * - `a * b` of numbers, `a + b` of numbers or of a string and a string or number;
 * - an enum member (`CronExpression.EVERY_MINUTE`, `Unit['A']`) whose value TypeScript
 *   computes (`checker.getConstantValue`), the application's own or a package's;
 * - `X.key` or `X['key']` of a `const` object literal `X` (the last entry of that name,
 *   through spreads of object literals);
 * - a template string whose parts are strings and numbers;
 * - `seconds(n)`, `minutes(n)`, `hours(n)`, `days(n)` and `weeks(n)` of @nestjs/throttler,
 *   `n` a number.
 *
 * Each operand is folded by `literal` again. The values are computed here, in Node, so
 * they are the ones Node computes. As in `loadTimeProblem`, the application is assumed not
 * to change these `const`s' contents after they are defined; whether a value is
 * initialized when it is read is the caller's check (`loadTimeProblem`, the load order).
 */
function foldConstant(project, node, options) {
  const { checker } = project;
  if (ts.isBinaryExpression(node) && [ts.SyntaxKind.AsteriskToken, ts.SyntaxKind.PlusToken].includes(node.operatorToken.kind)) {
    const left = literal(project, node.left, options);
    if (left instanceof Problem) return left;
    const right = literal(project, node.right, options);
    if (right instanceof Problem) return right;
    if (node.operatorToken.kind === ts.SyntaxKind.AsteriskToken) {
      return typeof left === 'number' && typeof right === 'number' ? left * right : new Problem(node, '`*` takes numbers only here');
    }
    const kinds = new Set([typeof left, typeof right]);
    const ok = [...kinds].every((kind) => kind === 'number' || kind === 'string');
    return ok ? left + right : new Problem(node, '`+` takes numbers and strings only here');
  }
  if (ts.isTemplateExpression(node)) {
    let text = node.head.text;
    for (const span of node.templateSpans) {
      const part = literal(project, span.expression, options);
      if (part instanceof Problem) return part;
      if (typeof part !== 'string' && typeof part !== 'number') return new Problem(span.expression, 'a template string takes strings and numbers only here');
      text += `${part}${span.literal.text}`;
    }
    return text;
  }
  const key = accessKey(node);
  if (key !== null) {
    // `getConstantValue` of the access itself answers for `const enum`s only.
    const symbol = resolveSymbol(checker, ts.isPropertyAccessExpression(node) ? node : node.argumentExpression);
    const member = symbol?.valueDeclaration ?? symbol?.declarations?.[0];
    if (member && ts.isEnumMember(member)) {
      const value = checker.getConstantValue(member);
      return value === undefined ? new Problem(node, `\`${shorten(node.getText())}\` is an enum member whose value is computed while the application runs`) : value;
    }
    const object = constObject(project, node.expression, 0);
    const found = object === null || object instanceof Problem ? object : constProperty(project, object, key, 0);
    if (found instanceof Problem) return new Problem(node, `\`${shorten(node.getText())}\` cannot be read at build time: ${found.message}`);
    if (object === null) return NOT_CONSTANT;
    if (found === null) return new Problem(node, `\`${shorten(node.getText())}\` is not a property this object literal has`);
    return literal(project, found, options);
  }
  if (ts.isCallExpression(node) && !node.questionDotToken) {
    const symbol = resolveSymbol(checker, unwrap(node.expression));
    const declaration = symbol?.valueDeclaration ?? symbol?.declarations?.[0];
    const helper = declaration && packageDirOf(declaration.getSourceFile().fileName, '@nestjs/throttler') && Object.hasOwn(THROTTLER_TIME, symbol.name) ? THROTTLER_TIME[symbol.name] : null;
    if (!helper) return NOT_CONSTANT;
    const [arg, ...extra] = node.arguments;
    if (!arg || extra.length > 0 || ts.isSpreadElement(arg)) return new Problem(node, `\`${symbol.name}()\` takes one number here`);
    const howMany = literal(project, arg, options);
    if (howMany instanceof Problem) return howMany;
    return typeof howMany === 'number' ? helper(howMany) : new Problem(arg, `\`${symbol.name}()\` takes a number here`);
  }
  return NOT_CONSTANT;
}

/** The key `X.key` or `X['key']` (`X[5]`) reads, or null for any other node. */
function accessKey(node) {
  if (node.flags & ts.NodeFlags.OptionalChain) return null;
  if (ts.isPropertyAccessExpression(node)) return ts.isIdentifier(node.name) ? node.name.text : null;
  if (!ts.isElementAccessExpression(node)) return null;
  const argument = unwrap(node.argumentExpression);
  if (ts.isStringLiteralLike(argument)) return argument.text;
  return ts.isNumericLiteral(argument) ? String(Number(argument.text.replace(/_/g, ''))) : null;
}

/**
 * The object literal `node` stands for: followed through `const`s and the properties of
 * object literal `const`s (`RATE_LIMITS.login`). Null when it is no such object, a Problem
 * (its message says why, for the reader's own) when a property on the way cannot be known.
 */
function constObject(project, node, depth) {
  const object = followConst(project.checker, node);
  if (ts.isObjectLiteralExpression(object)) return object;
  const key = accessKey(object);
  if (key === null || depth > 32) return null;
  const base = constObject(project, object.expression, depth + 1);
  if (base === null || base instanceof Problem) return base;
  const found = constProperty(project, base, key, 0);
  return found === null || found instanceof Problem ? found : constObject(project, found, depth + 1);
}

/**
 * The expression of the own property `key` of the object literal `object`: the last entry
 * of that name, through spreads of other object literals (followed through `const`s). Null
 * when it has none, a Problem (its message the reason, to follow the expression that reads
 * it) when the build cannot know: a computed key, a spread of anything else, a method or
 * accessor, `__proto__`.
 */
function constProperty(project, object, key, depth) {
  if (key === '__proto__') return new Problem(object, '`__proto__` is not read as a property here');
  if (depth > 32) return new Problem(object, 'its object literals spread too deep');
  for (let i = object.properties.length - 1; i >= 0; i--) {
    const property = object.properties[i];
    if (ts.isSpreadAssignment(property)) {
      const source = constObject(project, property.expression, depth + 1);
      if (source instanceof Problem) return source;
      if (source === null) return new Problem(property, 'its object literal spreads a value that is not an object literal `const`');
      const found = constProperty(project, source, key, depth + 1);
      if (found !== null) return found;
      continue;
    }
    const name = propertyKey(property.name);
    if (name === null) return new Problem(property.name, 'its object literal has a computed key');
    if (name !== key) continue;
    if (ts.isPropertyAssignment(property)) return property.initializer;
    if (ts.isShorthandPropertyAssignment(property)) {
      const declaration = project.checker.getShorthandAssignmentValueSymbol(property)?.valueDeclaration;
      return declaration && ts.isVariableDeclaration(declaration) && declaration.initializer && declaration.parent.flags & ts.NodeFlags.Const
        ? declaration.initializer
        : new Problem(property, `\`${property.name.text}\` is not a \`const\``);
    }
    return new Problem(property, 'it is a method or accessor');
  }
  return null;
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
export function compiledFile(project, sourceFile) {
  const { program } = project;
  const commandLine = { options: program.getCompilerOptions(), fileNames: [...program.getRootFileNames()], errors: [] };
  const outputs = ts.getOutputFileNames(commandLine, sourceFile.fileName, !ts.sys.useCaseSensitiveFileNames);
  return toPosix(outputs.find((name) => /\.[cm]?js$/.test(name)) ?? sourceFile.fileName.replace(/\.([cm]?)ts$/, '.$1js'));
}

function toPosix(file) {
  return file.split(path.sep).join('/');
}

export function isImportMetaUrl(node) {
  node = unwrap(node);
  return (
    ts.isPropertyAccessExpression(node) &&
    node.name.text === 'url' &&
    ts.isMetaProperty(node.expression) &&
    node.expression.keywordToken === ts.SyntaxKind.ImportKeyword
  );
}

/**
 * Whether the module-level bindings `node` reads, and through module-level `const`s what
 * their initializers read, are initialized when `host`'s decorators run
 * (`project.loads.valueAt`): a Problem at the first that is not (Node throws a
 * `ReferenceError` there, or reads `undefined` from a file that is still loading), else
 * null. Functions are not entered: nothing calls them while the file loads.
 */
export function loadOrderProblem(project, node, host) {
  const { checker } = project;
  const seen = new Set();
  const check = (root, reader, outer) => {
    let problem = null;
    const visit = (n) => {
      if (problem || ts.isFunctionLike(n)) return;
      if (ts.isPropertyAccessExpression(n)) {
        visit(n.expression);
        return;
      }
      if (!ts.isIdentifier(n)) {
        ts.forEachChild(n, visit);
        return;
      }
      const declaration = resolveSymbol(checker, n)?.declarations?.[0];
      // Function declarations are hoisted; the language's, Node's and packages' bindings exist before any file of the application loads.
      if (!declaration || declaration.getSourceFile().isDeclarationFile || ts.isFunctionDeclaration(declaration) || !isModuleLevel(declaration)) return;
      const at = outer ?? n;
      const via = outer ? ` (read through \`${outer.text}\`)` : '';
      const state = project.loads.valueAt(reader, declaration);
      if (state === 'ReferenceError') {
        problem = new Problem(at, `\`${n.text}\`${via} is not initialized yet when this decorator runs (it is declared later, or in a file that is still loading): Node throws a \`ReferenceError\` there`);
      } else if (state === 'undefined') {
        problem = new Problem(at, `\`${n.text}\`${via} is \`undefined\` when this decorator runs: its file is still loading (a circular import)`);
      } else if (ts.isVariableDeclaration(declaration) && declaration.initializer && !seen.has(declaration)) {
        seen.add(declaration);
        problem = check(declaration.initializer, declaration, at);
      }
    };
    visit(root);
    return problem;
  };
  return check(node, host, null);
}

const LOAD_TIME_FORMS = 'literals, object and array literals, classes, enums, module-level `const`s and functions (which it does not call)';

/**
 * Why `node`, an argument of a decorator on `host` (a class declaration), could act or
 * throw while its file loads, as a Problem, or null when evaluating it only reads values
 * that exist then. Decorator arguments run once, when the class is defined; a package
 * decorator that only records metadata is left out of the build, so its arguments must
 * not do anything Node would see: they are literals, object and array literals, template
 * strings and `+` of strings, numbers and booleans (judged by their TypeScript types, as
 * template spans are), functions (not called while the file loads), reads of module-level
 * bindings that are initialized when `host`'s decorators run (`project.loads`,
 * ../loadorder.mjs), properties of values that cannot be `null` or `undefined` then
 * (`valueOf`: an enum, a class, a namespace import, an object or array literal `const`,
 * followed through its properties, shorthands and literal indexes), `source` and `flags` of
 * a regular expression literal, and spreads (`[...X]`, `@Dec(...X)`) of an array literal
 * `const`. A regular expression is only stored: the decorators record their options as
 * metadata, which the build leaves out.
 *
 * Two assumptions, the same for every read here: the application does not change these
 * `const`s' contents after they are defined (no assignment to their properties, no getter
 * defined on them), and nothing replaces the built-in array iterator
 * (`Array.prototype[Symbol.iterator]`, `%ArrayIteratorPrototype%.next`), which a spread
 * calls. Under them, reading or spreading these values runs no code of the application and
 * cannot throw. `allowCall(call)` names further calls that only read (`getSchemaPath(X)`).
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
    // `[...X]`, `@Dec(...X)`: the built-in array iterator over an array literal `const`.
    if (ts.isSpreadElement(n)) {
      const problem = visit(n.expression);
      if (problem) return problem;
      const value = valueOf(project, n.expression, host);
      if (!value?.node || !ts.isArrayLiteralExpression(value.node)) {
        return new Problem(n, `\`${shorten(n.getText())}\` iterates a value that is not known to be an array when this decorator runs: nest-ultrafast spreads array literal \`const\`s here`);
      }
      return null;
    }
    // `'a' + B`: concatenation or addition of primitives runs no code and cannot throw.
    if (ts.isBinaryExpression(n) && n.operatorToken.kind === ts.SyntaxKind.PlusToken) {
      for (const side of [n.left, n.right]) {
        const problem = visit(side);
        if (problem) return problem;
        if (!isScalar(checker.getTypeAtLocation(side))) {
          return new Problem(side, `\`${shorten(side.getText())}\` is not a string, number or boolean: \`+\` takes only those here (it converts other values by calling their methods, or throws)`);
        }
      }
      return null;
    }
    if (ts.isArrayLiteralExpression(n)) {
      for (const element of n.elements) {
        if (ts.isOmittedExpression(element)) continue;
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
      const base = nonNullish(project, n.expression, host);
      if (!base) {
        return new Problem(n.expression, `\`${shorten(n.expression.getText())}\` could be \`null\` or \`undefined\` when this decorator runs: nest-ultrafast reads properties of enums, classes, namespace imports and object literal \`const\`s here`);
      }
      // `RegExp.prototype` getters: only the two that turn it back into text.
      if (base.node && ts.isRegularExpressionLiteral(base.node) && !(ts.isPropertyAccessExpression(n) && ['source', 'flags'].includes(n.name.text))) {
        return new Problem(n, `\`${shorten(n.getText())}\`: nest-ultrafast reads only \`source\` and \`flags\` of a regular expression here`);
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

/**
 * Whether `node` (already checked by `loadTimeProblem`) cannot be `null` or `undefined` when
 * it is read at `at`: its `valueOf`, or null.
 */
function nonNullish(project, node, at) {
  const value = valueOf(project, node, at);
  if (!value) return null;
  if (value.declared) return value;
  const n = value.node;
  const objectLike = ts.isObjectLiteralExpression(n) || ts.isArrayLiteralExpression(n) || ts.isClassExpression(n) || ts.isArrowFunction(n) || ts.isFunctionExpression(n);
  return objectLike || ts.isRegularExpressionLiteral(n) ? value : null;
}

/**
 * What `node` evaluates to when it is read at `at` (a class whose decorators run, or the
 * module-level `const` whose initializer reads it), as far as the build knows it without
 * running code: `{ node, at }` for the literal it evaluates to (`at`: when that literal was
 * evaluated), `{ declared: true }` for a class, enum, enum member, function or namespace,
 * or null. It follows module-level `const`s initialized by then (`project.loads`), and
 * properties, shorthands (`{ X }`) and literal indexes (`ARR[0]`) of the object and array
 * literals they hold (`ownProperty`, through spreads of object literals), when TypeScript
 * took the property's type from an object literal too.
 */
function valueOf(project, node, at, depth = 0) {
  const { checker } = project;
  if (depth > 64) return null;
  node = unwrap(node);
  if (node.flags & ts.NodeFlags.OptionalChain) return null;
  if (
    ts.isObjectLiteralExpression(node) ||
    ts.isArrayLiteralExpression(node) ||
    ts.isClassExpression(node) ||
    ts.isArrowFunction(node) ||
    ts.isFunctionExpression(node) ||
    ts.isRegularExpressionLiteral(node) ||
    ts.isStringLiteral(node) ||
    ts.isNoSubstitutionTemplateLiteral(node) ||
    ts.isNumericLiteral(node)
  ) {
    return { node, at };
  }
  if (ts.isIdentifier(node)) return declaredValue(project, resolveSymbol(checker, node), at, depth);
  if (ts.isPropertyAccessExpression(node)) {
    const base = valueOf(project, node.expression, at, depth + 1);
    if (!base) return null;
    const symbol = resolveSymbol(checker, node);
    if (base.declared) return declaredValue(project, symbol, at, depth);
    if (!ts.isObjectLiteralExpression(base.node)) return null;
    // TypeScript took the property's type from an object literal (not from a declared type).
    const declaration = symbol?.valueDeclaration ?? symbol?.declarations?.[0];
    const fromLiteral = declaration && (ts.isPropertyAssignment(declaration) || ts.isShorthandPropertyAssignment(declaration) || ts.isMethodDeclaration(declaration));
    if (!fromLiteral || !ts.isObjectLiteralExpression(declaration.parent)) return null;
    const found = ownProperty(project, base, node.name.text, depth + 1);
    return found === ABSENT ? null : found;
  }
  if (ts.isElementAccessExpression(node) && ts.isNumericLiteral(unwrap(node.argumentExpression))) {
    const base = valueOf(project, node.expression, at, depth + 1);
    if (!base?.node || !ts.isArrayLiteralExpression(base.node)) return null;
    const index = Number(unwrap(node.argumentExpression).text.replace(/_/g, ''));
    if (!Number.isInteger(index) || index >= base.node.elements.length) return null;
    const elements = base.node.elements.slice(0, index + 1);
    // Before a spread or at a hole, the index is not known to hold this element.
    if (elements.some((e) => ts.isSpreadElement(e) || ts.isOmittedExpression(e))) return null;
    return valueOf(project, elements[index], base.at, depth + 1);
  }
  return null;
}

const ABSENT = { absent: true };

/**
 * The value of the own property `key` of the object literal `object` (`{ node, at }`): the
 * last entry of that name wins, and a spread (`...X`) before it copies `X`'s own properties
 * when `X` is an object literal too. `ABSENT` when it has no such property, null when the
 * build cannot know (a computed key, a getter, a spread of anything else).
 */
function ownProperty(project, { node: object, at }, key, depth) {
  if (depth > 64 || key === '__proto__') return null;
  for (let i = object.properties.length - 1; i >= 0; i--) {
    const property = object.properties[i];
    if (ts.isSpreadAssignment(property)) {
      const source = valueOf(project, property.expression, at, depth + 1);
      if (!source?.node || !ts.isObjectLiteralExpression(source.node)) return null;
      const found = ownProperty(project, source, key, depth + 1);
      if (found !== ABSENT) return found;
      continue;
    }
    const name = propertyKey(property.name);
    if (name === null) return null;
    if (name !== key) continue;
    if (ts.isPropertyAssignment(property)) return valueOf(project, property.initializer, at, depth + 1);
    if (ts.isShorthandPropertyAssignment(property)) {
      return declaredValue(project, aliased(project.checker, project.checker.getShorthandAssignmentValueSymbol(property)), at, depth + 1);
    }
    if (ts.isMethodDeclaration(property)) return { declared: true };
    return null;
  }
  return ABSENT;
}

/** The key a property name stands for, or null when it is computed from something else. */
function propertyKey(name) {
  const node = ts.isComputedPropertyName(name) ? unwrap(name.expression) : name;
  if (ts.isIdentifier(node) && !ts.isComputedPropertyName(name)) return node.text;
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return node.text;
  if (ts.isNumericLiteral(node)) return String(Number(node.text.replace(/_/g, '')));
  return null;
}

/** The value of a declared binding read at `at` (see `valueOf`), or null. */
function declaredValue(project, symbol, at, depth) {
  const declaration = symbol?.valueDeclaration ?? symbol?.declarations?.[0];
  if (!declaration) return null;
  if (ts.isSourceFile(declaration) || ts.isModuleDeclaration(declaration) || ts.isEnumMember(declaration)) return { declared: true };
  const declares = ts.isClassDeclaration(declaration) || ts.isEnumDeclaration(declaration) || ts.isFunctionDeclaration(declaration);
  if (declaration.getSourceFile().isDeclarationFile) return declares ? { declared: true } : null;
  if (!isModuleLevel(declaration) || !initializedAt(project, at, declaration)) return null;
  if (declares) return { declared: true };
  if (ts.isVariableDeclaration(declaration) && declaration.parent.flags & ts.NodeFlags.Const && declaration.initializer) {
    return valueOf(project, declaration.initializer, declaration, depth + 1);
  }
  return null;
}

/**
 * Whether the module-level `declaration` is initialized when `at` is evaluated: a class's
 * decorators (`project.loads.valueAt`, as for the decorator's own reads), or a `const`
 * initializer, which runs after the declarations above it in its file and after the files
 * that finished loading before its file began.
 */
function initializedAt(project, at, declaration) {
  if (ts.isClassLike(at) || declaration.getSourceFile() !== at.getSourceFile()) return project.loads.valueAt(at, declaration) === 'class';
  return ts.isFunctionDeclaration(declaration) || declaration.end <= at.pos;
}

function aliased(checker, symbol) {
  return symbol && symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol;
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

/** A type whose values `+` adds or joins without running code or throwing (no bigint: `1n + 1` throws). */
function isScalar(type) {
  if (type.isUnion()) return type.types.every(isScalar);
  return Boolean(type.flags & (ts.TypeFlags.StringLike | ts.TypeFlags.NumberLike | ts.TypeFlags.BooleanLike | ts.TypeFlags.Null | ts.TypeFlags.Undefined));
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
