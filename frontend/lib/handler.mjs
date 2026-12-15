// Method bodies: the supported JavaScript subset, read into IR statements and
// expressions (crates/nest-ultrafast-translate/src/ir.rs). Anything outside the subset is
// an NU0004 diagnostic at its location, never an approximation.
//
// The subset: `const`, `let`, `if`/`else`, blocks, `return`, expression statements,
// `throw new <Nest HttpException>(...)`; literals, template literals, parameters and
// locals, `this.field`, `this.method(...)`, `this.dependency.method(...)`, `await`,
// property access with a constant key, assignment (`=`, `+=`, `-=`) and `++`/`--`,
// `+ - * / %`, `< <= > >=`, `===`, `!==`, `&&`, `||`, `??`, `!`, unary `-`/`+`, `?:`,
// array literals, object literals with spread, the array methods `push`, `find`,
// `findIndex`, `filter` and `map` (with an arrow function), and the calls `String(x)`,
// `Number(x)`, `JSON.stringify(x)`, `Promise.resolve(x)`, `Promise.all(array)` and
// `console.log(...)` (and `info`, `debug`, `error`, `warn`), and reads of
// `process.env.NAME`. The lines of `@nestjs/common`'s `Logger`: `this.logger.log(...)`
// (and `error`, `warn`, `debug`, `verbose`, `fatal`) of a field `logger = new
// Logger(context, { timestamp })`, and the static `Logger.log(...)`, with arguments
// typed as strings, numbers, booleans, `null` or `undefined` (an object or an error
// prints with `util.inspect` or its stack, which is not reproduced).
//
// Promises: a promise can only be awaited, returned (from a method whose return type
// is a promise, or a route handler, which Nest awaits), or passed to `Promise.all` /
// `Promise.resolve`. Anywhere else it could be dropped while rejected, which crashes
// Node (an unhandled rejection), and nest-ultrafast does not reproduce that.
//
// Guards, interceptors and pipes (M3b): an `ExecutionContext` parameter may only be
// used as `context.switchToHttp().getRequest()`, `context.getHandler()`/`getClass()`
// (as a `Reflector` target, or for `.name`); the request object only for property
// reads and writes; a `CallHandler` only as `next.handle()`, returned by `intercept()`
// as it is or through `.pipe(map(...), tap(...))`. An `ArgumentMetadata` parameter
// only for `metadata.type` and `metadata.data`. The factory of `createParamDecorator()`
// is read like a guard's method, with its `data` parameter a constant of each use.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { classDeclarationOf, isFromPackage, nodeBuiltinExport, packageExport, resolveSymbol } from './symbols.mjs';

/**
 * Property names that some value a method can hold inherits (`toString`,
 * `constructor`, `toUpperCase`, ...). The runtime only models own properties, so these
 * are rejected rather than read as `undefined`. `length` is modelled.
 */
export const INHERITED_NAMES = new Set(
  [Object.prototype, String.prototype, Array.prototype, Number.prototype, Boolean.prototype, Promise.prototype]
    .flatMap((prototype) => Object.getOwnPropertyNames(prototype))
    .filter((name) => name !== 'length'),
);

const BINARY = new Map([
  [ts.SyntaxKind.PlusToken, ['binary', '+']],
  [ts.SyntaxKind.MinusToken, ['binary', '-']],
  [ts.SyntaxKind.AsteriskToken, ['binary', '*']],
  [ts.SyntaxKind.SlashToken, ['binary', '/']],
  [ts.SyntaxKind.PercentToken, ['binary', '%']],
  [ts.SyntaxKind.LessThanToken, ['binary', '<']],
  [ts.SyntaxKind.LessThanEqualsToken, ['binary', '<=']],
  [ts.SyntaxKind.GreaterThanToken, ['binary', '>']],
  [ts.SyntaxKind.GreaterThanEqualsToken, ['binary', '>=']],
  [ts.SyntaxKind.EqualsEqualsEqualsToken, ['binary', '===']],
  [ts.SyntaxKind.ExclamationEqualsEqualsToken, ['binary', '!==']],
  [ts.SyntaxKind.AmpersandAmpersandToken, ['logical', '&&']],
  [ts.SyntaxKind.BarBarToken, ['logical', '||']],
  [ts.SyntaxKind.QuestionQuestionToken, ['logical', '??']],
]);

const PROCESS_ENV_USE = '`process.env` is supported only as `process.env.NAME` or `process.env[\'NAME\']` here, a read of one variable';

const ASSIGNMENT = new Map([
  [ts.SyntaxKind.EqualsToken, '='],
  [ts.SyntaxKind.PlusEqualsToken, '+='],
  [ts.SyntaxKind.MinusEqualsToken, '-='],
]);

const UNARY = new Map([
  [ts.SyntaxKind.ExclamationToken, '!'],
  [ts.SyntaxKind.MinusToken, '-'],
  [ts.SyntaxKind.PlusToken, '+'],
]);

const UPDATE = new Map([
  [ts.SyntaxKind.PlusPlusToken, '++'],
  [ts.SyntaxKind.MinusMinusToken, '--'],
]);

const ARRAY_METHODS = new Set(['push', 'find', 'findIndex', 'filter', 'map', 'some']);

/**
 * Every property name of an Express 5 `req` on Node 22 to 26 (own and inherited). The
 * request object of `getRequest()` models `method`, `url`, `originalUrl`, `headers`,
 * `params`, `query` and `body`; reading any other of these names, or writing any of
 * them, would differ from Node, so it is rejected. Other names (`request.user`) are
 * plain properties the application sets and reads.
 */
const EXPRESS_REQUEST_NAMES = new Set([
  '_addHeaderLine', '_addHeaderLineDistinct', '_addHeaderLines', '_consuming', '_destroy', '_dump',
  '_dumpAndCloseReadable', '_dumped', '_events', '_eventsCount', '_maxListeners', '_parsedUrl',
  '_parsedOriginalUrl', '_read', '_readableState', '_undestroy', 'aborted', 'accepts', 'acceptsCharsets',
  'acceptsEncodings', 'acceptsLanguages', 'addListener', 'app', 'baseUrl', 'body', 'client', 'closed',
  'complete', 'compose', 'connection', 'destroy', 'destroyed', 'drop', 'emit', 'errored', 'eventNames',
  'every', 'filter', 'find', 'flatMap', 'forEach', 'fresh', 'get', 'getMaxListeners', 'header', 'headers',
  'headersDistinct', 'host', 'hostname', 'httpVersion', 'httpVersionMajor', 'httpVersionMinor', 'ip', 'ips',
  'is', 'isPaused', 'iterator', 'joinDuplicateHeaders', 'listenerCount', 'listeners', 'map', 'method', 'next',
  'off', 'on', 'once', 'originalUrl', 'params', 'path', 'pause', 'pipe', 'prependListener',
  'prependOnceListener', 'protocol', 'push', 'query', 'range', 'rawHeaders', 'rawListeners', 'rawTrailers',
  'read', 'readable', 'readableAborted', 'readableBuffer', 'readableDidRead', 'readableEncoding',
  'readableEnded', 'readableFlowing', 'readableHighWaterMark', 'readableLength', 'readableObjectMode',
  'reduce', 'removeAllListeners', 'removeListener', 'res', 'resume', 'route', 'secure', 'setEncoding',
  'setMaxListeners', 'setTimeout', 'signal', 'socket', 'some', 'stale', 'statusCode', 'statusMessage',
  'subdomains', 'take', 'toArray', 'trailers', 'trailersDistinct', 'unpipe', 'unshift', 'upgrade', 'url',
  'wrap', 'xhr',
]);
const MODELED_REQUEST_NAMES = new Set(['method', 'url', 'originalUrl', 'headers', 'params', 'query', 'body']);

/** Keys of Nest's own metadata, which `Reflector` would read back. */
const NEST_METADATA_KEYS = new Set([
  '__catch__', '__controller__', '__customRouteArgs__', '__entryProvider__', '__exceptionFilters__',
  '__filterCatchExceptions__', '__guards__', '__headers__', '__httpCode__', '__injectable__',
  '__interceptors__', '__module_path__', '__module:global__', '__pipes__', '__redirect__',
  '__renderTemplate__', '__responsePassthrough__', '__routeArguments__', '__sse__', '__sseOptions__',
  '__version__', 'design:paramtypes', 'design:type', 'design:returntype', 'host', 'method',
  'optional:paramtypes', 'optional:properties_metadata', 'path', 'scope:options', 'self:paramtypes',
  'self:properties_metadata', 'imports', 'providers', 'controllers', 'exports',
]);

const CONSOLE_METHODS = new Set(['log', 'info', 'debug', 'error', 'warn']);
const LOG_LEVELS = ['log', 'error', 'warn', 'debug', 'verbose', 'fatal'];

class Unsupported extends Error {
  constructor(node, message, help, code = Code.HANDLER_BODY) {
    super(message);
    this.node = node;
    this.help = help;
    this.code = code;
  }
}

/**
 * Reads a method body. `params` are the method's parameters as `[symbol, name]`;
 * `owner` describes the class (see collect.mjs `classInfo`); `route` says whether
 * Nest calls the method as a route handler (it awaits what the handler returns).
 * Returns the IR statements, or null after reporting diagnostics.
 */
export function compileFunction({ program, checker }, method, params, bag, owner, { route = false } = {}) {
  if (method.asteriskToken) {
    bag.at(method, Code.HANDLER_BODY, 'generator methods are not supported');
    return null;
  }
  const async = isAsync(method);
  // A method whose return type is a promise may return one; its callers are checked.
  const signature = checker.getSignatureFromDeclaration(method);
  const returnType = signature && checker.getReturnTypeOfSignature(signature);
  const returnsPromise = async || route || Boolean(returnType && isPromiseType(returnType));
  // `intercept(context, next)` returns an Observable (or a promise of one).
  const returnsObservable = params.some(([, , kind]) => kind === 'callHandler');
  const compiler = new Compiler(program, checker, owner, { async, route, returnsPromise, returnsObservable });
  compiler.assigned = assignedSymbols(checker, method.body);
  for (const [symbol, name, kind = 'value'] of params) compiler.declare(symbol, name, kind);
  return compiler.run(bag, () => compiler.statements(method.body?.statements ?? []));
}

/** The kind of a method parameter, from its declared type. */
export function parameterKind(checker, parameter) {
  const typeName = parameter.type && ts.isTypeReferenceNode(parameter.type) ? parameter.type.typeName : null;
  const exported = typeName && packageExport(checker, typeName, ['@nestjs/common']);
  if (exported?.name === 'ExecutionContext') return 'context';
  if (exported?.name === 'CallHandler') return 'callHandler';
  if (exported?.name === 'ArgumentMetadata') return 'metadata';
  return 'value';
}

/**
 * The statements after `await app.listen()`; `await app.getUrl()` is the URL. `esm`
 * says whether the entry file runs as an ES module (for webpack's hot-reload block).
 */
export function compileBootstrapTail({ program, checker }, statements, appSymbol, bag, { esm = false } = {}) {
  const compiler = new Compiler(program, checker, null, { async: true, route: false, returnsPromise: false });
  compiler.appSymbol = appSymbol;
  compiler.assigned = new Set();
  return compiler.run(bag, () => {
    const out = [];
    for (const statement of statements) {
      if (!isHotReloadBlock(checker, statement)) {
        out.push(...compiler.statement(statement));
        continue;
      }
      // `if (module.hot) { module.hot.accept(); ... }` of webpack's HMR setup, run by
      // plain Node: in CommonJS `module.hot` is undefined and the block is skipped; an
      // ES module has no `module`, so the condition throws and bootstrap() rejects.
      if (esm) {
        out.push({ kind: 'throwError', name: 'ReferenceError', message: 'module is not defined in ES module scope' });
        break;
      }
    }
    return out;
  });
}

/**
 * Exactly `if (module.hot) { module.hot.x(...); ... }` without `else`, where `module`
 * is the ambient CommonJS `module` (`declare const module: any`, or `@types/node`).
 */
function isHotReloadBlock(checker, statement) {
  if (!ts.isIfStatement(statement) || statement.elseStatement || !ts.isBlock(statement.thenStatement)) return false;
  const isModuleHot = (node) => {
    node = unwrap(node);
    if (!ts.isPropertyAccessExpression(node) || node.name.text !== 'hot' || !ts.isIdentifier(node.expression)) return false;
    if (node.expression.text !== 'module') return false;
    const declarations = resolveSymbol(checker, node.expression)?.declarations ?? [];
    return declarations.length > 0 && declarations.every(isAmbient);
  };
  if (!isModuleHot(statement.expression)) return false;
  return statement.thenStatement.statements.every((s) => {
    if (!ts.isExpressionStatement(s) || !ts.isCallExpression(s.expression)) return false;
    const callee = unwrap(s.expression.expression);
    return ts.isPropertyAccessExpression(callee) && isModuleHot(callee.expression);
  });
}

/** A declaration that emits no JavaScript: in a `.d.ts` file or under `declare`. */
function isAmbient(declaration) {
  if (declaration.getSourceFile().isDeclarationFile) return true;
  for (let node = declaration; node && !ts.isSourceFile(node); node = node.parent) {
    if ((ts.canHaveModifiers(node) ? ts.getModifiers(node) ?? [] : []).some((m) => m.kind === ts.SyntaxKind.DeclareKeyword)) return true;
  }
  return false;
}

/** The symbols of the variables a function body assigns or updates. */
function assignedSymbols(checker, body) {
  const assigned = new Set();
  const visit = (node) => {
    let target = null;
    if (ts.isBinaryExpression(node) && ASSIGNMENT.has(node.operatorToken.kind)) target = node.left;
    else if ((ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) && UPDATE.has(node.operator)) target = node.operand;
    if (target && ts.isIdentifier(unwrap(target))) assigned.add(resolveSymbol(checker, unwrap(target)));
    ts.forEachChild(node, visit);
  };
  if (body) visit(body);
  return assigned;
}

/** The method is declared `async`. */
export function isAsync(method) {
  return (ts.getModifiers(method) ?? []).some((m) => m.kind === ts.SyntaxKind.AsyncKeyword);
}

/** `Promise<T>` or `PromiseLike<T>` (or a union with one). */
function isPromiseType(type) {
  if (type.isUnion()) return type.types.some(isPromiseType);
  const name = type.getSymbol()?.name;
  return name === 'Promise' || name === 'PromiseLike';
}

/** Reads a field initializer: an expression without `this` and without locals. */
export function compileInitializer({ program, checker }, expression, bag) {
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  compiler.assigned = new Set();
  return compiler.run(bag, () => compiler.expression(expression));
}

/** `Logger` of @nestjs/common, by its identifier. */
function isNestLogger(checker, node) {
  node = unwrap(node);
  return ts.isIdentifier(node) && packageExport(checker, node, ['@nestjs/common'])?.name === 'Logger';
}

/** `new Logger(...)` of @nestjs/common: the expression, else null. */
export function newNestLogger(checker, node) {
  node = unwrap(node);
  return ts.isNewExpression(node) && isNestLogger(checker, node.expression) ? node : null;
}

/**
 * A field's `new Logger(context, options)` of @nestjs/common: `{ context, timestamp }`
 * (the IR of the context, read when each line is written, and the `timestamp`
 * option), or null after a diagnostic.
 */
export function compileLogger({ program, checker }, created, bag) {
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  compiler.assigned = new Set();
  compiler.constants = true;
  return compiler.run(bag, () => compiler.newLogger(created));
}

/**
 * Reads a provider's `useValue` or a dynamic module's argument: an expression without
 * `this`. `locals` are `[symbol, name]` of the dynamic module method's parameters it may
 * use; module-level `const`s of literals are inlined.
 */
export function compileExpression({ program, checker }, expression, bag, locals = []) {
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  compiler.assigned = new Set();
  compiler.constants = true;
  for (const [symbol, name] of locals) compiler.declare(symbol, name);
  return compiler.run(bag, () => compiler.expression(expression));
}

/**
 * Reads the factory of `createParamDecorator(factory)` for one use of the decorator:
 * `{ params, body }`, or null after a diagnostic. `factory(data, ctx)` runs per
 * request; `data` is what the use passes (a string, or `undefined`), which the body
 * sees as that constant (so `user[data]` reads a constant key); `ctx` is the
 * `ExecutionContext`, used as in guards. Unnamed parameters get names no identifier
 * can have.
 */
export function compileParamFactory({ program, checker }, fn, data, bag) {
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  compiler.assigned = assignedSymbols(checker, fn.body);
  return compiler.run(bag, () => {
    if (!ts.isArrowFunction(fn) && !ts.isFunctionExpression(fn)) {
      throw new Unsupported(fn, 'the factory of `createParamDecorator()` must be an arrow function or a function expression here', PARAM_FACTORY_HELP);
    }
    if (fn.asteriskToken) throw new Unsupported(fn, 'generator functions are not supported');
    if (isAsync(fn)) {
      throw new Unsupported(fn, 'async factories of `createParamDecorator()` are not supported yet', PARAM_FACTORY_HELP);
    }
    if (fn.parameters.length > 2) {
      throw new Unsupported(fn.parameters[2], 'the factory of `createParamDecorator()` gets two arguments: `data` and the `ExecutionContext`', PARAM_FACTORY_HELP);
    }
    const params = ['#data', '#context'];
    fn.parameters.forEach((parameter, i) => {
      if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer) {
        throw new Unsupported(parameter, 'factory parameters must be plain names (no defaults, rest or destructuring) here');
      }
      const name = asciiName(parameter.name);
      const symbol = resolveSymbol(checker, parameter.name);
      if (compiler.assigned.has(symbol)) {
        throw new Unsupported(parameter, `assigning \`${name}\` inside the factory is not supported yet`, PARAM_FACTORY_HELP);
      }
      if (i === 0) compiler.locals.set(symbol, { name, depth: 0, kind: 'data', value: data });
      else compiler.declare(symbol, name, 'context');
      params[i] = name;
    });
    let body;
    if (ts.isBlock(fn.body)) {
      body = compiler.statements(fn.body.statements);
    } else {
      body = [{ kind: 'return', value: compiler.expression(fn.body) }];
    }
    return { params, body };
  });
}

/**
 * Reads a `useFactory` function (arrow or function expression, sync or async):
 * `{ params, async, body }`, or null after a diagnostic. Nest awaits what it returns.
 */
export function compileFactory({ program, checker }, fn, bag, locals = []) {
  const async = isAsync(fn);
  const compiler = new Compiler(program, checker, null, { async, route: false, returnsPromise: true });
  compiler.assigned = assignedSymbols(checker, fn.body);
  compiler.constants = true;
  return compiler.run(bag, () => {
    if (fn.asteriskToken) throw new Unsupported(fn, 'generator functions are not supported');
    for (const [symbol, name] of locals) {
      if (compiler.assigned.has(symbol)) throw new Unsupported(fn, `assigning \`${name}\` inside a factory is not supported yet`);
      compiler.declare(symbol, name);
    }
    const params = fn.parameters.map((parameter) => {
      if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer) {
        throw new Unsupported(parameter, 'factory parameters must be plain names (no defaults, rest or destructuring) here');
      }
      const name = asciiName(parameter.name);
      compiler.declare(resolveSymbol(checker, parameter.name), name);
      return name;
    });
    let body;
    if (ts.isBlock(fn.body)) {
      body = compiler.statements(fn.body.statements);
    } else {
      compiler.promiseOk = true;
      body = [{ kind: 'return', value: compiler.expression(fn.body) }];
    }
    return { params, async, body };
  });
}

class Compiler {
  constructor(program, checker, owner, fn) {
    this.program = program;
    this.checker = checker;
    this.owner = owner;
    this.fn = fn;
    /** symbol -> { name, depth, kind } */
    this.locals = new Map();
    /** How many arrow functions deep the code being read is. */
    this.depth = 0;
    /** The expression being read may be the promise of an async method. */
    this.promiseOk = false;
    /** The expression being read may be an Observable (`intercept()`'s return value). */
    this.observableOk = false;
    /** Symbols the function assigns somewhere. */
    this.assigned = new Set();
    /** The locals of enclosing functions each arrow being read uses: `{ depth, names }`. */
    this.captures = [];
    /** `app` in the statements after `app.listen()`. */
    this.appSymbol = null;
    /** String keys read with `Reflector`, checked against the keys the app sets. */
    this.reflectedKeys = [];
    /** Module-level `const`s of literals are read as their value (provider code). */
    this.constants = false;
  }

  run(bag, read) {
    try {
      return read();
    } catch (error) {
      if (!(error instanceof Unsupported)) throw error;
      bag.at(error.node, error.code, error.message, error.help ? { help: error.help } : undefined);
      return null;
    }
  }

  declare(symbol, name, kind = 'value') {
    this.locals.set(symbol, { name, depth: this.depth, kind });
  }

  statements(list) {
    return list.flatMap((statement) => this.statement(statement));
  }

  /** A statement as zero or more IR statements. */
  statement(node) {
    if (ts.isEmptyStatement(node)) return [];
    if (ts.isBlock(node)) return [{ kind: 'block', body: this.statements(node.statements) }];
    if (ts.isReturnStatement(node)) {
      if (!node.expression) return [{ kind: 'return', value: null }];
      // Nest awaits what a route handler returns, and so does whoever awaits an async
      // method (or calls a method typed to return a promise): they may return a promise.
      this.promiseOk = this.fn.returnsPromise;
      this.observableOk = Boolean(this.fn.returnsObservable);
      return [{ kind: 'return', value: this.expression(node.expression) }];
    }
    if (ts.isIfStatement(node)) {
      return [
        {
          kind: 'if',
          test: this.expression(node.expression),
          then: this.branch(node.thenStatement),
          otherwise: node.elseStatement ? this.branch(node.elseStatement) : [],
        },
      ];
    }
    if (ts.isVariableStatement(node)) return this.variables(node);
    if (ts.isThrowStatement(node)) return [this.throwStatement(node)];
    if (ts.isExpressionStatement(node)) return [{ kind: 'expression', value: this.expression(node.expression) }];
    throw new Unsupported(node, `${describeStatement(node)} statements are not supported yet`, SUBSET_HELP);
  }

  branch(node) {
    return ts.isBlock(node) ? this.statements(node.statements) : this.statement(node);
  }

  variables(node) {
    const flags = node.declarationList.flags;
    const kind = flags & ts.NodeFlags.Const ? 'const' : flags & ts.NodeFlags.Let ? 'let' : null;
    if (!kind) throw new Unsupported(node, 'only `const` and `let` declarations are supported', SUBSET_HELP);
    return node.declarationList.declarations.map((declaration) => {
      if (!ts.isIdentifier(declaration.name)) {
        throw new Unsupported(declaration.name, 'destructuring is not supported yet');
      }
      if (kind === 'const' && !declaration.initializer) {
        throw new Unsupported(declaration, 'a `const` needs an initializer');
      }
      const name = asciiName(declaration.name);
      const symbol = resolveSymbol(this.checker, declaration.name);
      const initializer = declaration.initializer && unwrap(declaration.initializer);
      // `const hasRole = () => ...`: a function called later in the method.
      if (kind === 'const' && initializer && ts.isArrowFunction(initializer)) {
        const value = this.arrow(initializer, false, { stored: true }).arrow;
        this.declare(symbol, name, 'function');
        return { kind, name, value };
      }
      // `const request = context.switchToHttp().getRequest()`
      if (kind === 'const' && initializer && this.isGetRequest(initializer)) {
        const value = this.expression(initializer);
        this.declare(symbol, name, 'request');
        return { kind, name, value };
      }
      const value = declaration.initializer ? this.expression(declaration.initializer) : null;
      this.declare(symbol, name);
      return { kind, name, value };
    });
  }

  throwStatement(node) {
    const thrown = unwrap(node.expression);
    if (!ts.isNewExpression(thrown) || !ts.isIdentifier(thrown.expression)) {
      throw new Unsupported(node.expression, 'only `throw new <HttpException class>(...)` is supported yet', THROW_HELP);
    }
    const exported = packageExport(this.checker, thrown.expression, ['@nestjs/common']);
    if (!exported || !this.isHttpException(thrown.expression)) {
      throw new Unsupported(thrown.expression, `\`${thrown.expression.text}\` is not an HttpException of @nestjs/common`, THROW_HELP);
    }
    const args = [...(thrown.arguments ?? [])];
    for (const arg of args) {
      if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported');
    }
    let status = null;
    if (exported.name === 'HttpException') {
      if (args.length < 2 || args.length > 3) {
        throw new Unsupported(thrown, '`new HttpException()` takes a response, a status and optional options');
      }
      status = constantStatus(this.checker, args[1]);
      if (status === null) {
        throw new Unsupported(args[1], 'the status of `new HttpException()` must be a number between 200 and 599 or an `HttpStatus` member');
      }
    } else if (args.length > 2) {
      throw new Unsupported(thrown, `\`new ${exported.name}()\` takes at most two arguments`);
    }
    // HttpException's status is a constant, passed on as its value.
    const values = args.map((arg, i) => (status !== null && i === 1 ? { kind: 'number', value: String(status) } : this.expression(arg)));
    return { kind: 'throw', exception: exported.name, args: values, status };
  }

  /** The class is HttpException or extends it (as declared in @nestjs/common). */
  isHttpException(identifier) {
    const type = this.checker.getTypeAtLocation(identifier);
    const construct = type.getConstructSignatures()[0];
    if (!construct) return false;
    for (let instance = construct.getReturnType(); instance; ) {
      const symbol = instance.getSymbol();
      if (symbol?.name === 'HttpException' && symbol.declarations?.[0]?.getSourceFile().fileName.includes('/@nestjs/common/')) {
        return true;
      }
      instance = instance.isClassOrInterface() ? this.checker.getBaseTypes(instance)[0] : undefined;
    }
    return false;
  }

  expression(node) {
    node = unwrap(node);
    const promiseOk = this.promiseOk;
    this.promiseOk = false;
    const observableOk = this.observableOk;
    this.observableOk = false;
    if (!observableOk && this.isObservable(node)) {
      throw new Unsupported(node, 'an Observable is supported only as the value `intercept()` returns: `next.handle()`, optionally with `.pipe(map(...), tap(...))`', RX_HELP);
    }
    if (this.appSymbol && ts.isAwaitExpression(node) && this.isAppGetUrl(node.expression)) return { kind: 'appUrl' };
    if (!promiseOk && !ts.isAwaitExpression(node) && isPromiseType(this.checker.getTypeAtLocation(node))) {
      const method = this.calledAsyncMethod(node);
      throw new Unsupported(
        node,
        method ? `\`${method}\` is async: its promise must be awaited or returned here` : 'this promise must be awaited or returned here',
        PROMISE_HELP,
      );
    }
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return this.string(node, node.text);
    if (ts.isNumericLiteral(node)) return { kind: 'number', value: String(Number(node.text)) };
    if (ts.isBigIntLiteral(node)) throw new Unsupported(node, 'BigInt values cannot be serialized by Nest');
    switch (node.kind) {
      case ts.SyntaxKind.TrueKeyword:
        return { kind: 'bool', value: true };
      case ts.SyntaxKind.FalseKeyword:
        return { kind: 'bool', value: false };
      case ts.SyntaxKind.NullKeyword:
        return { kind: 'null' };
      case ts.SyntaxKind.ThisKeyword:
        if (this.entity) return { kind: 'this' };
        throw new Unsupported(node, this.owner ? THIS_USE : '`this` is not supported here', this.owner ? THIS_HELP : undefined);
    }
    if (ts.isIdentifier(node)) return this.identifier(node);
    if (ts.isPropertyAccessExpression(node)) return this.member(node);
    if (ts.isElementAccessExpression(node)) return this.element(node);
    if (ts.isTemplateExpression(node)) {
      return {
        kind: 'template',
        quasis: [this.cooked(node.head), ...node.templateSpans.map((span) => this.cooked(span.literal))],
        values: node.templateSpans.map((span) => this.expression(span.expression)),
      };
    }
    if (ts.isBinaryExpression(node)) {
      const assignment = ASSIGNMENT.get(node.operatorToken.kind);
      if (assignment) {
        return { kind: 'assign', target: this.target(node.left), op: assignment, value: this.expression(node.right) };
      }
      const operator = BINARY.get(node.operatorToken.kind);
      if (!operator) {
        throw new Unsupported(node.operatorToken, `the \`${node.operatorToken.getText()}\` operator is not supported yet`, SUBSET_HELP);
      }
      const [kind, op] = operator;
      return { kind, op, left: this.expression(node.left), right: this.expression(node.right) };
    }
    if (ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) {
      const update = UPDATE.get(node.operator);
      if (update) {
        return { kind: 'update', target: this.target(node.operand), op: update, prefix: ts.isPrefixUnaryExpression(node) };
      }
      const op = ts.isPrefixUnaryExpression(node) ? UNARY.get(node.operator) : null;
      if (!op) throw new Unsupported(node, `the \`${ts.tokenToString(node.operator)}\` operator is not supported yet`, SUBSET_HELP);
      return { kind: 'unary', op, operand: this.expression(node.operand) };
    }
    if (ts.isConditionalExpression(node)) {
      return {
        kind: 'conditional',
        test: this.expression(node.condition),
        then: this.expression(node.whenTrue),
        otherwise: this.expression(node.whenFalse),
      };
    }
    if (ts.isArrayLiteralExpression(node)) {
      return {
        kind: 'array',
        items: node.elements.map((element) => {
          if (ts.isSpreadElement(element) || ts.isOmittedExpression(element)) {
            throw new Unsupported(element, 'spread elements and holes in arrays are not supported yet');
          }
          return this.expression(element);
        }),
      };
    }
    if (ts.isObjectLiteralExpression(node)) return this.object(node);
    if (ts.isCallExpression(node)) return this.call(node);
    if (ts.isAwaitExpression(node)) {
      // A real `await`: the runtime's microtask queue resumes the method in V8's order
      // (crates/nest-ultrafast-runtime/src/js/promise.rs).
      this.promiseOk = true;
      this.observableOk = false;
      return { kind: 'await', value: this.expression(node.expression) };
    }
    if (ts.isNewExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === 'Promise' && this.isGlobal(resolveSymbol(this.checker, node.expression))) {
      return this.delay(node);
    }
    if (ts.isNewExpression(node)) return this.newExpression(node);
    if (ts.isArrowFunction(node) || ts.isFunctionExpression(node)) {
      throw new Unsupported(node, 'functions are supported only as the callback of `find`, `findIndex`, `filter` and `map`', SUBSET_HELP);
    }
    throw new Unsupported(node, 'this expression is not supported yet', SUBSET_HELP);
  }

  string(node, text) {
    if (/[\ud800-\udbff](?![\udc00-\udfff])|(?<![\ud800-\udbff])[\udc00-\udfff]/.test(text)) {
      throw new Unsupported(node, 'strings with lone surrogates are not supported');
    }
    return { kind: 'string', value: text };
  }

  cooked(literal) {
    if (literal.text === undefined) throw new Unsupported(literal, 'invalid escape sequence in a template literal');
    return this.string(literal, literal.text).value;
  }

  identifier(node) {
    const symbol = resolveSymbol(this.checker, node);
    if (this.locals.has(symbol)) {
      const local = this.useLocal(node, symbol);
      // The `data` of a parameter decorator's factory: a constant for each use.
      if (local.kind === 'data') return local.value === undefined ? { kind: 'undefined' } : this.string(node, local.value);
      const uses = {
        context: '`context.switchToHttp().getRequest()`, `context.getHandler()` and `context.getClass()`',
        callHandler: '`next.handle()`',
        metadata: '`metadata.type` and `metadata.data`',
        request: 'reading and writing its properties (`request.user`)',
        function: 'calling it',
      };
      if (uses[local.kind]) {
        throw new Unsupported(node, `\`${node.text}\` can only be used for ${uses[local.kind]} here`, ENHANCER_HELP);
      }
      return { kind: 'local', name: local.name };
    }
    if (this.isGlobal(symbol)) {
      if (node.text === 'undefined') return { kind: 'undefined' };
      if (node.text === 'NaN') return { kind: 'number', value: 'NaN' };
      if (node.text === 'Infinity') return { kind: 'number', value: 'Infinity' };
    }
    if (node.text === 'undefined' && symbol && !symbol.declarations?.length) return { kind: 'undefined' };
    const constant = this.constants ? constantLiteral(symbol) : null;
    if (constant) return this.expression(constant);
    throw new Unsupported(node, `\`${node.text}\` is not a parameter or a local of this method`, SUBSET_HELP);
  }

  /** A global of Node (`console`, `setTimeout`): declared by @types/node, or by the default library. */
  isNodeGlobal(symbol) {
    return (symbol?.declarations ?? []).some((declaration) => {
      const file = declaration.getSourceFile();
      return this.program.isSourceFileDefaultLibrary(file) || file.fileName.includes('/node_modules/@types/node/');
    });
  }

  /** Declared by the TypeScript default library (`NaN`, `String`, `JSON`, ...). */
  isGlobal(symbol) {
    const declaration = symbol?.declarations?.[0];
    return Boolean(declaration && this.program.isSourceFileDefaultLibrary(declaration.getSourceFile()));
  }

  member(node) {
    if (node.questionDotToken) throw new Unsupported(node, 'optional chaining is not supported yet', SUBSET_HELP);
    if (!ts.isIdentifier(node.name)) throw new Unsupported(node.name, 'private names are not supported');
    if (this.isProcessEnv(node.expression)) return this.processEnv(node.name, node.name.text);
    if (this.isProcessEnv(node)) throw new Unsupported(node, PROCESS_ENV_USE, SUBSET_HELP);
    if (isThis(node.expression)) {
      if (this.entity) return { kind: 'member', object: { kind: 'this' }, property: this.propertyName(node.name, node.name.text) };
      return this.thisMember(node, node.name.text);
    }
    const special = this.specialMember(node, node.expression, node.name.text);
    if (special) return special;
    return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(node.name, node.name.text) };
  }

  /** A local, with the enclosing functions' captures recorded. */
  useLocal(node, symbol) {
    const local = this.locals.get(symbol);
    for (const capture of this.captures) {
      if (local.depth < capture.depth) {
        if (capture.stored && this.assigned.has(symbol)) {
          throw new Unsupported(node, `\`${node.text}\` is assigned in this method: a function stored for later may only use variables that are never reassigned`, SUBSET_HELP);
        }
        capture.names.add(local.name);
      }
    }
    return local;
  }

  /** The local behind an identifier expression, if it is one. */
  localOf(node) {
    node = unwrap(node);
    if (!ts.isIdentifier(node)) return null;
    const symbol = resolveSymbol(this.checker, node);
    return this.locals.has(symbol) ? this.useLocal(node, symbol) : null;
  }

  /**
   * `metadata.type`, `request.user`, `context.getClass().name`: property reads on the
   * values of guards, interceptors and pipes. Null for any other object.
   */
  specialMember(node, objectNode, property) {
    const object = unwrap(objectNode);
    const local = this.localOf(object);
    if (local?.kind === 'metadata') {
      if (!['type', 'data'].includes(property)) {
        throw new Unsupported(node, `only \`${object.text}.type\` and \`${object.text}.data\` can be read here`, ENHANCER_HELP);
      }
      return { kind: 'member', object: { kind: 'local', name: local.name }, property };
    }
    if (local?.kind === 'request' || this.isGetRequest(object)) {
      const request = local ? { kind: 'local', name: local.name } : this.expression(object);
      return this.requestMember(node, request, property);
    }
    if (property === 'name' && ts.isCallExpression(object)) {
      const target = this.contextTarget(object);
      if (target) return { kind: 'contextName', context: target.context, target: target.target };
    }
    return null;
  }

  requestMember(node, request, property, write = false) {
    if (property.startsWith('\0') || property === '__proto__') throw new Unsupported(node, 'this request property is not supported');
    if (EXPRESS_REQUEST_NAMES.has(property) || INHERITED_NAMES.has(property)) {
      if (write || !MODELED_REQUEST_NAMES.has(property)) {
        throw new Unsupported(
          node,
          write ? `assigning \`request.${property}\` is not supported` : `\`request.${property}\` is not supported yet`,
          'nest-ultrafast models `method`, `url`, `originalUrl`, `headers`, `params`, `query` and `body` of the request, and properties the application sets itself',
        );
      }
      if (property === 'query') return { kind: 'requestQuery', object: request };
    }
    return { kind: 'member', object: request, property };
  }

  /** `context.switchToHttp().getRequest()` (with or without a type argument). */
  isGetRequest(node) {
    node = unwrap(node);
    if (!ts.isCallExpression(node) || node.arguments.length > 0) return false;
    const callee = unwrap(node.expression);
    if (!ts.isPropertyAccessExpression(callee) || callee.name.text !== 'getRequest') return false;
    const http = unwrap(callee.expression);
    if (!ts.isCallExpression(http) || http.arguments.length > 0) return false;
    const switchTo = unwrap(http.expression);
    return (
      ts.isPropertyAccessExpression(switchTo) &&
      switchTo.name.text === 'switchToHttp' &&
      this.localOf(switchTo.expression)?.kind === 'context'
    );
  }

  /** `context.getHandler()` or `context.getClass()`: `{ context, target }`. */
  contextTarget(node) {
    node = unwrap(node);
    if (!ts.isCallExpression(node) || node.arguments.length > 0) return null;
    const callee = unwrap(node.expression);
    if (!ts.isPropertyAccessExpression(callee)) return null;
    const target = { getHandler: 'handler', getClass: 'class' }[callee.name.text];
    const local = target && this.localOf(callee.expression);
    return local?.kind === 'context' ? { context: local.name, target } : null;
  }

  /** The type of the node is RxJS's `Observable`. */
  isObservable(node) {
    const type = this.checker.getTypeAtLocation(node);
    const symbol = type.getSymbol() ?? type.aliasSymbol;
    const declaration = symbol?.declarations?.[0];
    return Boolean(symbol?.name === 'Observable' && declaration && declaration.getSourceFile().fileName.includes('/node_modules/rxjs/'));
  }

  /** `app.getUrl()` of the bootstrap's `app`. */
  isAppGetUrl(node) {
    node = unwrap(node);
    if (!ts.isCallExpression(node) || node.arguments.length > 0) return false;
    const callee = unwrap(node.expression);
    return (
      ts.isPropertyAccessExpression(callee) &&
      callee.name.text === 'getUrl' &&
      ts.isIdentifier(callee.expression) &&
      resolveSymbol(this.checker, callee.expression) === this.appSymbol
    );
  }

  element(node) {
    if (node.questionDotToken) throw new Unsupported(node, 'optional chaining is not supported yet', SUBSET_HELP);
    if (this.isProcessEnv(node.expression)) {
      const key = unwrap(node.argumentExpression);
      if (!ts.isStringLiteral(key) && !ts.isNoSubstitutionTemplateLiteral(key)) throw new Unsupported(node, PROCESS_ENV_USE, SUBSET_HELP);
      return this.processEnv(key, key.text);
    }
    if (isThis(node.expression) && !this.entity) throw new Unsupported(node, THIS_USE, THIS_HELP);
    const property = this.constantKey(node.argumentExpression);
    const special = this.specialMember(node, node.expression, property);
    if (special) return special;
    return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(node.argumentExpression, property) };
  }

  /** `process` of Node (not a local of that name), `.env`. */
  isProcessEnv(node) {
    node = unwrap(node);
    return (
      ts.isPropertyAccessExpression(node) &&
      !node.questionDotToken &&
      ts.isIdentifier(node.name) &&
      node.name.text === 'env' &&
      ts.isIdentifier(node.expression) &&
      node.expression.text === 'process' &&
      this.isNodeGlobal(resolveSymbol(this.checker, node.expression))
    );
  }

  /**
   * `process.env.NAME`: the variable as a string, or `undefined`. The runtime's
   * `process.env` is the environment the process started with and what the
   * application's packages assigned to it since (`@nestjs/config`'s env files).
   */
  processEnv(node, name) {
    return { kind: 'call', callee: 'process.env', args: [this.string(node, name)] };
  }

  constantKey(node) {
    const key = unwrap(node);
    if (ts.isStringLiteral(key) || ts.isNoSubstitutionTemplateLiteral(key)) return key.text;
    if (ts.isNumericLiteral(key)) return String(Number(key.text));
    // `user[data]` in a parameter decorator's factory: `String(data)`.
    const local = this.localOf(key);
    if (local?.kind === 'data') return local.value === undefined ? 'undefined' : local.value;
    throw new Unsupported(key, 'only constant keys are supported in `object[key]` yet', SUBSET_HELP);
  }

  /** `this.name` read as a value: a field. */
  thisMember(node, name) {
    const owner = this.owner;
    if (!owner) throw new Unsupported(node, '`this` is not supported here');
    if (owner.fields.has(name)) return { kind: 'field', name };
    if (owner.loggers?.has(name)) {
      throw new Unsupported(node, `\`this.${name}\` is a \`Logger\` of @nestjs/common: only its lines can be written here (\`this.${name}.log(...)\`)`, LOGGER_HELP);
    }
    if (owner.deps.has(name)) {
      throw new Unsupported(node, `\`this.${name}\` is an injected provider: only its methods can be called (\`this.${name}.method()\`)`, THIS_HELP);
    }
    if (owner.methods.has(name)) throw new Unsupported(node, `\`this.${name}\` can only be called`, THIS_HELP);
    throw new Unsupported(node, `\`${name}\` is not a field of \`${owner.name}\``, THIS_HELP);
  }

  propertyName(node, name) {
    if (INHERITED_NAMES.has(name) || name === '__proto__') {
      throw new Unsupported(node, `\`${name}\` is inherited from a JavaScript prototype; reading it is not supported`);
    }
    return name;
  }

  /** What an assignment or `++`/`--` writes to. */
  target(node) {
    node = unwrap(node);
    if ((ts.isPropertyAccessExpression(node) || ts.isElementAccessExpression(node)) && (this.isProcessEnv(node.expression) || this.isProcessEnv(node))) {
      throw new Unsupported(node, 'assigning to `process.env` is not supported: it is read only here', SUBSET_HELP);
    }
    if (ts.isIdentifier(node)) {
      const local = this.locals.get(resolveSymbol(this.checker, node));
      if (!local) throw new Unsupported(node, `\`${node.text}\` is not a parameter or a local of this method`, SUBSET_HELP);
      if (local.depth < this.depth) {
        throw new Unsupported(node, 'assigning a variable of the enclosing method inside a callback is not supported yet', SUBSET_HELP);
      }
      return { kind: 'local', name: local.name };
    }
    if (ts.isPropertyAccessExpression(node) && !node.questionDotToken && ts.isIdentifier(node.name)) {
      if (isThis(node.expression) && this.entity) {
        return { kind: 'member', object: { kind: 'this' }, property: this.propertyName(node.name, node.name.text) };
      }
      if (isThis(node.expression)) {
        const name = node.name.text;
        if (!this.owner?.fields.has(name)) this.thisMember(node, name);
        return { kind: 'field', name };
      }
      const local = this.localOf(node.expression);
      if (local?.kind === 'request') return this.requestMember(node, { kind: 'local', name: local.name }, node.name.text, true);
      if (local?.kind === 'metadata') throw new Unsupported(node, 'assigning to `metadata` is not supported', ENHANCER_HELP);
      return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(node.name, node.name.text) };
    }
    if (ts.isElementAccessExpression(node) && !node.questionDotToken && (this.entity || !isThis(node.expression))) {
      const property = this.constantKey(node.argumentExpression);
      const local = this.localOf(node.expression);
      if (local?.kind === 'request') return this.requestMember(node, { kind: 'local', name: local.name }, property, true);
      if (local?.kind === 'metadata') throw new Unsupported(node, 'assigning to `metadata` is not supported', ENHANCER_HELP);
      return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(node.argumentExpression, property) };
    }
    throw new Unsupported(node, 'only variables, `this.field` and `object.property` can be assigned', SUBSET_HELP);
  }

  object(node) {
    const properties = [];
    for (const property of node.properties) {
      if (ts.isShorthandPropertyAssignment(property)) {
        if (property.objectAssignmentInitializer) throw new Unsupported(property, 'this property is not supported');
        // `{ id }`: the value is the variable `id`, not the property symbol.
        const symbol = this.checker.getShorthandAssignmentValueSymbol(property);
        const value = this.locals.has(symbol) ? { kind: 'local', name: this.locals.get(symbol).name } : this.identifier(property.name);
        properties.push({ kind: 'property', key: this.objectKey(property.name, property.name.text), value });
      } else if (ts.isPropertyAssignment(property)) {
        const name = property.name;
        let key;
        if (ts.isIdentifier(name) || ts.isStringLiteral(name) || ts.isNoSubstitutionTemplateLiteral(name)) key = name.text;
        else if (ts.isNumericLiteral(name)) key = String(Number(name.text));
        else throw new Unsupported(name, 'computed and private property names are not supported yet');
        properties.push({ kind: 'property', key: this.objectKey(name, key), value: this.expression(property.initializer) });
      } else if (ts.isSpreadAssignment(property)) {
        properties.push({ kind: 'spread', value: this.expression(property.expression) });
      } else {
        throw new Unsupported(property, 'only `key: value`, shorthand and spread properties are supported in object literals yet');
      }
    }
    return { kind: 'object', properties };
  }

  objectKey(node, key) {
    if (key === '__proto__') throw new Unsupported(node, '`__proto__` keys are not supported');
    return this.string(node, key).value;
  }

  call(node) {
    if (node.questionDotToken) throw new Unsupported(node, 'optional calls are not supported');
    for (const arg of node.arguments) {
      if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported yet');
    }
    const callee = unwrap(node.expression);
    const special = this.enhancerCall(node, callee);
    if (special) return special;
    if (ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.name) && !callee.questionDotToken) {
      const name = callee.name.text;
      const receiver = unwrap(callee.expression);
      // `this.method(...)`
      if (isThis(receiver) && this.owner?.methods.has(name)) {
        return this.methodCall(node, { kind: 'this' }, this.owner.declaration, this.owner.methods.get(name));
      }
      // `this.logger.log(...)` of a field `logger = new Logger(...)`
      if (ts.isPropertyAccessExpression(receiver) && isThis(receiver.expression) && ts.isIdentifier(receiver.name) && this.owner?.loggers?.has(receiver.name.text)) {
        return this.logCall(node, name, this.owner.loggers.get(receiver.name.text));
      }
      // `Logger.log(...)`
      if (isNestLogger(this.checker, receiver)) return this.logCall(node, name, null);
      // `this.dependency.method(...)`
      if (ts.isPropertyAccessExpression(receiver) && isThis(receiver.expression) && ts.isIdentifier(receiver.name)) {
        const dependency = receiver.name.text;
        if (this.owner?.deps.has(dependency)) {
          const target = this.owner.deps.get(dependency);
          const method = target && findMethod(target, name);
          if (method) return this.methodCall(node, { kind: 'dependency', name: dependency }, target, method);
          // A method the type declares without a body (an interface, an abstract
          // class): called by name on whatever the token's provider is.
          const declared = this.checker.getTypeAtLocation(receiver).getProperty(name);
          // A package's injectable (`EventEmitter2`): only the methods its support has.
          const packageType = this.owner.packageTypes?.get(dependency);
          if (packageType && !packageType.methods.includes(name)) {
            throw new Unsupported(
              callee.name,
              `\`${name}()\` of \`${packageType.name}\` (${packageType.specifier}) is not supported yet`,
              `nest-ultrafast supports ${packageType.methods.map((m) => `\`${m}()\``).join(', ')} of \`${packageType.name}\``,
              Code.PACKAGE,
            );
          }
          if (declared && this.checker.getTypeOfSymbolAtLocation(declared, receiver).getCallSignatures().length > 0) {
            return {
              kind: 'methodCall',
              receiver: { kind: 'dependency', name: dependency },
              class: null,
              method: name,
              args: node.arguments.map((arg) => this.expression(arg)),
            };
          }
          throw new Unsupported(callee.name, `\`${name}\` is not a method of \`${target?.name?.text ?? dependency}\` that can be called here`, THIS_HELP);
        }
      }
      // `array.push(...)`, `array.find((x) => ...)`, ... An `any` receiver (such as
      // `request.user.roles`) gets the same TypeError as in Node unless it is an array.
      if (ARRAY_METHODS.has(name) && (this.isArray(receiver) || this.isAny(receiver))) return this.arrayCall(node, callee, name);
      // `Promise.resolve(x)`, `Promise.all(array)`
      if (ts.isIdentifier(receiver) && receiver.text === 'Promise' && this.isGlobal(resolveSymbol(this.checker, receiver))) {
        return this.promiseCall(node, name);
      }
      // `console.log(...)`
      if (ts.isIdentifier(receiver) && receiver.text === 'console' && this.isNodeGlobal(resolveSymbol(this.checker, receiver))) {
        if (!CONSOLE_METHODS.has(name)) throw new Unsupported(node, `\`console.${name}()\` is not supported yet`, SUBSET_HELP);
        return { kind: 'call', callee: `console.${name}`, args: node.arguments.map((arg) => this.expression(arg)) };
      }
      // `Object.assign(target, ...sources)`
      if (ts.isIdentifier(receiver) && receiver.text === 'Object' && name === 'assign' && this.isGlobal(resolveSymbol(this.checker, receiver))) {
        if (node.arguments.length === 0) throw new Unsupported(node, '`Object.assign()` needs a target');
        return { kind: 'call', callee: 'Object.assign', args: node.arguments.map((arg) => this.expression(arg)) };
      }
      if (['then', 'catch', 'finally'].includes(name) && isPromiseType(this.checker.getTypeAtLocation(receiver))) {
        throw new Unsupported(callee.name, `\`.${name}()\` is not supported: write \`await\` instead`, PROMISE_HELP);
      }
    }
    let name = null;
    if (ts.isIdentifier(callee) && ['parseInt', 'isNaN'].includes(callee.text) && this.isGlobal(resolveSymbol(this.checker, callee))) {
      const args = [...node.arguments];
      if (callee.text === 'parseInt' && args.length === 2) {
        const radix = unwrap(args[1]);
        if (!ts.isNumericLiteral(radix) || Number(radix.text) !== 10) {
          throw new Unsupported(args[1], '`parseInt()` is supported with no radix or the radix `10` here');
        }
      } else if (args.length > 1) {
        throw new Unsupported(node, `only \`${callee.text}(value)\` with one argument is supported`);
      }
      return { kind: 'call', callee: callee.text, args: args.map((arg) => this.expression(arg)) };
    }
    // `randomUUID()` imported from `node:crypto` (or `crypto`)
    const builtin = ts.isIdentifier(callee) || ts.isPropertyAccessExpression(callee) ? nodeBuiltinExport(this.checker, callee) : null;
    if (builtin?.module === 'crypto' && builtin.name === 'randomUUID') {
      if (node.arguments.length > 0) throw new Unsupported(node, '`randomUUID()` is supported without options here');
      return { kind: 'call', callee: 'crypto.randomUUID', args: [] };
    }
    if (
      ts.isPropertyAccessExpression(callee) &&
      ts.isIdentifier(callee.expression) &&
      callee.expression.text === 'Date' &&
      callee.name.text === 'now' &&
      this.isGlobal(resolveSymbol(this.checker, callee.expression))
    ) {
      if (node.arguments.length > 0) throw new Unsupported(node, '`Date.now()` takes no arguments');
      return { kind: 'call', callee: 'Date.now', args: [] };
    }
    if (ts.isIdentifier(callee) && ['String', 'Number'].includes(callee.text) && this.isGlobal(resolveSymbol(this.checker, callee))) {
      name = callee.text;
    } else if (
      ts.isPropertyAccessExpression(callee) &&
      ts.isIdentifier(callee.expression) &&
      callee.expression.text === 'JSON' &&
      callee.name.text === 'stringify' &&
      this.isGlobal(resolveSymbol(this.checker, callee.expression))
    ) {
      name = 'JSON.stringify';
    }
    if (!name) throw new Unsupported(node, 'this call is not supported yet', SUBSET_HELP);
    if (node.arguments.length > 1) {
      throw new Unsupported(node, `only \`${name}(value)\` with one argument is supported`);
    }
    return { kind: 'call', callee: name, args: node.arguments.map((arg) => this.expression(arg)) };
  }

  /**
   * The calls of guards, interceptors and the bootstrap: `getRequest()`,
   * `next.handle()`, `observable.pipe(...)`, `this.reflector.get(...)`, a local
   * function. Null for any other call.
   */
  enhancerCall(node, callee) {
    const getRequest = this.getRequestContext(node);
    if (getRequest) return { kind: 'contextRequest', context: getRequest };
    if (this.contextTarget(node)) {
      throw new Unsupported(node, '`context.getHandler()` and `context.getClass()` can only be passed to a `Reflector` method or read for `.name` here', ENHANCER_HELP);
    }
    if (ts.isIdentifier(callee)) {
      const local = this.localOf(callee);
      if (local?.kind === 'function') {
        if (node.arguments.length > 3) throw new Unsupported(node, 'a local function takes at most three arguments here');
        return { kind: 'localCall', name: local.name, args: node.arguments.map((arg) => this.expression(arg)) };
      }
      return null;
    }
    if (!ts.isPropertyAccessExpression(callee) || !ts.isIdentifier(callee.name)) return null;
    const name = callee.name.text;
    const receiver = unwrap(callee.expression);
    // `next.handle()`
    const local = this.localOf(receiver);
    if (local?.kind === 'callHandler') {
      if (name !== 'handle' || node.arguments.length > 0) {
        throw new Unsupported(node, `only \`${receiver.getText()}.handle()\` is supported here`, RX_HELP);
      }
      return { kind: 'handle', next: local.name };
    }
    if (local?.kind === 'context') {
      throw new Unsupported(node, `\`${receiver.getText()}.${name}()\` is not supported yet`, ENHANCER_HELP);
    }
    // `observable.pipe(map(...), tap(...))`
    if (name === 'pipe' && this.isObservable(receiver)) {
      this.observableOk = true;
      const source = this.expression(receiver);
      const operators = node.arguments.map((arg) => this.rxOperator(arg));
      return { kind: 'rxPipe', source, callee: callee.getText(), operators };
    }
    // `this.reflector.get(...)`
    if (ts.isPropertyAccessExpression(receiver) && isThis(receiver.expression) && ts.isIdentifier(receiver.name)) {
      const target = this.owner?.deps.get(receiver.name.text);
      if (target && isReflector(target)) return this.reflectCall(node, name);
    }
    return null;
  }

  getRequestContext(node) {
    if (!this.isGetRequest(node)) return null;
    const switchTo = unwrap(unwrap(unwrap(unwrap(node).expression).expression).expression);
    return this.localOf(switchTo.expression).name;
  }

  /** `map(callback)` or `tap(callback)` of RxJS. */
  rxOperator(arg) {
    const call = unwrap(arg);
    const exported = ts.isCallExpression(call) && ts.isIdentifier(call.expression) ? packageExport(this.checker, call.expression, ['rxjs']) : null;
    if (!exported || !['map', 'tap'].includes(exported.name)) {
      throw new Unsupported(arg, 'only the RxJS operators `map(callback)` and `tap(callback)` are supported yet', RX_HELP);
    }
    const [callback, ...rest] = call.arguments;
    if (!callback || rest.length > 0 || !ts.isArrowFunction(unwrap(callback))) {
      throw new Unsupported(call, `\`${exported.name}()\` takes one arrow function here`, RX_HELP);
    }
    const { arrow, captures } = this.arrow(unwrap(callback), false, { stored: true, maxParams: 2 });
    for (const local of this.locals.values()) {
      if (local.kind === 'function' && captures.includes(local.name)) {
        throw new Unsupported(callback, `\`${local.name}\` is a local function: an operator callback cannot call it yet`, RX_HELP);
      }
    }
    return { kind: exported.name, callback: arrow, captures };
  }

  /** `this.reflector.get(key, target)`, `getAllAndOverride(key, [targets])`, `getAllAndMerge(...)`. */
  reflectCall(node, method) {
    if (!['get', 'getAllAndOverride', 'getAllAndMerge'].includes(method)) {
      throw new Unsupported(node, `\`Reflector.${method}()\` is not supported yet`, ENHANCER_HELP);
    }
    const [keyNode, targetsNode, ...rest] = node.arguments;
    if (!keyNode || !targetsNode || rest.length > 0) throw new Unsupported(node, `\`${method}()\` takes a key and its targets`, ENHANCER_HELP);
    const key = this.metadataKey(keyNode);
    const list = method === 'get' ? [targetsNode] : ts.isArrayLiteralExpression(unwrap(targetsNode)) ? unwrap(targetsNode).elements : null;
    if (!list) throw new Unsupported(targetsNode, `\`${method}()\` takes an array literal of \`context.getHandler()\` and \`context.getClass()\` here`, ENHANCER_HELP);
    const targets = list.map((element) => {
      const target = this.contextTarget(element);
      if (!target) throw new Unsupported(element, 'a `Reflector` target must be `context.getHandler()` or `context.getClass()` here', ENHANCER_HELP);
      return target;
    });
    if (targets.length === 0 || targets.some((t) => t.context !== targets[0].context)) {
      throw new Unsupported(targetsNode, 'the targets must come from one `ExecutionContext`', ENHANCER_HELP);
    }
    return { kind: 'reflect', method, key, context: targets[0].context, targets: targets.map((t) => t.target) };
  }

  /** A metadata key: a string, or a decorator made with `Reflector.createDecorator()`. */
  metadataKey(node) {
    const key = metadataKeyOf(this.checker, node);
    if (!key) {
      throw new Unsupported(node, 'a metadata key must be a string literal, a `const` string or a decorator made with `Reflector.createDecorator()` here', ENHANCER_HELP);
    }
    if (key.kind === 'string') {
      if (NEST_METADATA_KEYS.has(key.value)) throw new Unsupported(node, `\`${key.value}\` is one of Nest's own metadata keys; reading it is not supported`, ENHANCER_HELP);
      reflectedStringKeys.push({ key: key.value, node });
    }
    return key;
  }

  /**
   * `new Promise((resolve) => setTimeout(resolve, ms))`, the one promise a program
   * builds itself: fulfilled with `undefined` by a timer (`js/timers.rs`).
   */
  delay(node) {
    const fail = () => {
      throw new Unsupported(node, '`new Promise()` is supported only as `new Promise((resolve) => setTimeout(resolve, ms))` yet', PROMISE_HELP);
    };
    const [executor, ...rest] = node.arguments ?? [];
    const fn = executor && unwrap(executor);
    if (!fn || rest.length > 0 || !(ts.isArrowFunction(fn) || ts.isFunctionExpression(fn))) fail();
    if ((ts.getModifiers(fn) ?? []).length > 0 || fn.parameters.length !== 1 || !ts.isIdentifier(fn.parameters[0].name)) fail();
    const resolve = resolveSymbol(this.checker, fn.parameters[0].name);
    let call = fn.body;
    if (ts.isBlock(call)) {
      const [only, ...more] = call.statements;
      if (!only || more.length > 0 || !ts.isExpressionStatement(only)) fail();
      call = only.expression;
    }
    call = unwrap(call);
    if (!ts.isCallExpression(call) || !ts.isIdentifier(unwrap(call.expression)) || call.arguments.length !== 2) fail();
    const timer = resolveSymbol(this.checker, unwrap(call.expression));
    if (unwrap(call.expression).text !== 'setTimeout' || !this.isNodeGlobal(timer)) fail();
    const [callback, ms] = call.arguments;
    if (!ts.isIdentifier(unwrap(callback)) || resolveSymbol(this.checker, unwrap(callback)) !== resolve) fail();
    if (ts.isSpreadElement(ms)) fail();
    return { kind: 'delay', ms: this.expression(ms) };
  }

  /** `new Entity(...)` of a class of the application without decorators ([`compileEntities`]). */
  /**
   * A line of `Logger`: `this.logger.<level>(...)` of a field's `logger` (`{ context,
   * timestamp }`), or the static `Logger.<level>(...)` (`logger` null).
   */
  logCall(node, method, logger) {
    if (!LOG_LEVELS.includes(method)) {
      throw new Unsupported(node.expression, `\`${method}()\` of \`Logger\` is not supported yet`, LOGGER_HELP);
    }
    for (const arg of node.arguments) {
      const type = this.checker.getTypeAtLocation(arg);
      const parts = type.isUnion() ? type.types : [type];
      if (parts.some((t) => t.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown))) {
        throw new Unsupported(
          arg,
          "a `Logger` argument typed `any` or `unknown` is not supported: it may hold an error or an object, which Nest's `ConsoleLogger` prints with its stack or with `util.inspect`, and nest-ultrafast does not reproduce those",
          LOGGER_HELP,
        );
      }
      const primitive = (t) => (t.flags & (ts.TypeFlags.StringLike | ts.TypeFlags.NumberLike | ts.TypeFlags.BooleanLike | ts.TypeFlags.Undefined | ts.TypeFlags.Null | ts.TypeFlags.Void)) !== 0;
      if (!parts.every(primitive)) {
        throw new Unsupported(
          arg,
          "printing an object or an error with Nest's logger is not supported yet: `ConsoleLogger` prints an object with `util.inspect` (a plain object after the message as structured params) and an error with its stack",
          LOGGER_HELP,
        );
      }
    }
    const args = node.arguments.map((arg) => this.expression(arg));
    if (!logger) return { kind: 'log', level: method, args };
    return { kind: 'log', level: method, logger: logger.context, timestamp: logger.timestamp, args };
  }

  /** `new Logger(context, options)` of @nestjs/common: `{ context, timestamp }`. */
  newLogger(created) {
    const [context, options, ...rest] = created.arguments ?? [];
    if (rest.length > 0) throw new Unsupported(rest[0], '`new Logger()` takes a context and options', LOGGER_HELP);
    for (const arg of created.arguments ?? []) {
      if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported yet', LOGGER_HELP);
    }
    let timestamp = false;
    if (options) {
      const value = unwrap(options);
      if (!ts.isObjectLiteralExpression(value)) {
        throw new Unsupported(options, 'the options of `new Logger(context, options)` must be written here: `{ timestamp: true }`', LOGGER_HELP);
      }
      for (const property of value.properties) {
        const key = ts.isPropertyAssignment(property) && (ts.isIdentifier(property.name) || ts.isStringLiteral(property.name)) ? property.name.text : null;
        if (key !== 'timestamp') throw new Unsupported(property, '`timestamp` is the only option of `new Logger(context, options)`', LOGGER_HELP);
        const flag = unwrap(property.initializer);
        if (flag.kind === ts.SyntaxKind.TrueKeyword) timestamp = true;
        else if (flag.kind === ts.SyntaxKind.FalseKeyword) timestamp = false;
        else throw new Unsupported(property.initializer, 'the `timestamp` option must be `true` or `false` written here', LOGGER_HELP);
      }
    }
    if (!context) return { context: { kind: 'undefined' }, timestamp };
    return { context: this.loggerContext(context), timestamp };
  }

  /**
   * The context of `new Logger(context)`: `X.name` of a class of the application, or a
   * string known when the application is built (a literal, a `const`, a template of
   * them).
   */
  loggerContext(node) {
    node = unwrap(node);
    if (ts.isPropertyAccessExpression(node) && ts.isIdentifier(node.name) && node.name.text === 'name' && ts.isIdentifier(unwrap(node.expression))) {
      const declaration = resolveSymbol(this.checker, unwrap(node.expression))?.declarations?.find(ts.isClassDeclaration);
      if (declaration && !isFromPackage(declaration)) {
        const ownName = declaration.members.some((m) => m.name && ts.isIdentifier(m.name) && m.name.text === 'name' && (ts.getModifiers(m) ?? []).some((x) => x.kind === ts.SyntaxKind.StaticKeyword));
        if (!declaration.name || ownName) throw new Unsupported(node, 'the context of `new Logger(X.name)` needs a class with a name of its own here', LOGGER_HELP);
        return this.string(node, declaration.name.text);
      }
    }
    const parts = (t) => (t.isUnion() ? t.types : [t]);
    if (!parts(this.checker.getTypeAtLocation(node)).every((t) => t.flags & (ts.TypeFlags.StringLike | ts.TypeFlags.Undefined))) {
      throw new Unsupported(node, 'the context of `new Logger(context)` must be a string here: `X.name` of a class, a literal or a `const`', LOGGER_HELP);
    }
    return this.expression(node);
  }

  newExpression(node) {
    const callee = unwrap(node.expression);
    const declaration = ts.isIdentifier(callee) ? classDeclarationOf(this.checker, callee) : null;
    if (!declaration || isFromPackage(declaration)) {
      throw new Unsupported(node, '`new` is supported for classes of this application only', ENTITY_HELP);
    }
    for (const arg of node.arguments ?? []) {
      if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported yet');
    }
    return { kind: 'new', class: entityId(declaration), args: (node.arguments ?? []).map((arg) => this.expression(arg)) };
  }

  isAny(expression) {
    return Boolean(this.checker.getTypeAtLocation(expression).flags & ts.TypeFlags.Any);
  }

  /** `Promise.resolve(x)` (`x` may be a promise) or `Promise.all(array)`. */
  promiseCall(node, name) {
    const args = [...node.arguments];
    if (name === 'resolve') {
      if (args.length > 1) throw new Unsupported(node, 'only `Promise.resolve(value)` with one argument is supported');
      this.promiseOk = true;
      return { kind: 'call', callee: 'Promise.resolve', args: args.map((arg) => this.expression(arg)) };
    }
    if (name === 'all') {
      if (args.length !== 1) throw new Unsupported(node, '`Promise.all()` takes one array here', PROMISE_HELP);
      return { kind: 'call', callee: 'Promise.all', args: [this.promiseArray(args[0])] };
    }
    throw new Unsupported(node, `\`Promise.${name}()\` is not supported yet`, PROMISE_HELP);
  }

  /** The argument of `Promise.all`: an array literal or `array.map(callback)` of promises. */
  promiseArray(node) {
    node = unwrap(node);
    if (ts.isArrayLiteralExpression(node)) {
      return {
        kind: 'array',
        items: node.elements.map((element) => {
          if (ts.isSpreadElement(element) || ts.isOmittedExpression(element)) {
            throw new Unsupported(element, 'spread elements and holes in arrays are not supported yet');
          }
          this.promiseOk = true;
          return this.expression(element);
        }),
      };
    }
    const callee = ts.isCallExpression(node) ? unwrap(node.expression) : null;
    if (
      callee &&
      !node.questionDotToken &&
      ts.isPropertyAccessExpression(callee) &&
      ts.isIdentifier(callee.name) &&
      callee.name.text === 'map' &&
      this.isArray(unwrap(callee.expression))
    ) {
      return this.arrayCall(node, callee, 'map', { promiseCallback: true });
    }
    if (!this.isArray(node)) throw new Unsupported(node, '`Promise.all()` takes an array here', PROMISE_HELP);
    return this.expression(node);
  }

  /** The name of the async method of the application that `node` calls, if it is one. */
  calledAsyncMethod(node) {
    if (!ts.isCallExpression(node)) return null;
    const declaration = this.checker.getResolvedSignature(node)?.getDeclaration();
    return declaration && ts.isMethodDeclaration(declaration) && isAsync(declaration) ? declaration.name.getText() : null;
  }

  /** A call of a method of the application. */
  methodCall(node, receiver, targetClass, method) {
    return {
      kind: 'methodCall',
      receiver,
      class: this.owner.idOf(targetClass),
      method: method.name.text,
      args: node.arguments.map((arg) => this.expression(arg)),
    };
  }

  isArray(expression) {
    const type = this.checker.getTypeAtLocation(expression);
    return this.checker.isArrayType(type) || this.checker.isTupleType(type);
  }

  arrayCall(node, callee, method, { promiseCallback = false } = {}) {
    const object = this.expression(callee.expression);
    let args;
    if (method === 'push') {
      args = node.arguments.map((arg) => this.expression(arg));
    } else {
      const [callback, ...rest] = node.arguments;
      if (!callback || rest.length > 0 || !ts.isArrowFunction(unwrap(callback))) {
        throw new Unsupported(node, `\`${method}()\` takes one arrow function here`, SUBSET_HELP);
      }
      args = [this.arrow(unwrap(callback), promiseCallback)];
    }
    return { kind: 'arrayCall', method, object, args, callee: callee.getText() };
  }

  /**
   * `(item, index, array) => expression` or `=> { statements }`. The callback of
   * `Promise.all(array.map(...))` may return a promise.
   */
  arrow(node, promiseCallback = false, { stored = false, maxParams = 3 } = {}) {
    if ((ts.getModifiers(node) ?? []).length > 0) throw new Unsupported(node, 'async callbacks are not supported yet', PROMISE_HELP);
    if (node.parameters.length > maxParams) throw new Unsupported(node.parameters[maxParams], `a callback takes at most ${maxParams === 2 ? 'two' : 'three'} parameters here`);
    const saved = { fn: this.fn, depth: this.depth };
    this.fn = { async: false, route: false, returnsPromise: promiseCallback };
    this.depth += 1;
    const frame = { depth: this.depth, names: new Set(), stored };
    this.captures.push(frame);
    try {
      const params = node.parameters.map((parameter) => {
        if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer) {
          throw new Unsupported(parameter, 'callback parameters must be plain names here');
        }
        const name = asciiName(parameter.name);
        this.declare(resolveSymbol(this.checker, parameter.name), name);
        return name;
      });
      let body;
      if (ts.isBlock(node.body)) {
        body = this.statements(node.body.statements);
      } else {
        this.promiseOk = promiseCallback;
        body = [{ kind: 'return', value: this.expression(node.body) }];
      }
      const arrow = { kind: 'arrow', params, body };
      return stored ? { arrow, captures: [...frame.names] } : arrow;
    } finally {
      this.fn = saved.fn;
      this.depth = saved.depth;
      this.captures.pop();
    }
  }
}

/** String keys read with `Reflector`, for the check against the keys an app sets. */
export const reflectedStringKeys = [];

/** Classes created with `new` in translated code: declaration -> IR id, in first-use order. */
const entityIds = new Map();
const usedEntityIds = new Set();

function entityId(declaration) {
  if (!entityIds.has(declaration)) {
    const base = declaration.name?.text ?? 'Anonymous';
    let id = base;
    for (let n = 2; usedEntityIds.has(id); n++) id = `${base}_${n}`;
    usedEntityIds.add(id);
    entityIds.set(declaration, id);
  }
  return entityIds.get(declaration);
}

const TRANSFORMER_DECORATORS = new Set(['Exclude', 'Expose', 'Transform']);
const TRANSFORM_FIELDS = new Set(['value', 'key', 'obj', 'type']);

/**
 * The IR of every class that translated code creates with `new` (also from inside
 * another one's constructor or getters), or null after diagnostics. Such a class is
 * an "entity": a plain class of the application (no class decorators, no `extends`)
 * whose instances are JavaScript objects: fields, a constructor, getters, and the
 * class-transformer decorators `@Exclude()`, `@Expose()` and `@Transform()` that
 * `ClassSerializerInterceptor` reads.
 */
export function compileEntities(project, bag) {
  const entities = [];
  const done = new Set();
  let ok = true;
  for (let progress = true; progress; ) {
    progress = false;
    for (const [declaration, id] of entityIds) {
      if (done.has(declaration)) continue;
      done.add(declaration);
      progress = true;
      const entity = compileEntity(project, declaration, id, bag);
      if (entity) entities.push(entity);
      else ok = false;
    }
  }
  return ok ? entities : null;
}

function compileEntity(project, declaration, id, bag) {
  const { program, checker } = project;
  let ok = true;
  const fail = (node, message, code = Code.CLASS_MEMBER) => {
    bag.at(node, code, message, { help: ENTITY_HELP });
    ok = false;
  };
  const name = declaration.name?.text ?? 'Anonymous';
  for (const decorator of ts.getDecorators(declaration) ?? []) {
    fail(decorator, `\`${name}\` is created with \`new\`: class decorators on it are not supported yet`, Code.DECORATOR);
  }
  if (declaration.heritageClauses?.some((clause) => clause.token === ts.SyntaxKind.ExtendsKeyword)) {
    fail(declaration.name ?? declaration, `\`${name}\` is created with \`new\`: \`extends\` is not supported yet`);
  }
  const options = program.getCompilerOptions();
  const target = options.target ?? ts.ScriptTarget.ES5;
  const defineFields = options.useDefineForClassFields ?? target >= ts.ScriptTarget.ES2022;
  const entity = { id, name, source: bag.source(declaration), defineFields, fields: [], params: [], constructor: [], getters: [], exposed: [], excluded: [], transforms: [] };
  const exposed = new Map();
  const excluded = new Map();
  const isStatic = (member) => (ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword);
  const memberName = (member) => {
    if (member.name && (ts.isIdentifier(member.name) || ts.isStringLiteral(member.name))) return member.name.text;
    fail(member.name ?? member, 'computed and private member names are not supported yet');
    return null;
  };
  const entityCompiler = (body) => {
    const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
    compiler.entity = true;
    compiler.assigned = assignedSymbols(checker, body);
    return compiler;
  };
  for (const member of declaration.members) {
    if (ts.isSemicolonClassElement(member) || ts.isIndexSignatureDeclaration(member)) continue;
    if (isStatic(member) || ts.isClassStaticBlockDeclaration(member)) {
      fail(member, `static members of \`${name}\` are not supported yet`);
      continue;
    }
    if (ts.isConstructorDeclaration(member)) {
      if (!member.body) continue;
      const compiler = entityCompiler(member.body);
      for (const parameter of member.parameters) {
        if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer || (ts.getModifiers(parameter) ?? []).length > 0) {
          fail(parameter, 'constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here');
          continue;
        }
        const local = parameterName(parameter.name);
        if (!local) {
          fail(parameter.name, 'non-ASCII identifiers are not supported yet');
          continue;
        }
        compiler.declare(resolveSymbol(checker, parameter.name), local);
        entity.params.push(local);
      }
      const body = compiler.run(bag, () => {
        for (const statement of member.body.statements) {
          if (ts.isReturnStatement(statement)) throw new Unsupported(statement, 'a constructor that returns is not supported');
        }
        return compiler.statements(member.body.statements);
      });
      if (body) entity.constructor = body;
      else ok = false;
      continue;
    }
    const property = memberName(member);
    if (property === null) continue;
    if (ts.isPropertyDeclaration(member)) {
      if ((ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.DeclareKeyword)) continue;
      let value = null;
      if (member.initializer) {
        value = compileInitializer(project, member.initializer, bag);
        if (!value) ok = false;
      }
      if (defineFields || value) entity.fields.push({ name: property, value: value ?? { kind: 'undefined' } });
    } else if (ts.isGetAccessorDeclaration(member)) {
      if (!member.body) continue;
      const compiler = entityCompiler(member.body);
      const body = compiler.run(bag, () => compiler.statements(member.body.statements));
      if (body) entity.getters.push({ name: property, body });
      else ok = false;
    } else if (ts.isSetAccessorDeclaration(member)) {
      fail(member, `setters of \`${name}\` are not supported yet`);
      continue;
    } else {
      fail(member, `methods of \`${name}\` are not supported yet: it is created with \`new\` in translated code`);
      continue;
    }
    for (const decorator of ts.getDecorators(member) ?? []) {
      const call = ts.isCallExpression(decorator.expression) ? decorator.expression : null;
      const callee = call ? call.expression : decorator.expression;
      if (packageExport(checker, callee, ['class-validator'])) continue;
      const exported = packageExport(checker, callee, ['class-transformer']);
      if (!exported || !TRANSFORMER_DECORATORS.has(exported.name) || !call) {
        fail(decorator, `\`@${callee.getText()}\` is not supported yet on a class created with \`new\``, Code.DECORATOR);
        continue;
      }
      const args = [...call.arguments];
      if (exported.name === 'Transform') {
        const transform = compileTransform(project, args[0], bag);
        const flags = transformerOptions(args[1], ['toClassOnly', 'toPlainOnly'], fail);
        if (transform && flags) entity.transforms.push({ property, ...transform, ...flags });
        else ok = false;
        continue;
      }
      if (args.length > 1) fail(args[1], `\`@${exported.name}()\` takes one options object`);
      const flags = transformerOptions(args[0], ['toClassOnly', 'toPlainOnly'], fail);
      // A property's metadata keeps its first position and the top decorator's options.
      const map = exported.name === 'Expose' ? exposed : excluded;
      if (flags && !map.has(property)) map.set(property, { property, ...flags });
    }
  }
  entity.exposed = [...exposed.values()];
  entity.excluded = [...excluded.values()];
  return ok ? entity : null;
}

/** `{ toClassOnly: true, ... }`: the boolean literal options named in `allowed`. */
function transformerOptions(node, allowed, fail) {
  const flags = { toClassOnly: false, toPlainOnly: false };
  if (!node) return flags;
  const object = unwrap(node);
  if (!ts.isObjectLiteralExpression(object)) {
    fail(node, 'the options must be an object literal here', Code.DECORATOR);
    return null;
  }
  for (const property of object.properties) {
    const name = ts.isPropertyAssignment(property) && ts.isIdentifier(property.name) ? property.name.text : null;
    const value = name && unwrap(property.initializer);
    if (!name || !allowed.includes(name) || (value.kind !== ts.SyntaxKind.TrueKeyword && value.kind !== ts.SyntaxKind.FalseKeyword)) {
      fail(property, `only the options ${allowed.map((a) => `\`${a}\``).join(' and ')} (\`true\` or \`false\`) are supported here`, Code.DECORATOR);
      return null;
    }
    flags[name] = value.kind === ts.SyntaxKind.TrueKeyword;
  }
  return flags;
}

/**
 * The function of `@Transform(fn)`: `(({ value, key, obj, type }) => ...)` with any of
 * those names (renamed or not), or no parameter. `{ bindings: [{ name, field }], body }`.
 */
function compileTransform({ program, checker }, node, bag) {
  const fn = node && unwrap(node);
  const fail = (at, message) => {
    bag.at(at, Code.DECORATOR, message, { help: ENTITY_HELP });
    return null;
  };
  if (!fn || !(ts.isArrowFunction(fn) || ts.isFunctionExpression(fn))) return fail(node ?? fn, '`@Transform()` takes an arrow function here');
  if (isAsync(fn) || fn.asteriskToken) return fail(fn, 'async and generator transform functions are not supported');
  if (fn.parameters.length > 1) return fail(fn.parameters[1], 'a transform function takes one parameter');
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  compiler.assigned = assignedSymbols(checker, fn.body);
  return compiler.run(bag, () => {
    const bindings = [];
    const [parameter] = fn.parameters;
    if (parameter) {
      if (!ts.isObjectBindingPattern(parameter.name) || parameter.initializer || parameter.dotDotDotToken) {
        throw new Unsupported(parameter, 'the parameter of a transform function must be destructured here: `({ value, key, obj, type }) => ...`');
      }
      for (const element of parameter.name.elements) {
        const field = element.propertyName ? (ts.isIdentifier(element.propertyName) ? element.propertyName.text : null) : element.name.getText();
        if (element.dotDotDotToken || element.initializer || !ts.isIdentifier(element.name) || !TRANSFORM_FIELDS.has(field)) {
          throw new Unsupported(element, 'a transform function may destructure `value`, `key`, `obj` and `type` here (no defaults, rest or `options`)');
        }
        const name = asciiName(element.name);
        compiler.declare(resolveSymbol(checker, element.name), name);
        bindings.push({ name, field });
      }
    }
    const body = ts.isBlock(fn.body) ? compiler.statements(fn.body.statements) : [{ kind: 'return', value: compiler.expression(fn.body) }];
    return { bindings, body };
  });
}

const decoratorIds = new Map();
const usedDecoratorIds = new Set();

/** The IR id of a decorator made with `Reflector.createDecorator()` (its variable). */
export function decoratorId(declaration) {
  if (!decoratorIds.has(declaration)) {
    const base = declaration.name.text;
    let id = base;
    for (let n = 2; usedDecoratorIds.has(id); n++) id = `${base}_${n}`;
    usedDecoratorIds.add(id);
    decoratorIds.set(declaration, id);
  }
  return decoratorIds.get(declaration);
}

/**
 * `const X = createParamDecorator(factory)` of `@nestjs/common` in a file of the
 * application: `{ declaration, call }` if `node` names one, else null.
 */
export function paramDecoratorOf(checker, node) {
  node = unwrap(node);
  if (!ts.isIdentifier(node)) return null;
  const declaration = resolveSymbol(checker, node)?.declarations?.[0];
  if (!declaration || isFromPackage(declaration) || !ts.isVariableDeclaration(declaration) || !declaration.initializer) return null;
  const call = unwrap(declaration.initializer);
  if (!ts.isCallExpression(call) || packageExport(checker, unwrap(call.expression), ['@nestjs/common'])?.name !== 'createParamDecorator') return null;
  return { declaration, call };
}

/** `const X = Reflector.createDecorator<T>()`: the declaration of `X`, if `node` names one. */
export function createdDecorator(checker, node) {
  node = unwrap(node);
  if (!ts.isIdentifier(node)) return null;
  const declaration = resolveSymbol(checker, node)?.declarations?.[0];
  if (!declaration || !ts.isVariableDeclaration(declaration) || !declaration.initializer) return null;
  const init = unwrap(declaration.initializer);
  if (!ts.isCallExpression(init) || !ts.isPropertyAccessExpression(init.expression)) return null;
  const { expression: receiver, name } = init.expression;
  if (name.text !== 'createDecorator' || packageExport(checker, receiver, ['@nestjs/core'])?.name !== 'Reflector') return null;
  return init.arguments.length === 0 && declaration.parent.flags & ts.NodeFlags.Const ? declaration : null;
}

/** A metadata key: `{ kind: 'string', value }`, `{ kind: 'decorator', id }` or null. */
export function metadataKeyOf(checker, node) {
  node = unwrap(node);
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return { kind: 'string', value: node.text };
  if (!ts.isIdentifier(node)) return null;
  const created = createdDecorator(checker, node);
  if (created) return { kind: 'decorator', id: decoratorId(created) };
  const declaration = resolveSymbol(checker, node)?.declarations?.[0];
  if (declaration && ts.isVariableDeclaration(declaration) && declaration.parent.flags & ts.NodeFlags.Const && declaration.initializer) {
    const init = unwrap(declaration.initializer);
    if (ts.isStringLiteral(init) || ts.isNoSubstitutionTemplateLiteral(init)) return { kind: 'string', value: init.text };
  }
  return null;
}

/** `Reflector` of `@nestjs/core`. */
function isReflector(declaration) {
  return declaration.name?.text === 'Reflector' && declaration.getSourceFile().fileName.split('\\').join('/').includes('/@nestjs/core/');
}

/** A method of `classDeclaration` with a body, by name. */
export function findMethod(classDeclaration, name) {
  return classDeclaration.members.find(
    (member) =>
      ts.isMethodDeclaration(member) &&
      member.body &&
      ts.isIdentifier(member.name) &&
      member.name.text === name &&
      !(ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword),
  );
}

const SUBSET_HELP =
  'nest-ultrafast translates `const`/`let`, `if`/`else`, `return`, `throw new <HttpException>()`, literals, templates, property reads and assignments, arithmetic and comparisons, `this.field`, `this.method()`, `this.provider.method()`, `await`, `push`/`find`/`findIndex`/`filter`/`map` on arrays, `String()`, `Number()`, `JSON.stringify()`, `Promise.resolve()`, `Promise.all()`, `console.log()` and `randomUUID()` of `node:crypto`';
const PROMISE_HELP =
  'a promise can be awaited, returned (from an async method, a method typed to return a promise, or a route handler), or passed to `Promise.all([...])`/`Promise.resolve()`; a promise left alone may reject unhandled, which crashes Node and which nest-ultrafast does not reproduce';
const THIS_USE = '`this` can only be used as `this.field`, `this.method()` or `this.provider.method()`';
const LOGGER_HELP =
  'a `Logger` of @nestjs/common is supported as a field `logger = new Logger(context)` (the context `X.name` of a class, a literal or a `const`; the options `{ timestamp: true }` or `false`) whose `log`, `error`, `warn`, `debug`, `verbose` and `fatal` lines a method writes (`this.logger.log(...)`), and as the static `Logger.log(...)`; their arguments may be strings (template literals too), numbers, booleans, `null` or `undefined`, not objects or errors';
const THIS_HELP = 'M2 translates class fields, method calls on `this` and method calls on injected providers';
const THROW_HELP = 'throw one of the HttpException classes of @nestjs/common, for example `throw new NotFoundException()`';
const ENHANCER_HELP =
  'guards and interceptors may use `context.switchToHttp().getRequest()` (its properties), `context.getHandler()`/`context.getClass()` with `Reflector` `get`/`getAllAndOverride`/`getAllAndMerge` or `.name`; pipes `metadata.type` and `metadata.data`';
const ENTITY_HELP =
  'a class that translated code creates with `new` has fields, a constructor (assignments, `Object.assign(this, ...)`), getters, and the class-transformer decorators `@Exclude()`, `@Expose()` and `@Transform()`';
const PARAM_FACTORY_HELP =
  'a parameter decorator made with `createParamDecorator((data, ctx) => ...)` may use `ctx.switchToHttp().getRequest()` (its properties), `data` (also as a key: `user[data]`) and the rest of the method subset; it runs once per request and gets no `this`';
const RX_HELP = '`intercept()` may return `next.handle()` or `next.handle().pipe(...)` with the RxJS operators `map` and `tap`';

/** The initializer of a module-level `const` holding a literal, for `symbol`. */
function constantLiteral(symbol) {
  const declaration = symbol?.declarations?.[0];
  if (!declaration || !ts.isVariableDeclaration(declaration) || !(declaration.parent.flags & ts.NodeFlags.Const)) return null;
  if (!ts.isSourceFile(declaration.parent.parent.parent) || !declaration.initializer) return null;
  const init = unwrap(declaration.initializer);
  const literal =
    ts.isStringLiteral(init) ||
    ts.isNoSubstitutionTemplateLiteral(init) ||
    ts.isNumericLiteral(init) ||
    init.kind === ts.SyntaxKind.TrueKeyword ||
    init.kind === ts.SyntaxKind.FalseKeyword ||
    init.kind === ts.SyntaxKind.NullKeyword ||
    (ts.isPrefixUnaryExpression(init) && init.operator === ts.SyntaxKind.MinusToken && ts.isNumericLiteral(init.operand));
  return literal ? init : null;
}

function isThis(node) {
  return unwrap(node).kind === ts.SyntaxKind.ThisKeyword;
}

/** An ASCII identifier, as the generated Rust names it after it. */
function asciiName(identifier) {
  if (!/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(identifier.text)) {
    throw new Unsupported(identifier, 'non-ASCII identifiers are not supported yet');
  }
  return identifier.text;
}

export function parameterName(identifier) {
  return /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(identifier.text) ? identifier.text : null;
}

/** A status code from a number literal or an `HttpStatus` member, between 200 and 599. */
export function constantStatus(checker, node) {
  node = unwrap(node);
  let value = null;
  if (ts.isNumericLiteral(node)) value = Number(node.text);
  else if (ts.isPropertyAccessExpression(node) || ts.isElementAccessExpression(node)) {
    // An enum member such as `HttpStatus.NO_CONTENT`; an ambient enum's value is read
    // from the member's declaration.
    const symbol = resolveSymbol(checker, ts.isPropertyAccessExpression(node) ? node.name : node.argumentExpression);
    const declaration = symbol?.declarations?.[0];
    if (symbol && symbol.flags & ts.SymbolFlags.EnumMember && declaration) value = checker.getConstantValue(declaration) ?? null;
  }
  return Number.isInteger(value) && value >= 200 && value <= 599 ? value : null;
}

function unwrap(node) {
  while (
    ts.isParenthesizedExpression(node) ||
    ts.isAsExpression(node) ||
    ts.isSatisfiesExpression(node) ||
    ts.isTypeAssertionExpression(node) ||
    ts.isNonNullExpression(node)
  ) {
    node = node.expression;
  }
  return node;
}

const STATEMENT_NAMES = new Map([
  [ts.SyntaxKind.ForStatement, 'for'],
  [ts.SyntaxKind.ForOfStatement, 'for...of'],
  [ts.SyntaxKind.ForInStatement, 'for...in'],
  [ts.SyntaxKind.WhileStatement, 'while'],
  [ts.SyntaxKind.DoStatement, 'do...while'],
  [ts.SyntaxKind.SwitchStatement, 'switch'],
  [ts.SyntaxKind.TryStatement, 'try'],
  [ts.SyntaxKind.LabeledStatement, 'labeled'],
  [ts.SyntaxKind.BreakStatement, 'break'],
  [ts.SyntaxKind.ContinueStatement, 'continue'],
  [ts.SyntaxKind.FunctionDeclaration, 'function declaration'],
  [ts.SyntaxKind.ClassDeclaration, 'class declaration'],
]);

function describeStatement(node) {
  if (ts.isForOfStatement(node) && node.awaitModifier) return '`for await...of`';
  const name = STATEMENT_NAMES.get(node.kind);
  return name ? `\`${name}\`` : 'these';
}
