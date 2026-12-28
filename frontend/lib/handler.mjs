// Method bodies: the supported JavaScript subset, read into IR statements and
// expressions (crates/nest-ultrafast-translate/src/ir.rs). Anything outside the subset is
// an NU0004 diagnostic at its location, never an approximation.
//
// The subset: `const`, `let` (with object and array patterns), `if`/`else`, blocks,
// `for`/`for...of`/`while`/`do...while` loops and `switch` (M10), `return`, expression
// statements, `throw new <Nest HttpException>(...)`, `throw new Error(message)`,
// `try`/`catch`/`finally` with `throw e` of a caught error (M10); optional chaining, `typeof`,
// `instanceof`, `== null`, array spreads, parameter defaults and patterns; literals, template literals, parameters and
// locals, `this.field`, `this.method(...)`, `this.dependency.method(...)`, `await`,
// property access with a constant key, assignment (`=`, `+=`, `-=`) and `++`/`--`,
// `+ - * / %`, `< <= > >=`, `===`, `!==`, `&&`, `||`, `??`, `!`, unary `-`/`+`, `?:`,
// array literals, object literals with spread, the array methods `push`, `find`,
// `findIndex`, `filter` and `map` (with an arrow function), the standard library calls
// of the built-in registry (frontend/lib/builtins.mjs: string, number and `Math` methods,
// M12), and the calls `String(x)`,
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

import { createRequire } from 'node:module';
import path from 'node:path';

import ts from 'typescript';

import { builtinOf, CALLBACKS, constantOf, hasIterator, isBuiltinDeclaration, isCollectionType, isLoadTimePure, isWin32Path, LOAD_TIME_CALLS, LOAD_TIME_FRESH, LOAD_TIME_MUTATES, loadTimeBuiltin, loadTimeBuiltinOf, prototypesWith, receiverProblem, REFUSED, SUPPORTED, TIMERS } from './builtins.mjs';
import { Code } from './diagnostics.mjs';
import { FASTIFY_REQUEST_HELP, fastifyRequestProblem, onFastify } from './fastify.mjs';
import { isInertPackageDecorator, packageErrorClass, packageErrorOfType, packageFunctionOf, packageMemberCall, packageMethodOf, packageNewable, packageObjectName, packageObjectOfType, packageOfMetadataKey, packagePropertyOf, packageStaticOf, packageTaggedTemplate, packageThrowable, packageValueOf } from './packages/index.mjs';
import { classDeclarationOf, describeDecorator, isFromPackage, nodeBuiltinExport, packageExport, resolveSymbol, stringLiteral } from './symbols.mjs';
import { gatewayCall, gatewayCollection, gatewayMember, gatewayObjectName, gatewayPatternProblem, gatewaySetter, isClientData, joinedThen, joinsAtOnce, readsServerField, runsOnWs, serverReader, takesSpread, usesGateways } from './gateways.mjs';
import { installedBefore, loadedPackageDir, packageDirOf } from './versions.mjs';
import { compiledFile, isImportMetaUrl } from './packages/values.mjs';
import { classText } from './design-type.mjs';
import { isEsmFile } from './loadorder.mjs';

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

/** What every object but `Object.create(null)` inherits: never read as a property. */
const OBJECT_NAMES = new Set(Object.getOwnPropertyNames(Object.prototype));

/**
 * The built-in prototypes other than `Object.prototype` that have a property `name`
 * (`sub`: `string`). A read of such a name is checked at run time (`checkedMember`): a
 * plain object answers its own property or `undefined`, a value whose prototype has the
 * name is refused.
 */
const PROTOTYPES = [
  ['string', String.prototype],
  ['array', Array.prototype],
  ['number', Number.prototype],
  ['boolean', Boolean.prototype],
  ['promise', Promise.prototype],
];

/** The global classes `classValue()` reads, all `[Function: Name]` for `console.log`. */
const CLASS_VALUES = new Set(['String', 'Number', 'Boolean', 'Object', 'Array', 'Date', 'Function', 'Map', 'Set', 'Promise', 'Symbol', 'BigInt', 'RegExp', 'Buffer']);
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
const MODELED_REQUEST_NAMES = new Set(['method', 'url', 'originalUrl', 'headers', 'params', 'query', 'body', 'path', 'ip', 'ips', 'protocol', 'secure', 'hostname']);

const REQUEST_HELP =
  'nest-ultrafast models `method`, `url`, `originalUrl`, `path`, `headers`, `params`, `query`, `body`, `ip`, `ips`, `protocol`, `secure`, `hostname` and `get(name)`/`header(name)` of the request, and properties the application sets itself (and `rawBody`, which Nest sets with `rawBody: true`)';

const MIDDLEWARE_FORMS =
  'Express middleware of the application is supported as a function written in `app.use()` (`(req, res, next) => { ... }`) or declared at the top level of a file (`function noindex(req, res, next) { ... }`, `const f = (req, res, next) => { ... }`); `helmet(options)`, `cookieParser(secret)` and the body parsers of express are supported too';
const MIDDLEWARE_HELP =
  `${MIDDLEWARE_FORMS}. Inside it, \`req\` is the request (its modeled properties and the application's own), \`res\` the response (\`setHeader\`, \`status\`, \`json\`, \`send\`, \`redirect\`, \`end\`, ...), and \`next()\` or \`next(err)\` must be the last thing it does; it must call \`next()\` or send the response before it waits for I/O or a timer`;

/**
 * Whether `statement` is the last thing its function does: nothing follows it but a
 * `return;`, in its block and in every block and \`if\` around it up to the function.
 */
function isTail(statement) {
  if (ts.isReturnStatement(statement)) return true;
  let current = statement;
  for (;;) {
    const parent = current.parent;
    if (ts.isBlock(parent)) {
      const following = parent.statements.slice(parent.statements.indexOf(current) + 1);
      if (following.length > 0) return ts.isReturnStatement(following[0]) && !following[0].expression;
      if (ts.isFunctionLike(parent.parent)) return true;
      current = parent;
    } else if (ts.isIfStatement(parent)) {
      current = parent;
    } else {
      return false;
    }
  }
}

const RESPONSE_HELP =
  'a handler may call `status(code)`, `setHeader(name, value)`, `set(name, value)`, `header(name, value)`, `type(type)`, `cookie(name, value, options)` and `clearCookie(name, options)` on its `@Res()` object, and without `passthrough` send the response with `json(value)`, `send(value)`, `end(text)`, `redirect([status,] url)` or `sendStatus(status)`; the other methods (`sendFile`, `render`, `download`, streams, ...) are not supported yet';

/** The `mime-types` and `statuses` packages of the application's Express, by file. */
const expressCache = new Map();

function expressPackages(fileName) {
  const dir = path.dirname(fileName);
  if (!expressCache.has(dir)) {
    // Not through `exports` (versions.mjs `loadedPackageDir`).
    const platform = loadedPackageDir(dir, '@nestjs/platform-express');
    const express = platform && loadedPackageDir(platform, 'express');
    if (!express) throw new Error(`\`express\` is not installed where @nestjs/platform-express would load it from ${dir}`);
    const load = createRequire(path.join(express, 'package.json'));
    expressCache.set(dir, { mime: load('mime-types'), statuses: load('statuses') });
  }
  return expressCache.get(dir);
}

/** A number literal (possibly negative), or null. */
function numberValue(node) {
  node = unwrap(node);
  if (ts.isNumericLiteral(node)) return Number(node.text);
  if (ts.isPrefixUnaryExpression(node) && node.operator === ts.SyntaxKind.MinusToken && ts.isNumericLiteral(node.operand)) return -Number(node.operand.text);
  return null;
}

/** A string or number literal, or null. */
function literalScalar(node) {
  const text = stringLiteral(unwrap(node));
  return text !== null ? text : numberValue(node);
}

/** The options object of `res.cookie()`: its keys with literal values. */
function cookieOptions(node, fail) {
  const object = unwrap(node);
  if (!ts.isObjectLiteralExpression(object)) fail(node, 'cookie options must be an object literal here');
  const options = {};
  for (const property of object.properties) {
    if (!ts.isPropertyAssignment(property) || !(ts.isIdentifier(property.name) || ts.isStringLiteral(property.name))) {
      fail(property, 'cookie options must be `key: literal` entries here');
    }
    const key = property.name.text;
    const value = unwrap(property.initializer);
    let literal;
    if (value.kind === ts.SyntaxKind.TrueKeyword) literal = true;
    else if (value.kind === ts.SyntaxKind.FalseKeyword) literal = false;
    else if (stringLiteral(value) !== null) literal = stringLiteral(value);
    else if (numberValue(value) !== null) literal = numberValue(value);
    else fail(property.initializer, `the cookie option \`${key}\` must be a literal here`);
    if (['expires', 'encode'].includes(key)) fail(property, `the cookie option \`${key}\` is not supported yet`);
    options[key] = literal;
  }
  return options;
}

/**
 * The attributes `cookie.serialize()` (0.7) writes for `opts`: `before` (Domain, Path)
 * and `after` (HttpOnly, Secure, Partitioned, Priority, SameSite) the Expires date.
 */
function cookieAttributes(opts, node, fail) {
  let before = '';
  let after = '';
  if (opts.domain) {
    if (!/^([.]?[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)([.][a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)*$/i.test(String(opts.domain))) fail(node, 'the cookie option `domain` is invalid');
    before += `; Domain=${opts.domain}`;
  }
  if (opts.path) {
    if (!/^[\u0020-\u003A\u003D-\u007E]*$/.test(String(opts.path))) fail(node, 'the cookie option `path` is invalid');
    before += `; Path=${opts.path}`;
  }
  if (opts.httpOnly) after += '; HttpOnly';
  if (opts.secure) after += '; Secure';
  if (opts.partitioned) after += '; Partitioned';
  if (opts.priority) {
    const priority = typeof opts.priority === 'string' ? opts.priority.toLowerCase() : opts.priority;
    const names = { low: 'Low', medium: 'Medium', high: 'High' };
    if (!names[priority] || !Object.hasOwn(names, priority)) fail(node, 'the cookie option `priority` is invalid');
    after += `; Priority=${names[priority]}`;
  }
  if (opts.sameSite) {
    const sameSite = typeof opts.sameSite === 'string' ? opts.sameSite.toLowerCase() : opts.sameSite;
    const names = new Map([[true, 'Strict'], ['lax', 'Lax'], ['strict', 'Strict'], ['none', 'None']]);
    if (!names.has(sameSite)) fail(node, 'the cookie option `sameSite` is invalid');
    after += `; SameSite=${names.get(sameSite)}`;
  }
  return { before, after };
}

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
/** Why printing a luxon `DateTime` is refused (`util.inspect` calls luxon's custom inspect). */
const DATETIME_INSPECT =
  "luxon's `util.inspect` form of it (`DateTime { ts: ..., zone: ..., locale: en-US }`) names the default locale of the host (from `LANG` and `LC_ALL`), which nest-ultrafast does not reproduce: print `toISO()` instead";

/** Whether `type` is Node's `Timeout` (`NodeJS.Timeout`, `NodeJS.Timer` of @types/node). */
function isTimeoutType(type) {
  return (
    ['Timeout', 'Timer'].includes(type.symbol?.getName()) &&
    Boolean(type.symbol.declarations?.some((d) => d.getSourceFile().fileName.split('\\').join('/').includes('/node_modules/@types/node/')))
  );
}

/** The application's directory, which the paths of its compiled modules are relative to. */
let appDirectory = null;

export function setAppDirectory(dir) {
  appDirectory = dir;
}

/**
 * The path of the compiled module of `node`'s file (`__filename`), or of its directory
 * (`__dirname`): a built-in the runtime resolves against the binary's application
 * directory (js/node.rs `module_path`).
 */
function modulePath(program, node, directory) {
  const compiled = compiledFile({ program }, node.getSourceFile());
  const file = path.posix.relative(appDirectory.split(path.sep).join('/'), compiled) || '.';
  const value = directory ? path.posix.dirname(file) : file;
  return { kind: 'builtin', id: 'module.path', args: [{ kind: 'string', value }], callee: 'module.path', prototypes: [] };
}

/** The encodings `readFileSync()` may be given (lower case; Buffer's `getEncodingOps`). */
const READ_ENCODINGS = new Set(['utf8', 'utf-8', 'latin1', 'binary', 'ascii', 'base64', 'base64url', 'hex', 'utf16le', 'utf-16le', 'ucs2', 'ucs-2']);

export class Unsupported extends Error {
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
/**
 * The bootstrap read as application code (bootstrap.mjs `readBootstrapCode`): what
 * `NestFactory.create()` and the methods of the application compile to, wherever the
 * code that calls them is (`bootstrap()`, `setupApp(app)`, `createApp()`). Null while no
 * such bootstrap is read: then they are not supported in translated code.
 */
let bootRegistry = null;
export function setBoot(registry) {
  bootRegistry = registry;
}
/** Thrown after the bootstrap reader reported a diagnostic itself. */
export const BOOT_REPORTED = Symbol('boot-reported');
/** Thrown where code reads a name a failed statement declared (bootstrap code). */
const POISONED = Symbol('poisoned');
/** The entry functions compiled from entry files, for the IR's `functions`. */
const entryFunctions = [];

/**
 * `exceptionFactory: (errors) => new WsException(...)` of a `ValidationPipe` (M24): the id
 * of a function of the module scope that throws what the factory returns, or null after a
 * diagnostic.
 */
export function compileExceptionFactory({ program, checker }, node, bag) {
  const fn = unwrap(node);
  const id = uniqueId(helperIds, usedHelperIds, node, '#exceptionFactory');
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  const params = [];
  const body = compiler.run(bag, () => {
    if ((!ts.isArrowFunction(fn) && !ts.isFunctionExpression(fn)) || isAsync(fn) || fn.asteriskToken) throw new Unsupported(node, '`exceptionFactory` takes a function written here, not `async`: `(errors) => new WsException(...)`', EXCEPTION_FACTORY_HELP);
    if (fn.parameters.length > 1) throw new Unsupported(fn.parameters[1], '`exceptionFactory` gets one argument, the errors', EXCEPTION_FACTORY_HELP);
    compiler.assigned = assignedSymbols(checker, fn.body);
    compiler.fn.throwsReturned = true;
    for (const parameter of fn.parameters) {
      if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer) throw new Unsupported(parameter, 'the parameter of `exceptionFactory` must be a plain name here', EXCEPTION_FACTORY_HELP);
      const name = asciiName(parameter.name);
      compiler.declare(resolveSymbol(checker, parameter.name), name);
      params.push(name);
    }
    return ts.isBlock(fn.body) ? compiler.statements(fn.body.statements) : [compiler.throwStatement({ expression: fn.body })];
  });
  helperIds.delete(node);
  if (!body) return null;
  if (!entryFunctions.some((f) => f.id === id)) entryFunctions.push({ id, name: 'exceptionFactory', source: bag.source(node), params, async: false, body });
  return id;
}
/**
 * The `const`s of the entry file that its entry function computes, in order with its other
 * statements (`const app = await NestFactory.create(...)`): only those statements read them.
 */
const entryConsts = new Set();

/**
 * The executable statements of the entry file as one async function (IR `functions`,
 * id `#entry`): `{ id }`, or null after diagnostics. `invocations` are the statements
 * that call the bootstrap function, compiled as `await f(...)` (and their `.then()`
 * handler's statements after it): a rejection is Node's unhandled rejection.
 */
export function compileEntry({ program, checker }, entryFile, statements, bag, { invocations }) {
  for (const statement of statements) if (ts.isVariableStatement(statement)) statement.declarationList.declarations.forEach((d) => entryConsts.add(d));
  const compiler = new Compiler(program, checker, null, { async: true, route: false, returnsPromise: false });
  compiler.assigned = assignedSymbols(checker, entryFile);
  compiler.entry = true;
  compiler.invocations = invocations;
  compiler.recovered = [];
  const body = compiler.run(bag, () => compiler.statements(statements));
  if (!body) return null;
  const id = '#entry';
  entryFunctions.push({ id, name: 'main', source: bag.source(statements[0] ?? entryFile), params: [], async: true, body });
  return { id };
}

export function compileFunction({ program, checker }, method, params, bag, owner, { route = false, response = null, sse = false, message = false, hook = false, clients = [], servers = [], acks = [], requests = [], rest = null } = {}) {
  if (method.asteriskToken) {
    bag.at(method, Code.HANDLER_BODY, 'generator methods are not supported');
    return null;
  }
  const async = isAsync(method);
  // A method whose return type is a promise may return one; its callers are checked.
  const signature = checker.getSignatureFromDeclaration(method);
  const returnType = signature && checker.getReturnTypeOfSignature(signature);
  const returnsPromise = async || route || message || hook || Boolean(returnType && isPromiseType(returnType));
  // `intercept(context, next)` returns an Observable (or a promise of one).
  // An `@Sse()` handler returns the Observable Nest streams (M20).
  // In an application with gateways (M24), so may a message handler and any method whose
  // type says it.
  const streams = !sse && !route && usesGateways(program);
  const typed = returnType && [returnType, checker.getAwaitedType(returnType)].some((type) => type && isObservableType(type));
  const returnsObservable = sse || params.some(([, , kind]) => kind === 'callHandler') || (streams && (message || Boolean(typed)));
  const compiler = new Compiler(program, checker, owner, { async, route, returnsPromise, returnsObservable, response, sse, streams, message });
  compiler.clients = new Set(clients);
  compiler.servers = new Set(servers);
  compiler.acks = new Set(acks);
  compiler.requests = new Set(requests);
  compiler.restRequests = new Set(rest?.request ? [rest.request] : []);
  compiler.assigned = assignedSymbols(checker, method.body);
  compiler.lexicalClass = ts.isClassLike(method.parent) ? method.parent : null;
  for (const [symbol, name, kind = 'value', parameter] of params) {
    if (parameter || !symbol) continue;
    if (kind === 'passportCaught') {
      // `err` and `info` of `handleRequest()` in a class that extends `AuthGuard()`.
      compiler.declare(symbol, name, 'caught');
      compiler.locals.get(symbol).testable = true;
    } else {
      compiler.declare(symbol, name, kind === 'unused' ? 'value' : kind);
    }
  }
  return compiler.run(bag, () => {
    // A parameter with a default or a pattern arrives as a hidden local (`#p0`); the
    // prologue binds its name(s), in parameter order, before the body.
    const prologue = params.flatMap(([, name, , parameter]) => (parameter ? compiler.parameter(parameter, name) : []));
    // `...args` of a function whose caller passes a known number of arguments.
    if (rest) {
      const items = rest.names.map((name) => ({ kind: 'local', name }));
      prologue.push(...compiler.bindPattern(rest.parameter.name, { kind: 'array', items }, 'let', { site: 'parameter' }));
    }
    return [...prologue, ...compiler.statements(method.body?.statements ?? [])];
  });
}

/**
 * The hidden local a method parameter with a default value or a destructuring pattern
 * arrives in (its body binds the names, `Compiler.parameter`), or null for a plain
 * name. Rest parameters stay unsupported.
 */
export function hiddenParameter(parameter, index) {
  if (parameter.dotDotDotToken) return null;
  return ts.isIdentifier(parameter.name) && !parameter.initializer ? null : `#p${index}`;
}

/**
 * Whether a method parameter is a plain name typed with Express's `Request`
 * (`import { Request } from 'express'`) or, on Fastify, with `FastifyRequest`: the method reads it as the request.
 */
export function isExpressRequestParameter(checker, parameter) {
  if (!ts.isIdentifier(parameter.name) || parameter.initializer || parameter.questionToken) return false;
  const typeName = parameter.type && ts.isTypeReferenceNode(parameter.type) ? parameter.type.typeName : null;
  const symbol = typeName && resolveSymbol(checker, typeName);
  if (symbol?.name === 'FastifyRequest' && onFastify()) return symbol.declarations?.some((d) => d.getSourceFile().fileName.split('\\').join('/').includes('/node_modules/fastify/')) ?? false;
  if (symbol?.name !== 'Request') return false;
  return (symbol.declarations ?? []).some((d) => /\/node_modules\/@types\/express(-serve-static-core)?\//.test(d.getSourceFile().fileName.split('\\').join('/')));
}

/** The kind of a method parameter, from its declared type. */
export function parameterKind(checker, parameter) {
  const typeName = parameter.type && ts.isTypeReferenceNode(parameter.type) ? parameter.type.typeName : null;
  const exported = typeName && packageExport(checker, typeName, ['@nestjs/common']);
  if (exported?.name === 'ExecutionContext' || exported?.name === 'ArgumentsHost') return 'context';
  if (exported?.name === 'CallHandler') return 'callHandler';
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
/** The first `this` or `arguments` that belongs to the function whose body is `node`. */
function ownThis(node) {
  if (node.kind === ts.SyntaxKind.ThisKeyword || (ts.isIdentifier(node) && node.text === 'arguments' && !ts.isPropertyAccessExpression(node.parent))) return node;
  if (ts.isFunctionLike(node) && !ts.isArrowFunction(node)) return undefined;
  return ts.forEachChild(node, ownThis);
}

/** Whether the function that `declaration` names is an argument of `x.on(event, name)` or the like. */
function isListener(checker, declaration) {
  const symbol = resolveSymbol(checker, declaration.name);
  const visit = (node) => {
    if (ts.isIdentifier(node) && node.text === symbol.name && ts.isCallExpression(node.parent) && node.parent.arguments[1] === node && resolveSymbol(checker, node) === symbol) return true;
    return ts.forEachChild(node, visit);
  };
  return Boolean(visit(ts.findAncestor(declaration, ts.isBlock) ?? declaration));
}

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
/**
 * `job.stop()` or `job.fireOnTick()` of cron's `CronJob` (M17b): their promises never
 * reject (cron catches and prints what the callbacks throw, and `onComplete` and
 * `errorHandler` can only be `null` here), so leaving one alone crashes nothing in Node.
 */
function settlesOnly(checker, call) {
  const callee = unwrap(call.expression);
  if (!ts.isPropertyAccessExpression(callee) || callee.questionDotToken || !['stop', 'fireOnTick'].includes(callee.name.text)) return false;
  const declaration = checker.getResolvedSignature(call)?.getDeclaration();
  const owner = declaration?.parent;
  return Boolean(owner && ts.isClassDeclaration(owner) && owner.name?.text === 'CronJob' && declaringPackage(declaration.getSourceFile().fileName) === 'cron');
}

function isPromiseType(type) {
  if (type.isUnion()) return type.types.some(isPromiseType);
  const name = type.getSymbol()?.name;
  return name === 'Promise' || name === 'PromiseLike';
}

/**
 * The body of a provider's or controller's constructor (M10): run once the instance has
 * its dependencies and field initializers. `params` are `[symbol, name, kind]` of its
 * parameters: `dependency` (a provider whose methods it calls) or `depValue`.
 */
export function compileConstructor({ program, checker }, member, params, bag, owner) {
  const compiler = new Compiler(program, checker, owner, { async: false, route: false, returnsPromise: false });
  compiler.assigned = assignedSymbols(checker, member.body);
  for (const [symbol, name, kind] of params) compiler.declare(symbol, name, kind);
  return compiler.run(bag, () => {
    const visit = (node) => {
      if (ts.isReturnStatement(node) && node.expression) throw new Unsupported(node, 'a constructor that returns a value is not supported', CLASS_HELP);
      if (!ts.isFunctionLike(node)) ts.forEachChild(node, visit);
    };
    member.body.statements.forEach(visit);
    return compiler.statements(member.body.statements);
  });
}

/**
 * The classes of the application `declaration` extends, base first, ending with it; null
 * after a diagnostic (`fail(node, message)`): a package's class, a mixin.
 */
export function classChain(checker, declaration, fail, readBase = null) {
  const chain = [declaration];
  for (let current = declaration; ; ) {
    const clause = current.heritageClauses?.find((c) => c.token === ts.SyntaxKind.ExtendsKeyword);
    if (!clause) return chain;
    const expression = unwrap(clause.types[0].expression);
    // A base class a registered package makes (`AuthGuard('jwt')`): the chain's end,
    // as `chain.base` (packages/index.mjs `readPackageBase`).
    if (readBase && (ts.isCallExpression(expression) || ts.isIdentifier(expression))) {
      const base = readBase(expression);
      if (base === null) return null;
      if (base) {
        chain.base = base;
        return chain;
      }
    }
    const base = ts.isIdentifier(expression) ? classDeclarationOf(checker, expression) : null;
    if (!base) {
      fail(clause, 'only a class of this application can be extended here: a mixin or another expression cannot');
      return null;
    }
    if (isFromPackage(base)) {
      fail(clause, `extending \`${expression.text}\` of a package is not supported yet`);
      return null;
    }
    if (chain.includes(base)) return null;
    chain.unshift(base);
    current = base;
  }
}

function constructorOf(declaration) {
  return declaration.members.find((m) => ts.isConstructorDeclaration(m) && m.body) ?? null;
}

/** `super(...);` */
function isSuperCallStatement(statement) {
  if (!ts.isExpressionStatement(statement)) return false;
  const call = unwrap(statement.expression);
  return ts.isCallExpression(call) && call.expression.kind === ts.SyntaxKind.SuperKeyword;
}

/** `useDefineForClassFields`: a field without an initializer is defined as `undefined`. */
export function definesFields(program) {
  const options = program.getCompilerOptions();
  return options.useDefineForClassFields ?? (options.target ?? ts.ScriptTarget.ES5) >= ts.ScriptTarget.ES2022;
}

/**
 * The construction of a class that extends others (M10), as the statements of one
 * function: for each class of `chain`, base first, what its constructor does when
 * `super(...)` (or the caller) runs it: its parameter properties, its field
 * initializers, then its statements after `super(...)`, whose arguments bind the base
 * constructor's parameters (a class without a constructor passes its arguments on).
 * The parameters of the constructor that runs first are declared already.
 */
function constructionStatements(compiler, chain, { defineFields, fieldStatement, skipField }) {
  const defined = (c) =>
    c.members
      .filter((m) => (ts.isMethodDeclaration(m) || ts.isGetAccessorDeclaration(m)) && m.body && !isStaticMember(m) && ts.isIdentifier(m.name))
      .map((m) => m.name.text);
  for (const c of chain) {
    const visit = (node) => {
      if (ts.isReturnStatement(node) && node.expression) throw new Unsupported(node, 'a constructor that returns a value is not supported', CLASS_HELP);
      if (!ts.isFunctionLike(node)) ts.forEachChild(node, visit);
    };
    constructorOf(c)?.body.statements.forEach(visit);
  }
  const phase = (i, incoming) => {
    const declaration = chain[i];
    const ctor = constructorOf(declaration);
    const out = [];
    if (ctor && incoming) {
      ctor.parameters.forEach((parameter, j) => {
        if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer) {
          throw new Unsupported(parameter, 'the constructor parameters of a base class must be plain names (no defaults, rest or destructuring) here', CLASS_HELP);
        }
        const symbol = resolveSymbol(compiler.checker, parameter.name);
        const arg = incoming[j] ?? { value: { kind: 'undefined' } };
        if (arg.alias) {
          if (isParameterProperty(parameter) && arg.alias.name !== parameter.name.text) {
            throw new Unsupported(parameter, `pass the constructor parameter named \`${parameter.name.text}\` to \`super()\` here: an injected provider keeps one name`, CLASS_HELP);
          }
          compiler.locals.set(symbol, arg.alias);
          return;
        }
        const hidden = compiler.hidden('a');
        out.push({ kind: 'const', name: hidden, value: arg.value });
        compiler.declare(symbol, hidden);
        if (isParameterProperty(parameter)) out.push(fieldStatement(parameter.name.text, { kind: 'local', name: hidden }));
      });
    }
    let rest = ctor ? [...ctor.body.statements] : [];
    if (i === 0 && chain.base) {
      // A package's base class (`PassportStrategy(Strategy)`): the code before
      // `super(...)` (TypeScript lets it not touch `this`), then what the package's
      // constructor does with the arguments.
      compiler.lexicalClass = declaration;
      if (ctor) {
        const at = rest.findIndex((statement) => isSuperCallStatement(statement));
        if (at < 0) throw new Unsupported(ctor, `the constructor of a class that extends \`${chain.base.text}\` must call \`super(...)\` as a statement of its own body here`, chain.base.help);
        const call = unwrap(rest[at].expression);
        for (const arg of call.arguments) {
          if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported yet');
        }
        out.push(...compiler.statements(rest.slice(0, at)));
        out.push(...chain.base.superStatements(compiler.baseApi(), [...call.arguments], call));
        rest = rest.slice(at + 1);
      } else {
        if (incoming?.length) {
          throw new Unsupported(declaration.name ?? declaration, `\`${declaration.name?.text}\` passes the arguments of \`super()\` on to \`${chain.base.text}\` without a constructor of its own: not supported yet`, chain.base.help);
        }
        // Nest injects nothing into the inherited constructor of the package's class
        // (no `design:paramtypes` of the application's), which then gets no arguments.
        out.push(...chain.base.superStatements(compiler.baseApi(), [], declaration));
      }
    } else if (i > 0 && !ctor) {
      out.push(...phase(i - 1, incoming));
    } else if (i > 0) {
      const [first] = rest;
      const call = first && ts.isExpressionStatement(first) ? unwrap(first.expression) : null;
      if (!call || !ts.isCallExpression(call) || call.expression.kind !== ts.SyntaxKind.SuperKeyword) {
        throw new Unsupported(first ?? ctor, 'the constructor of a class that extends another one must start with `super(...)` here', CLASS_HELP);
      }
      compiler.lexicalClass = declaration;
      const args = call.arguments.map((arg) => {
        if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported yet');
        const local = ts.isIdentifier(unwrap(arg)) ? compiler.localOf(unwrap(arg)) : null;
        if (local && local.kind !== 'value') return { alias: local };
        const hidden = compiler.hidden('s');
        out.push({ kind: 'const', name: hidden, value: compiler.expression(arg) });
        return { value: { kind: 'local', name: hidden } };
      });
      out.push(...phase(i - 1, args));
      rest = rest.slice(1);
    }
    compiler.lexicalClass = declaration;
    const later = new Set(chain.slice(i + 1).flatMap(defined));
    compiler.overridden = new Set(chain.slice(0, i + 1).flatMap(defined).filter((name) => later.has(name)));
    for (const member of declaration.members) {
      if (!ts.isPropertyDeclaration(member) || isStaticMember(member) || skipField(member)) continue;
      if (!ts.isIdentifier(member.name)) throw new Unsupported(member.name, 'computed and private member names are not supported yet', CLASS_HELP);
      if (member.initializer) out.push(fieldStatement(member.name.text, compiler.expression(member.initializer)));
      else if (defineFields) out.push(fieldStatement(member.name.text, { kind: 'undefined' }));
    }
    out.push(...compiler.statements(rest));
    compiler.overridden = new Set();
    return out;
  };
  return phase(chain.length - 1, null);
}

/**
 * The construction of a provider or controller that extends classes of the application
 * (M10): `params` are the `[symbol, name, kind]` of the parameters of the constructor
 * that runs (the nearest one), as in [`compileConstructor`].
 */
export function compileInheritedConstructor({ program, checker }, chain, params, bag, owner) {
  const compiler = new Compiler(program, checker, owner, { async: false, route: false, returnsPromise: false });
  compiler.assigned = new Set(chain.flatMap((c) => [...assignedSymbols(checker, constructorOf(c)?.body)]));
  for (const [symbol, name, kind] of params) compiler.declare(symbol, name, kind);
  return compiler.run(bag, () =>
    constructionStatements(compiler, chain, {
      defineFields: definesFields(program),
      fieldStatement: (name, value) => ({ kind: 'expression', value: { kind: 'assign', target: { kind: 'field', name }, op: '=', value } }),
      skipField: (member) =>
        Boolean(ts.getDecorators(member)?.length) ||
        Boolean(member.initializer && newNestLogger(checker, member.initializer)) ||
        (ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.DeclareKeyword),
    }),
  );
}

function isParameterProperty(parameter) {
  return (ts.getModifiers(parameter) ?? []).some((m) =>
    [ts.SyntaxKind.PublicKeyword, ts.SyntaxKind.PrivateKeyword, ts.SyntaxKind.ProtectedKeyword, ts.SyntaxKind.ReadonlyKeyword].includes(m.kind),
  );
}

/** `static` member. */
export function isStaticMember(member) {
  return (ts.canHaveModifiers(member) ? ts.getModifiers(member) ?? [] : []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword);
}

/** Reads a field initializer: an expression without `this` and without locals. */
export function compileInitializer({ program, checker }, expression, bag, loadAt = null) {
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  compiler.assigned = new Set();
  const ir = compiler.run(bag, () => compiler.expression(expression));
  if (ir && loadAt) readAtLoad(compiler, loadAt);
  return ir;
}

/**
 * Code that runs while its file loads (a decorator's arguments, a module's metadata):
 * the module-level bindings it reads must exist by then, which `checkLoadOrder` checks
 * against the top-level statement holding `node` (where Node evaluates the decorator).
 */
function readAtLoad(compiler, node) {
  let statement = node;
  while (statement.parent && !ts.isSourceFile(statement.parent)) statement = statement.parent;
  loadTimeReaders.push({ statement, reads: compiler.reads, readsEnv: compiler.readsEnv });
}

/** Load-time code (`readAtLoad`) of this run. */
const loadTimeReaders = [];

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
export function compileExpression({ program, checker }, expression, bag, locals = [], loadAt = null) {
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  compiler.assigned = new Set();
  compiler.constants = true;
  for (const [symbol, name] of locals) compiler.declare(symbol, name);
  const ir = compiler.run(bag, () => compiler.expression(expression));
  if (ir && loadAt) readAtLoad(compiler, loadAt);
  return ir;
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
 * Reads the arrow function of valibot's `v.transform((input) => ...)` (M21): `{ params,
 * body }`, or null after a diagnostic (`help`: the package's). The function is code of
 * the application that the runtime calls with the validated value, synchronously.
 */
export function compileSchemaTransform({ program, checker }, fn, bag, help) {
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  compiler.assigned = assignedSymbols(checker, fn.body);
  return compiler.run(bag, () => {
    if (!ts.isArrowFunction(fn)) throw new Unsupported(fn, '`v.transform()` takes an arrow function here', help, Code.PACKAGE);
    if (isAsync(fn)) throw new Unsupported(fn, 'an async function in `v.transform()` is not supported (the transformed value would be its promise)', help, Code.PACKAGE);
    if (fn.parameters.length > 1) throw new Unsupported(fn.parameters[1], 'the function of `v.transform()` gets one argument: the value', help, Code.PACKAGE);
    const params = fn.parameters.map((parameter) => {
      if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer) {
        throw new Unsupported(parameter, 'the parameter of `v.transform()`\'s function must be a plain name here (no default, rest or destructuring)', help, Code.PACKAGE);
      }
      const name = asciiName(parameter.name);
      compiler.declare(resolveSymbol(checker, parameter.name), name);
      return name;
    });
    const body = ts.isBlock(fn.body) ? compiler.statements(fn.body.statements) : [{ kind: 'return', value: compiler.expression(fn.body) }];
    return { params, body };
  });
}

/**
 * Reads a `useFactory` function (arrow or function expression, sync or async):
 * `{ params, objects, async, body }`, or null after a diagnostic. Nest awaits what it
 * returns. `uses[i]` says what parameter `i` is (`collect.mjs` `factoryProvider()`):
 * `{ kind: 'object', target, packageType }` for an instance whose methods the factory
 * calls by name (`config.get('X')`), else a value; `objects[i]` records it for the
 * wiring check, which compares it with what `inject` gives.
 */
export function compileFactory({ program, checker }, fn, bag, locals = [], uses = []) {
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
    const params = fn.parameters.map((parameter, i) => {
      if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer) {
        throw new Unsupported(parameter, 'factory parameters must be plain names (no defaults, rest or destructuring) here');
      }
      const name = asciiName(parameter.name);
      const symbol = resolveSymbol(checker, parameter.name);
      const use = uses[i];
      if (use?.kind === 'object') {
        compiler.locals.set(symbol, { name, depth: 0, kind: 'injected', target: use.target, classId: use.classId, packageType: use.packageType });
      } else {
        compiler.declare(symbol, name);
        compiler.factoryParams.add(symbol);
      }
      return name;
    });
    const objects = fn.parameters.map((_, i) => uses[i]?.kind === 'object');
    let body;
    if (ts.isBlock(fn.body)) {
      body = compiler.statements(fn.body.statements);
    } else {
      compiler.promiseOk = true;
      body = [{ kind: 'return', value: compiler.expression(fn.body) }];
    }
    return { params, objects, async, body };
  });
}

/** RxJS's `Observable`. */
function isObservableType(type) {
  const symbol = type.getSymbol() ?? type.aliasSymbol;
  const declaration = symbol?.declarations?.[0];
  return Boolean(symbol?.name === 'Observable' && declaration && declaration.getSourceFile().fileName.includes('/node_modules/rxjs/'));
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
    /** Parameters and `const`s that hold a client of a gateway, typed or not (M24). */
    this.clients = new Set();
    /** Parameters that hold the request of `handleConnection()`, typed or not (M24). */
    this.requests = new Set();
    /** `afterInit(server)`, and the acknowledgements of a message handler (Socket.IO). */
    this.servers = new Set();
    this.acks = new Set();
    /** The `next` of a middleware of Socket.IO. */
    this.admits = new Set();
    /** What stands for the identity of a local function ([`Compiler.listener`]). */
    this.functionIds = new Map();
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
    /** The receiver of the optional chain being read -> the hidden local holding it. */
    this.substitutes = new Map();
    /** The links of that chain, read as plain accesses of the hidden local. */
    this.chainLinks = new Set();
    /**
     * The module-level bindings the code reads or calls (declaration -> the first node
     * that does), for the module-load order check of what runs while files load.
     */
    this.reads = new Map();
    /** Calls of `@Res()`'s methods in a place they may be: a statement, a return. */
    this.responseStatements = new Set();
    /** The code reads `process.env` (module-level values: see `checkLoadOrder`). */
    this.readsEnv = false;
    /** The parameters of a `useFactory` function (`compileFactory`): what `inject` gives it. */
    this.factoryParams = new Set();
    /** The class whose code is being read (for `super.method()`). */
    this.lexicalClass = null;
    /**
     * Methods and getters that a class further down the chain overrides, while a base
     * class's constructor code is read: calling one there would run the override before
     * that class's own constructor ran.
     */
    this.overridden = new Set();
  }

  run(bag, read) {
    try {
      const result = read();
      if (this.recovered && (this.recovered.length > 0 || this.recovered.reported)) {
        for (const error of this.recovered) bag.at(error.node, error.code, error.message, error.help ? { help: error.help } : undefined);
        return null;
      }
      return result;
    } catch (error) {
      if (this.recovered) for (const found of this.recovered) bag.at(found.node, found.code, found.message, found.help ? { help: found.help } : undefined);
      if (error === BOOT_REPORTED || error === POISONED) return null;
      if (!(error instanceof Unsupported)) throw error;
      bag.at(error.node, error.code, error.message, error.help ? { help: error.help } : undefined);
      return null;
    }
  }

  declare(symbol, name, kind = 'value') {
    this.locals.set(symbol, { name, depth: this.depth, kind });
  }

  statements(list) {
    if (!this.recovered) return list.flatMap((statement) => this.statement(statement));
    // Bootstrap code: each statement's diagnostic is reported, as the statement reader
    // did, not only the first of the function. A name a failed statement declares is
    // left out of later diagnostics.
    const out = [];
    for (const statement of list) {
      try {
        out.push(...this.statement(statement));
      } catch (error) {
        if (error === POISONED) continue;
        if (!(error instanceof Unsupported) && error !== BOOT_REPORTED) throw error;
        if (error instanceof Unsupported) this.recovered.push(error);
        else this.recovered.reported = true;
        if (ts.isVariableStatement(statement)) {
          for (const declaration of statement.declarationList.declarations) {
            const names = [];
            const collect = (name) => (ts.isIdentifier(name) ? names.push(name) : name.elements?.forEach((e) => e.name && collect(e.name)));
            collect(declaration.name);
            for (const name of names) this.locals.set(resolveSymbol(this.checker, name), { name: name.text, depth: this.depth, kind: 'poisoned' });
          }
        }
      }
    }
    return out;
  }

  /** A statement as zero or more IR statements. */
  statement(node) {
    if (ts.isEmptyStatement(node)) return [];
    if (ts.isBlock(node)) return [{ kind: 'block', body: this.statements(node.statements) }];
    // `next(new X(...))` or `next(e)` of a middleware of Socket.IO.
    const refused = ts.isExpressionStatement(node) || ts.isReturnStatement(node) ? this.refusedClient(node.expression) : null;
    if (refused) return ts.isReturnStatement(node) ? [...refused, { kind: 'return', value: null }] : refused;
    // `next()`, `next(err)` or `return next(...)` of an application middleware.
    if ((ts.isExpressionStatement(node) || ts.isReturnStatement(node)) && node.expression && this.nextLocalOf(unwrap(node.expression))) {
      const out = this.nextStatements(node, unwrap(node.expression));
      return ts.isReturnStatement(node) ? [...out, { kind: 'return', value: null }] : out;
    }
    if (ts.isReturnStatement(node)) {
      if (!node.expression) return [{ kind: 'return', value: null }];
      if (this.fn.throwsReturned && this.depth === 0) return [this.throwStatement(node)];
      // Nest awaits what a route handler returns, and so does whoever awaits an async
      // method (or calls a method typed to return a promise): they may return a promise.
      this.promiseOk = this.fn.returnsPromise;
      this.observableOk = Boolean(this.fn.returnsObservable) && !(this.fn.sse && this.depth > 0);
      // `return res.json(value)`: Nest ignores what a handler with `@Res()` returns.
      const call = unwrap(node.expression);
      if (((this.fn.response === 'owned' && this.depth === 0) || this.fn.middleware) && ts.isCallExpression(call) && this.responseRoot(call)) {
        this.responseStatements.add(call);
      }
      // An `@Sse()` handler returns the Observable Nest streams (M20).
      if (this.fn.sse && this.depth === 0) {
        const value = this.expression(node.expression);
        let source = value;
        while (source.kind === 'rxPipe') source = source.source;
        if (source.kind !== 'rxSource') {
          throw new Unsupported(node.expression, 'an `@Sse()` handler returns an Observable of `interval()`, `timer()`, `of()`, `from()` or `EMPTY` here', SSE_HELP);
        }
        return [{ kind: 'return', value }];
      }
      // Nest sends what a route handler returns as JSON.
      if (this.fn.route && this.depth === 0 && this.fn.response !== 'owned') this.serializable(node.expression, 'returning', ' from a route handler (Nest sends it with `JSON.stringify()`)');
      if (this.fn.message && this.depth === 0) this.serializable(node.expression, 'returning', ' from a message handler (Nest sends it with `JSON.stringify()`)');
      return [{ kind: 'return', value: this.expression(node.expression) }];
    }
    if (ts.isIfStatement(node)) {
      return [
        {
          kind: 'if',
          test: this.test(node.expression),
          then: this.branch(node.thenStatement),
          otherwise: node.elseStatement ? this.branch(node.elseStatement) : [],
        },
      ];
    }
    if (ts.isVariableStatement(node)) return this.variables(node);
    if (ts.isForStatement(node)) return this.forStatement(node);
    if (ts.isForOfStatement(node)) return this.forOfStatement(node);
    if (ts.isWhileStatement(node)) {
      return [{ kind: 'loop', test: this.expression(node.expression), update: null, body: this.branch(node.statement), post: false }];
    }
    if (ts.isDoStatement(node)) {
      const body = this.branch(node.statement);
      return [{ kind: 'loop', test: this.expression(node.expression), update: null, body, post: true }];
    }
    if (ts.isSwitchStatement(node)) return this.switchStatement(node);
    if (ts.isBreakStatement(node) || ts.isContinueStatement(node)) {
      if (node.label) throw new Unsupported(node, 'labeled `break` and `continue` are not supported yet', SUBSET_HELP);
      return [{ kind: ts.isBreakStatement(node) ? 'break' : 'continue' }];
    }
    if (ts.isThrowStatement(node)) return [this.throwStatement(node)];
    if (ts.isTryStatement(node)) return [this.tryStatement(node)];
    if (ts.isExpressionStatement(node) && this.invocations?.has(node)) {
      // The entry file's call of the bootstrap function (`bootstrap();`): awaited, so
      // that its rejection is the start's failure, as Node's unhandled rejection is.
      const invocation = this.invocations.get(node);
      this.promiseOk = true;
      const out = [{ kind: 'expression', value: { kind: 'await', value: this.expression(invocation.call) } }];
      if (invocation.then) out.push({ kind: 'block', body: this.statements(invocation.then) });
      return out;
    }
    if (ts.isExpressionStatement(node)) {
      const call = unwrap(node.expression);
      if (ts.isCallExpression(call) && this.responseRoot(call)) this.responseStatements.add(call);
      // cron's `job.stop()` and `job.fireOnTick()` may stand alone: their promises never reject.
      if (ts.isCallExpression(call) && settlesOnly(this.checker, call)) this.promiseOk = true;
      return [{ kind: 'expression', value: this.expression(node.expression) }];
    }
    throw new Unsupported(node, `${describeStatement(node)} statements are not supported yet`, SUBSET_HELP);
  }

  branch(node) {
    return ts.isBlock(node) ? this.statements(node.statements) : this.statement(node);
  }

  variables(node) {
    return this.declarationList(node.declarationList, node);
  }

  /** `const`/`let` declarations (of a statement or a `for` initializer). */
  declarationList(list, node) {
    const flags = list.flags;
    const kind = flags & ts.NodeFlags.Const ? 'const' : flags & ts.NodeFlags.Let ? 'let' : null;
    if (!kind) throw new Unsupported(node, 'only `const` and `let` declarations are supported', SUBSET_HELP);
    return list.declarations.flatMap((declaration) => {
      if (!ts.isIdentifier(declaration.name)) {
        // `const { method, originalUrl } = request`: each property read as `request.x`.
        if (ts.isObjectBindingPattern(declaration.name) && this.isRequest(declaration.initializer)) {
          return this.requestPattern(declaration.name, declaration.initializer, kind);
        }
        if (declaration.initializer) this.notOfApplication(declaration.name, declaration.initializer, null);
        // `const { a, b: [c] } = value` (TypeScript requires the initializer).
        const value = this.expression(declaration.initializer);
        // `const [client, data, ack] = host.getArgs()`
        const args = ts.isArrayBindingPattern(declaration.name) ? this.contextArgs(declaration.initializer) : null;
        if (args && !args.index) declaration.name.elements.forEach((element, index) => this.nameArgument(element.dotDotDotToken ? null : element.name, index));
        return this.bindPattern(declaration.name, value, kind, { site: 'declaration', source: declaration.initializer });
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
        // `client.on(event, name)`, `client.off(event, name)`: the same function.
        const id = usesGateways(this.program) && isListener(this.checker, declaration) ? {} : null;
        if (id) {
          this.functionIds.set(symbol, id);
          this.declare(id, this.hidden('f'));
        }
        return [{ kind, name, value }, ...(id ? [{ kind, name: this.locals.get(id).name, value: { kind: 'object', properties: [] } }] : [])];
      }
      // `const response = context.switchToHttp().getResponse()`: read for its
      // `statusCode` where the code reads it.
      const responseOf = kind === 'const' && initializer ? this.getResponseContext(initializer) : null;
      if (responseOf) {
        this.locals.set(symbol, { name, depth: this.depth, kind: 'contextResponse', context: responseOf });
        return [];
      }
      // `const socket = context.switchToWs()`: its methods are called by name.
      const host = kind === 'const' && initializer && !ts.isIdentifier(initializer) ? this.messageHost(initializer) : null;
      if (host) {
        this.locals.set(symbol, { name, depth: this.depth, kind: 'messageHost', context: host });
        return [];
      }
      if (kind === 'const' && initializer && this.contextMessage(initializer)?.part === 'client') this.clients.add(symbol);
      if (kind === 'const' && initializer) this.nameArgument(declaration.name, this.contextArgAt(initializer));
      // `const request = context.switchToHttp().getRequest()`
      if (kind === 'const' && initializer && this.isGetRequest(initializer)) {
        const value = this.expression(initializer);
        this.declare(symbol, name, 'request');
        return [{ kind, name, value }];
      }
      // `const logger = new Logger(context)`: its lines are written where it is called.
      if (kind === 'const' && initializer && newNestLogger(this.checker, initializer)) {
        this.newLogger(initializer);
        this.declare(symbol, name, 'logger');
        return [];
      }
      // `const config = app.get(ConfigService)`: its methods are called by name.
      const got = kind === 'const' && initializer && bootRegistry?.gotProvider(this, initializer);
      if (got) {
        const value = this.expression(declaration.initializer);
        this.locals.set(symbol, { name, depth: this.depth, kind: 'injected', target: got.target, classId: got.classId, packageType: got.packageType });
        return [{ kind, name, value }];
      }
      const value = declaration.initializer ? this.expression(declaration.initializer) : null;
      this.declare(symbol, name);
      return [{ kind, name, value }];
    });
  }

  /**
   * `NestFactory.create(...)` or `app.method(...)` on a value whose type is Nest's
   * application: the IR the bootstrap reader gives it, or null for any other call.
   */
  bootCall(node) {
    const callee = unwrap(node.expression);
    if (!ts.isPropertyAccessExpression(callee) || !ts.isIdentifier(callee.name)) return null;
    const receiver = unwrap(callee.expression);
    const create = ['create', 'createApplicationContext'].includes(callee.name.text) && packageExport(this.checker, receiver, ['@nestjs/core'])?.name === 'NestFactory';
    const app = !create && isNestApplication(this.checker, receiver);
    if (!create && !app) {
      // `app.getHttpAdapter().getInstance()` and the Express instance's settings.
      return bootRegistry?.expressCall(this, node, receiver, callee.name.text) ?? null;
    }
    if (!bootRegistry) {
      throw new Unsupported(node, `\`${firstLineOf(node)}\` is supported in the bootstrap's code only`, undefined, Code.BOOTSTRAP);
    }
    return create ? bootRegistry.create(this, node) : bootRegistry.appCall(this, node, receiver, callee.name.text);
  }

  /** A name no identifier can have, for a value the desugared code keeps. */
  hidden(prefix) {
    this.hiddenCount = (this.hiddenCount ?? 0) + 1;
    return `#${prefix}${this.hiddenCount}`;
  }

  /**
   * The statements of a parameter's default value and pattern: `parameter` arrived in
   * the hidden local `hidden`. A default applies when the argument is `undefined`
   * (not `null`) and is evaluated then, after the earlier parameters are bound.
   */
  parameter(parameter, hidden) {
    let value = { kind: 'local', name: hidden };
    if (parameter.initializer) value = this.defaulted(value, parameter.initializer);
    return this.bindPattern(parameter.name, value, 'let', { site: 'parameter' });
  }

  /** `value === undefined ? initializer : value`, for a `value` that is a local (read twice). */
  defaulted(value, initializer) {
    return {
      kind: 'conditional',
      test: { kind: 'binary', op: '===', left: value, right: { kind: 'undefined' } },
      then: this.expression(initializer),
      otherwise: value,
    };
  }

  /**
   * Binds a name or a pattern to the IR `value`, as `const`/`let` statements. `site`
   * says where the pattern is, which decides V8's `TypeError` when the value cannot be
   * destructured: `declaration` (with the `source` expression), `parameter`, `forOf`
   * (an element of `for...of`), `object` or `array` (nested in such a pattern).
   */
  bindPattern(name, value, kind, { site, source = null }) {
    if (ts.isIdentifier(name)) {
      const local = asciiName(name);
      this.declare(resolveSymbol(this.checker, name), local);
      return [{ kind, name: local, value }];
    }
    const out = [];
    const temp = (prefix, init) => {
      const hidden = this.hidden(prefix);
      out.push({ kind: 'const', name: hidden, value: init });
      return { kind: 'local', name: hidden };
    };
    // A default reads the element once: `#t === undefined ? default : #t`.
    const withDefault = (element, read) => (element.initializer ? this.defaulted(temp('t', read), element.initializer) : read);
    if (ts.isObjectBindingPattern(name)) {
      const [first] = name.elements;
      if (!first) throw new Unsupported(name, 'an empty object pattern is not supported', PATTERN_HELP);
      const firstKey = first.dotDotDotToken ? null : this.patternKey(first);
      let object;
      if (site === 'object' || site === 'array') {
        // Nested: V8 reads the first property, whose `TypeError` is the one of a read.
        if (firstKey === null) throw new Unsupported(name, 'a nested object pattern that starts with `...rest` is not supported', PATTERN_HELP);
        object = temp('d', value);
      } else {
        const text = site === 'declaration' ? v8Text(source) : site === 'forOf' ? '.for' : null;
        if (firstKey === null && text === null) {
          throw new Unsupported(name, 'a parameter pattern that starts with `...rest` is not supported', PATTERN_HELP);
        }
        object = temp('d', { kind: 'coercible', value, property: firstKey, text });
      }
      const keys = [];
      for (const element of name.elements) {
        const wrong = gatewayPatternProblem(this.gatewayContext(), name, element);
        if (wrong) throw new Unsupported(wrong.node, wrong.problem, wrong.help);
        if (element.dotDotDotToken) {
          out.push(...this.bindPattern(element.name, { kind: 'objectRest', value: object, excluded: keys }, kind, { site: 'object' }));
          continue;
        }
        const key = this.patternKey(element);
        keys.push(key);
        const read = this.memberRead(object, element.propertyName ?? element.name, key);
        out.push(...this.bindPattern(element.name, withDefault(element, read), kind, { site: 'object' }));
      }
      return out;
    }
    // An array pattern: the iterator protocol over an array (live) or a string.
    if (site === 'object') {
      throw new Unsupported(name, 'an array pattern inside an object pattern is not supported yet', PATTERN_HELP);
    }
    this.checkIterable(site === 'declaration' ? source : name);
    let message = null;
    if (site === 'declaration') message = arrayPatternMessage(source);
    else if (site === 'forOf') message = '.for is not iterable';
    const array = temp('a', { kind: 'iterable', value, message });
    // An iterator (a `Map`'s, a `Set`'s) steps once per element, holes included.
    const stepsHoles = !isArrayOrStringType(this.checker, this.checker.getTypeAtLocation(site === 'declaration' ? source : name));
    name.elements.forEach((element, index) => {
      if (ts.isOmittedExpression(element)) {
        if (stepsHoles) out.push({ kind: 'expression', value: { kind: 'element', array, index } });
        return;
      }
      if (element.dotDotDotToken) {
        out.push(...this.bindPattern(element.name, { kind: 'restFrom', array, start: index }, kind, { site: 'array' }));
        return;
      }
      const read = { kind: 'element', array, index };
      out.push(...this.bindPattern(element.name, withDefault(element, read), kind, { site: 'array' }));
    });
    return out;
  }

  /** The request of a guard, an interceptor or `@Req()`, or `context.switchToHttp().getRequest()`. */
  isRequest(node) {
    return this.localOf(node)?.kind === 'request' || this.isGetRequest(node);
  }

  /**
   * An object pattern over the request (`const { method, originalUrl } = request`):
   * each element reads `request.<key>` as a member read of the request does, in
   * order (the request is an object, so destructuring it never throws). A `...rest`
   * element would copy Express's own properties, which are not modelled.
   */
  requestPattern(pattern, source, kind) {
    const out = [];
    const local = this.localOf(source);
    let request;
    if (local) {
      request = { kind: 'local', name: local.name };
    } else {
      const hidden = this.hidden('r');
      out.push({ kind: 'const', name: hidden, value: this.expression(source) });
      request = { kind: 'local', name: hidden };
    }
    if (pattern.elements.length === 0) throw new Unsupported(pattern, 'an empty object pattern is not supported', PATTERN_HELP);
    for (const element of pattern.elements) {
      if (element.dotDotDotToken) throw new Unsupported(element, 'a `...rest` element in a pattern of the request is not supported: it would copy the properties Express sets', REQUEST_HELP);
      const key = this.patternKey(element);
      let read = this.requestMember(element.propertyName ?? element.name, request, key);
      if (element.initializer) {
        const hidden = this.hidden('t');
        out.push({ kind: 'const', name: hidden, value: read });
        read = this.defaulted({ kind: 'local', name: hidden }, element.initializer);
      }
      out.push(...this.bindPattern(element.name, read, kind, { site: 'object' }));
    }
    return out;
  }

  /** The property name an object pattern's element reads. */
  patternKey(element) {
    const key = element.propertyName ?? element.name;
    if (ts.isIdentifier(key) || ts.isStringLiteral(key) || ts.isNoSubstitutionTemplateLiteral(key)) return this.objectKey(key, key.text);
    if (ts.isNumericLiteral(key)) return String(Number(key.text));
    throw new Unsupported(key, 'computed keys in patterns are not supported yet', PATTERN_HELP);
  }

  /** What `for...of`, a spread or an array pattern iterates must be an array, a string, a `Map`, a `Set` or one of their iterators. */
  checkIterable(node) {
    if (isIterableType(this.checker, this.checker.getTypeAtLocation(node), this.program)) return;
    throw new Unsupported(
      node,
      `iterating a value of type \`${this.checker.typeToString(this.checker.getTypeAtLocation(node))}\` is not supported yet: only arrays, strings, \`Map\`s, \`Set\`s and their iterators are`,
      PATTERN_HELP,
    );
  }

  /**
   * The argument a built-in iterates (`new Map(entries)`, `Array.from(items)`): a value
   * of a type without `[Symbol.iterator]` is fine (V8's `TypeError`, or an array-like
   * for `Array.from`); an iterable must be one this runtime iterates.
   */
  checkIteratedArgument(node) {
    const type = this.checker.getTypeAtLocation(node);
    const parts = (t) => (t.isUnion() ? t.types : [t]);
    if (parts(this.checker.getNonNullableType(type)).every((part) => isIterableType(this.checker, part, this.program) || !hasIterator(this.checker, part))) return;
    this.checkIterable(node);
  }

  /** `for (init; test; update) body` */
  forStatement(node) {
    const init = [];
    if (node.initializer) {
      if (ts.isVariableDeclarationList(node.initializer)) init.push(...this.declarationList(node.initializer, node.initializer));
      else init.push({ kind: 'expression', value: this.expression(node.initializer) });
    }
    const test = node.condition ? this.expression(node.condition) : null;
    const update = node.incrementor ? this.expression(node.incrementor) : null;
    const loop = { kind: 'loop', test, update, body: this.branch(node.statement), post: false };
    return [{ kind: 'block', body: [...init, loop] }];
  }

  /** `for (const x of iterable) body` over an array (read live) or a string. */
  forOfStatement(node) {
    if (node.awaitModifier) throw new Unsupported(node, '`for await...of` statements are not supported yet', SUBSET_HELP);
    const list = node.initializer;
    if (!ts.isVariableDeclarationList(list) || list.declarations.length !== 1) {
      throw new Unsupported(node.initializer, '`for...of` must declare its variable here: `for (const x of items)`', SUBSET_HELP);
    }
    const kind = list.flags & ts.NodeFlags.Const ? 'const' : list.flags & ts.NodeFlags.Let ? 'let' : null;
    if (!kind) throw new Unsupported(list, 'only `const` and `let` declarations are supported', SUBSET_HELP);
    this.checkIterable(node.expression);
    const iterable = this.expression(node.expression);
    const message = iterableMessage(node.expression);
    const [declaration] = list.declarations;
    let name;
    let prologue = [];
    if (ts.isIdentifier(declaration.name)) {
      name = asciiName(declaration.name);
      this.declare(resolveSymbol(this.checker, declaration.name), name);
    } else {
      name = this.hidden('e');
      prologue = this.bindPattern(declaration.name, { kind: 'local', name }, kind, { site: 'forOf' });
    }
    return [{ kind: 'forOf', name, iterable, message, body: [...prologue, ...this.branch(node.statement)] }];
  }

  /** `switch`: strict equality, fall through, `default` anywhere. */
  switchStatement(node) {
    const clauses = node.caseBlock.clauses;
    // A `const`/`let` of one clause read in another is in its temporal dead zone when
    // that clause was jumped to, which throws a `ReferenceError`: not reproduced.
    clauses.forEach((clause, i) => {
      const declared = new Set();
      for (const statement of clause.statements) {
        if (!ts.isVariableStatement(statement)) continue;
        for (const declaration of statement.declarationList.declarations) {
          const names = [];
          const collect = (n) => (ts.isIdentifier(n) ? names.push(n) : n.elements?.forEach((e) => !ts.isOmittedExpression(e) && collect(e.name)));
          collect(declaration.name);
          for (const n of names) declared.add(resolveSymbol(this.checker, n));
        }
      }
      if (declared.size === 0) return;
      clauses.forEach((other, j) => {
        if (i === j) return;
        const visit = (n) => {
          if (ts.isIdentifier(n) && declared.has(resolveSymbol(this.checker, n))) {
            throw new Unsupported(n, `\`${n.text}\` is declared in another clause of this \`switch\`: wrap that clause's statements in a block`, SUBSET_HELP);
          }
          ts.forEachChild(n, visit);
        };
        other.statements.forEach(visit);
      });
    });
    const discriminant = this.expression(node.expression);
    const cases = clauses.map((clause) => ({
      test: ts.isCaseClause(clause) ? this.classValue(clause.expression) ?? this.expression(clause.expression) : null,
      body: this.statements(clause.statements),
    }));
    return [{ kind: 'switch', discriminant, cases }];
  }

  /**
   * `a?.b.c`, `a?.[k]`, `a?.m()`: the receiver once, then the rest of the chain, the
   * whole chain `undefined` when the receiver is `null` or `undefined`. `root` is the
   * outermost node of the chain; a later `?.` in it is a chain of its own around this.
   */
  optionalChain(root) {
    const joined = ts.isCallExpression(root) ? joinedThen(this.gatewayContext(), root) : null;
    if (joined?.call) return this.expression(joined.call);
    const links = [];
    let link = root;
    for (;;) {
      links.push(link);
      if (link.questionDotToken) break;
      link = unwrap(link.expression);
    }
    // `ack?.(value)`: only a client that wants an answer has one.
    const ack = ts.isCallExpression(link) && ts.isIdentifier(unwrap(link.expression)) && this.acks.has(resolveSymbol(this.checker, unwrap(link.expression)));
    if (ts.isCallExpression(link) && !ack) throw new Unsupported(link, 'optional calls (`f?.()`) are not supported yet', SUBSET_HELP);
    const receiver = unwrap(link.expression);
    // `e?.message` of a `catch (e)` binding: a caught error is never `null` or `undefined`
    // (only errors are thrown in the supported subset).
    const caught = links.length === 1 && ts.isPropertyAccessExpression(root) ? this.caughtBinding(receiver) : null;
    if (caught) {
      const read = this.caughtRead(root, receiver, caught, root.name.text, false);
      return caught.optional ? { kind: 'conditional', test: { kind: 'local', name: caught.name }, then: read, otherwise: { kind: 'undefined' } } : read;
    }
    if (ts.isPropertyAccessExpression(receiver) && isThis(receiver.expression) && ts.isIdentifier(receiver.name)) {
      const field = receiver.name.text;
      if (this.owner?.deps.has(field) || this.owner?.loggers?.has(field)) {
        throw new Unsupported(receiver, `optional chaining on the injected provider \`this.${field}\` is not supported yet`, SUBSET_HELP);
      }
    }
    const value = this.expression(receiver);
    const name = this.hidden('o');
    this.substitutes.set(receiver, name);
    for (const node of links) this.chainLinks.add(node);
    try {
      return { kind: 'optional', value, name, then: this.expression(root) };
    } finally {
      this.substitutes.delete(receiver);
      for (const node of links) this.chainLinks.delete(node);
    }
  }

  /** Every class of the application. */
  appClasses() {
    return this.program
      .getSourceFiles()
      .filter((file) => !file.isDeclarationFile && !file.fileName.includes('/node_modules/'))
      .flatMap((file) => {
        const found = [];
        const visit = (n) => {
          if (ts.isClassLike(n)) found.push(n);
          ts.forEachChild(n, visit);
        };
        visit(file);
        return found;
      });
  }

  /**
   * `String` or a class of the application where a pipe compares `metadata.metatype`: an
   * operand of `===`, a `case`, an element of an array (`[String, Number].includes(metatype)`).
   * Null for anything else. The runtime tells classes of the application apart by name.
   */
  classValue(node) {
    node = unwrap(node);
    if (!ts.isIdentifier(node)) return null;
    const symbol = resolveSymbol(this.checker, node);
    if (this.locals.has(symbol)) return null;
    const value = (...args) => ({ kind: 'builtin', id: 'class', args, callee: node.text, prototypes: [] });
    const name = { kind: 'string', value: node.text };
    if (CLASS_VALUES.has(node.text) && this.isNodeGlobal(symbol)) return value(name);
    const declaration = classDeclarationOf(this.checker, node);
    if (!declaration?.name || isFromPackage(declaration) || !ts.findAncestor(node, ts.isFunctionLike)) return null;
    // An entity class in `entities: [User]` is TypeORM's to read.
    if (packageValueOf(this.checker, node, this.program)) return null;
    if (this.appClasses().filter((c) => c.name?.text === declaration.name.text).length > 1) {
      throw new Unsupported(node, `\`${node.text}\` is not supported as a value: another class of this application has its name too`, SUBSET_HELP);
    }
    const text = classText(this.checker, declaration);
    return value({ kind: 'string', value: declaration.name.text }, text === null ? { kind: 'null' } : { kind: 'string', value: text });
  }

  /** `value instanceof X` for a class of the application, `Array`, an HttpException class or a jsonwebtoken error class. */
  instanceOf(node) {
    const caught = ts.isIdentifier(unwrap(node.left)) ? this.localOf(unwrap(node.left)) : null;
    const value = caught?.kind === 'caught' ? { kind: 'local', name: caught.name } : this.expression(node.left);
    const right = unwrap(node.right);
    const fail = () => {
      // A class of a library the build does not read (ajv's `ValidationError`).
      const owner = ts.isIdentifier(right) || ts.isPropertyAccessExpression(right) ? this.libraryOf(resolveSymbol(this.checker, right)?.declarations?.[0]) : null;
      if (owner && !/^the package @nestjs\//.test(owner)) {
        throw new Unsupported(node.right, `\`${right.getText()}\` is a class of ${owner}: \`instanceof\` with it is not supported`, SUBSET_HELP, Code.PACKAGE);
      }
      throw new Unsupported(node.right, 'the right side of `instanceof` must be a class of this application, `Array`, `Date`, `Map`, `Set`, `Object`, `Error` (or another standard error class), an HttpException class of @nestjs/common or an error class of jsonwebtoken here', SUBSET_HELP);
    };
    // An error class of a registered package (`Prisma.PrismaClientKnownRequestError`).
    const packageError = packageErrorClass(this.checker, right);
    if (packageError?.problem) throw new Unsupported(node.right, packageError.problem, packageError.help, Code.PACKAGE);
    if (packageError) return { kind: 'instanceOf', value, target: { kind: 'exception', name: packageError.name } };
    if (!ts.isIdentifier(right)) fail();
    if (right.text === 'Array' && this.isGlobal(resolveSymbol(this.checker, right))) return { kind: 'instanceOf', value, target: { kind: 'array' } };
    if (['Date', 'Map', 'Object', 'Set'].includes(right.text) && this.isGlobal(resolveSymbol(this.checker, right))) {
      return { kind: 'instanceOf', value, target: { kind: 'builtin', name: right.text } };
    }
    if (this.isErrorClass(right)) return { kind: 'instanceOf', value, target: { kind: 'exception', name: right.text } };
    // jsonwebtoken's errors, also as @nestjs/jwt re-exports them: what `JwtService` throws.
    const jwtError = packageExport(this.checker, right, ['@nestjs/jwt', 'jsonwebtoken', '@types/jsonwebtoken']);
    if (jwtError && JWT_ERRORS.includes(jwtError.name)) return { kind: 'instanceOf', value, target: { kind: 'exception', name: jwtError.name } };
    const declaration = classDeclarationOf(this.checker, right);
    if (!declaration) fail();
    if (isFromPackage(declaration)) {
      if (!packageExport(this.checker, right, ['@nestjs/common']) || !this.isHttpException(right)) fail();
      return { kind: 'instanceOf', value, target: { kind: 'exception', name: right.text } };
    }
    const name = declaration.name?.text;
    if (!name) fail();
    if (this.extendedError(right) === 'WsException') throw new Unsupported(node.right, `\`instanceof ${name}\` is not supported yet: \`${name}\` extends \`WsException\`, and which class was thrown is not kept`, 'test `instanceof WsException`, and tell them apart by `getError()`');
    const classes = this.appClasses();
    // The prototype chain: `X` and every class of the application that extends it.
    const chain = [declaration];
    for (let i = 0; i < chain.length; i++) {
      for (const other of classes) {
        const clause = other.heritageClauses?.find((c) => c.token === ts.SyntaxKind.ExtendsKeyword);
        const base = clause && unwrap(clause.types[0].expression);
        if (base && !chain.includes(other) && ts.isIdentifier(base) && classDeclarationOf(this.checker, base) === chain[i]) chain.push(other);
      }
    }
    const names = [];
    for (const member of chain) {
      const own = member.name?.text;
      if (!own) throw new Unsupported(node.right, `\`instanceof ${name}\` is not supported: a class without a name extends it`, SUBSET_HELP);
      if (classes.filter((c) => c.name?.text === own).length > 1) {
        throw new Unsupported(node.right, `\`instanceof ${name}\` is not supported: another class of this application is named \`${own}\` too`, SUBSET_HELP);
      }
      names.push(own);
    }
    return { kind: 'instanceOf', value, target: { kind: 'named', names } };
  }

  /** `super.method(args)`: the nearest base class's method of that name, on `this`. */
  superCall(node, callee) {
    const name = callee.name.text;
    const chain = this.owner?.chain;
    const at = chain && this.lexicalClass ? chain.indexOf(this.lexicalClass) : -1;
    for (let k = at - 1; k >= 0; k--) {
      const method = findMethod(chain[k], name);
      if (method) {
        return { kind: 'methodCall', receiver: { kind: 'this' }, class: this.owner.id, method: this.owner.superMethod(method), args: node.arguments.map((arg) => this.expression(arg)) };
      }
    }
    // A method of a package's base class (`super.canActivate(context)` of `AuthGuard()`).
    const base = chain?.base;
    if (base?.superCall) return base.superCall(this.baseApi(), name, [...node.arguments], callee);
    const hidden = base?.superMethod(name);
    if (hidden) {
      for (const arg of node.arguments) {
        if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported yet');
      }
      return { kind: 'methodCall', receiver: { kind: 'this' }, class: this.owner.id, method: hidden, args: base.superArgs(this.baseApi(), name, [...node.arguments]) };
    }
    throw new Unsupported(callee, `\`super.${name}()\` is supported for a method of a base class of this application here`, CLASS_HELP);
  }

  /** What a package's base class (`chain.base`) compiles the code it reads with. */
  baseApi() {
    return {
      expression: (node) => this.expression(node),
      localOf: (node) => this.localOf(node),
      // `new WsException(...)`, as `throw` takes it.
      exception: (node) => {
        const thrown = ts.isNewExpression(unwrap(node)) ? this.throwStatement({ expression: node }) : null;
        return thrown?.kind === 'rethrow' ? thrown.value : null;
      },
      fail: (node, message) => {
        throw new Unsupported(node, message, this.owner?.chain?.base?.help, Code.PACKAGE);
      },
    };
  }

  /**
   * An expression whose value is only tested (`if (err || !user)`): there, a caught value
   * that passport hands `handleRequest` (`err`, `info`) may be read, since an object is
   * always truthy and nothing reads its text.
   */
  test(node) {
    const inner = unwrap(node);
    if (ts.isIdentifier(inner)) {
      const local = this.localOf(inner);
      if (local?.kind === 'caught' && (local.testable || local.optional)) return { kind: 'local', name: local.name };
    }
    if (ts.isPrefixUnaryExpression(inner) && inner.operator === ts.SyntaxKind.ExclamationToken) {
      return { kind: 'unary', op: '!', operand: this.test(inner.operand) };
    }
    if (ts.isBinaryExpression(inner) && [ts.SyntaxKind.BarBarToken, ts.SyntaxKind.AmpersandAmpersandToken].includes(inner.operatorToken.kind)) {
      const op = inner.operatorToken.kind === ts.SyntaxKind.BarBarToken ? '||' : '&&';
      return { kind: 'logical', op, left: this.test(inner.left), right: this.test(inner.right) };
    }
    return this.expression(node);
  }

  /** `x == null`, `x != undefined`: the one abstract equality that is supported. */
  looseNull(node, negate) {
    const isNullish = (n) => {
      n = unwrap(n);
      if (n.kind === ts.SyntaxKind.NullKeyword) return true;
      if (!ts.isIdentifier(n) || n.text !== 'undefined') return false;
      const symbol = resolveSymbol(this.checker, n);
      return this.isGlobal(symbol) || !symbol?.declarations?.length;
    };
    let operand;
    if (isNullish(node.right)) operand = node.left;
    else if (isNullish(node.left)) operand = node.right;
    else {
      throw new Unsupported(
        node.operatorToken,
        `\`${node.operatorToken.getText()}\` is supported only against \`null\` or \`undefined\` (\`x == null\`) yet: other operands convert with JavaScript's abstract equality; write \`${negate ? '!==' : '==='}\``,
        SUBSET_HELP,
      );
    }
    const test = { kind: 'isNullish', value: this.expression(operand) };
    return negate ? { kind: 'unary', op: '!', operand: test } : test;
  }

  /**
   * `try { } catch (e) { } finally { }`: `e` (a local of kind `caught`) holds whatever
   * the `try` block threw; what code may do with it is in `caughtRead()`.
   */
  tryStatement(node) {
    const body = this.statements(node.tryBlock.statements);
    let binding = null;
    let handler = null;
    if (node.catchClause) {
      const declaration = node.catchClause.variableDeclaration;
      if (declaration) {
        if (!ts.isIdentifier(declaration.name)) {
          throw new Unsupported(declaration.name, 'a pattern in `catch (...)` is not supported: it reads properties of the caught error, whose text may be V8\'s or a package\'s', CATCH_HELP);
        }
        binding = asciiName(declaration.name);
        this.declare(resolveSymbol(this.checker, declaration.name), binding, 'caught');
      }
      handler = this.statements(node.catchClause.block.statements);
    }
    const finalizer = node.finallyBlock ? this.statements(node.finallyBlock.statements) : null;
    return { kind: 'try', body, binding, handler, finalizer };
  }

  /** `throw new Error(message)` (or another standard error class of JavaScript). */
  throwNew(created) {
    const name = created.expression.text;
    const args = [...(created.arguments ?? [])];
    for (const arg of args) {
      if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported');
    }
    if (args.length > 1) {
      throw new Unsupported(args[1], `the options of \`new ${name}(message, options)\` (\`cause\`) are not supported yet`, THROW_HELP);
    }
    let message = null;
    if (args.length === 1) {
      const type = this.checker.getTypeAtLocation(args[0]);
      const parts = type.isUnion() ? type.types : [type];
      if (!parts.every((t) => t.flags & (ts.TypeFlags.StringLike | ts.TypeFlags.Undefined)) && !this.caughtText(args[0])) {
        throw new Unsupported(args[0], `the message of \`new ${name}()\` must be a string here`, THROW_HELP);
      }
      message = this.expression(args[0]);
    }
    return { kind: 'throwNew', class: name, message };
  }

  /** `X` names one of JavaScript's standard error classes (`Error`, `TypeError`, ...). */
  isErrorClass(identifier) {
    return ERROR_CLASSES.has(identifier.text) && this.isGlobal(resolveSymbol(this.checker, identifier));
  }

  /**
   * `e.getStatus()`, `e.getResponse()`, `e.message` or `e.name` of a caught error `e`
   * (`property`; `call` for a method call): only where TypeScript knows `e` is an
   * HttpException of @nestjs/common (after `e instanceof NotFoundException`), whose
   * message and name come from the arguments of its constructor, never from V8.
   */
  caughtRead(node, object, local, property, call) {
    const reads = call ? { getStatus: 'status', getResponse: 'response', toString: 'string' } : { message: 'message', name: 'name' };
    const text = `${object.text}.${property}${call ? '()' : ''}`;
    if (!call && property === 'stack') {
      throw new Unsupported(
        node,
        `\`${text}\` is supported only as the stack of a \`Logger\` line (\`this.logger.error(message, ${text})\`): it holds V8's stack frames, which a binary has none of`,
        CATCH_HELP,
      );
    }
    // An own property of a package's error TypeScript narrowed it to (`e.code` inside
    // `if (e instanceof Prisma.PrismaClientKnownRequestError)`).
    const packageError = packageErrorOfType(this.checker, this.checker.getTypeAtLocation(object));
    // `e.getError()` where TypeScript knows a `WsException` (M24).
    if (call && property === 'getError' && node.arguments.length === 0 && packageError?.name === 'WsException') {
      return { kind: 'package', function: 'ws.error', args: [{ kind: 'local', name: local.name }] };
    }
    if (!call && packageError?.fields?.includes(property)) return { kind: 'member', object: { kind: 'local', name: local.name }, property };
    if (!Object.hasOwn(reads, property)) {
      throw new Unsupported(node, `\`${text}\` of a caught error is not supported: ${CAUGHT_USES}`, CATCH_HELP);
    }
    if (call && node.arguments.length > 0) throw new Unsupported(node, `\`${object.text}.${property}()\` takes no arguments`, CATCH_HELP);
    // The text of a `catch (e)` binding: exact (an HttpException, an error of the
    // application or of a ported package) or refused at run time (500 + log).
    if (!local.testable && ['message', 'name', 'string'].includes(reads[property])) {
      return { kind: 'caught', read: reads[property], value: { kind: 'local', name: local.name } };
    }
    if (!this.isHttpExceptionType(this.checker.getTypeAtLocation(object))) {
      const why = call
        ? `on another error it throws V8's \`TypeError\` (\`${object.text}.${property} is not a function\`)`
        : `another error's ${property} can be text that V8 or a package wrote, which nest-ultrafast does not reproduce`;
      throw new Unsupported(
        node,
        `\`${text}\` of a caught error is supported only where TypeScript knows it is an HttpException (inside \`if (${object.text} instanceof HttpException)\` or one of its subclasses): ${why}`,
        CATCH_HELP,
      );
    }
    return { kind: 'caught', read: reads[property], value: { kind: 'local', name: local.name } };
  }

  /** `String(e)` of a `catch (e)` binding `node` (`` `${e}` ``), else null. */
  caughtString(node) {
    const local = this.caughtBinding(node);
    return local ? { kind: 'caught', read: 'string', value: { kind: 'local', name: local.name } } : null;
  }

  /** The local of a `catch (e)` binding `node` names, else null. */
  caughtBinding(node) {
    const inner = unwrap(node);
    const local = ts.isIdentifier(inner) ? this.localOf(inner) : null;
    return local?.kind === 'caught' && !local.testable ? local : null;
  }

  /** `e.message` or `e.name` of a `catch (e)` binding: a string at run time (or refused). */
  caughtText(node) {
    const inner = unwrap(node);
    return ts.isPropertyAccessExpression(inner) && ['message', 'name'].includes(inner.name.text) && this.caughtBinding(inner.expression) !== null;
  }

  /** `e.stack` of a `catch (e)` binding. */
  caughtStack(node) {
    const inner = unwrap(node);
    return ts.isPropertyAccessExpression(inner) && !inner.questionDotToken && inner.name.text === 'stack' && this.caughtBinding(inner.expression) !== null;
  }

  /** Every part of `type` is HttpException of @nestjs/common or a subclass of it. */
  isHttpExceptionType(type) {
    const parts = type.isUnion() ? type.types : [type];
    return parts.every((part) => {
      for (let t = part; t; ) {
        const symbol = t.getSymbol();
        if (symbol?.name === 'HttpException' && symbol.declarations?.[0]?.getSourceFile().fileName.includes('/@nestjs/common/')) return true;
        t = t.isClassOrInterface() ? this.checker.getBaseTypes(t)[0] : undefined;
      }
      return false;
    });
  }

  throwStatement(node) {
    const thrown = unwrap(node.expression);
    // `throw err || new UnauthorizedException()` with what passport hands
    // `handleRequest`: `err` again when it is set, else the exception.
    if (ts.isBinaryExpression(thrown) && thrown.operatorToken.kind === ts.SyntaxKind.BarBarToken) {
      const left = unwrap(thrown.left);
      const local = ts.isIdentifier(left) ? this.localOf(left) : null;
      if (local?.kind === 'caught' && local.testable) {
        const value = { kind: 'local', name: local.name };
        return { kind: 'if', test: value, then: [{ kind: 'rethrow', value }], otherwise: [this.throwStatement({ expression: thrown.right })] };
      }
    }
    // `throw e` of a caught error: the same error again.
    const caught = ts.isIdentifier(thrown) ? this.localOf(thrown) : null;
    if (caught?.kind === 'caught') return { kind: 'rethrow', value: { kind: 'local', name: caught.name } };
    // An error class of a registered package (`new ThrottlerException(message)`): what
    // its runtime support makes of the arguments, thrown.
    const throwable = ts.isNewExpression(thrown) && ts.isIdentifier(thrown.expression) ? packageThrowable(this.checker, thrown.expression) : undefined;
    if (throwable?.problem) throw new Unsupported(thrown.expression, throwable.problem, throwable.help, Code.PACKAGE);
    if (throwable) {
      const args = [...(thrown.arguments ?? [])];
      for (const arg of args) {
        if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported');
      }
      if (args.length > throwable.arguments) throw new Unsupported(args[throwable.arguments], `\`new ${throwable.name}()\` takes at most ${throwable.arguments} argument${throwable.arguments === 1 ? '' : 's'} here`);
      return { kind: 'rethrow', value: { kind: 'package', function: throwable.function, args: args.map((arg) => this.expression(arg)) } };
    }
    if (ts.isNewExpression(thrown) && ts.isIdentifier(thrown.expression) && this.isErrorClass(thrown.expression)) return this.throwNew(thrown);
    if (!ts.isNewExpression(thrown) || !ts.isIdentifier(thrown.expression)) {
      throw new Unsupported(node.expression, 'only `throw new <HttpException class>(...)`, `throw new Error(message)` and `throw e` of a caught error are supported yet', THROW_HELP);
    }
    const exported = packageExport(this.checker, thrown.expression, ['@nestjs/common']);
    if (!exported || !this.isHttpException(thrown.expression)) {
      const own = classDeclarationOf(this.checker, thrown.expression) && this.extendedError(thrown.expression);
      if (own === 'WsException') {
        const args = [...(thrown.arguments ?? [])];
        for (const arg of args) if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported');
        return { kind: 'block', body: this.ownWsException(thrown.expression, args.map((arg) => this.expression(arg))) };
      }
      if (own) throw new Unsupported(thrown.expression, `\`${thrown.expression.text}\` extends \`${own}\`: an exception class of the application's own is not supported yet; throw \`new ${own}(...)\` itself`, THROW_HELP);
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
    return this.extendedError(identifier) === 'HttpException';
  }

  /**
   * `throw new X(...)` of a class `X` that extends `WsException` and only passes something
   * on to it: the constructors' parameters, then the `WsException`. Whatever could tell the
   * two classes apart (`instanceof X`, `@Catch(X)`, printing it) is refused where it stands.
   */
  ownWsException(name, args, words = null) {
    const throwable = packageThrowable(this.checker, name);
    if (throwable?.problem) throw new Unsupported(name, throwable.problem, throwable.help, Code.PACKAGE);
    if (throwable) return [{ kind: 'rethrow', value: { kind: 'package', function: throwable.function, args: [args[0] ?? { kind: 'undefined' }, { kind: 'string', value: words }] } }];
    const declaration = classDeclarationOf(this.checker, name);
    const base = declaration?.heritageClauses?.find((clause) => clause.token === ts.SyntaxKind.ExtendsKeyword)?.types[0].expression;
    const refuse = (node) => {
      throw new Unsupported(node, `\`${name.text}\` extends \`WsException\`: only a constructor that does nothing but call \`super(...)\` is supported in it yet`, 'pass what the client needs to `super({ ... })`, or throw `new WsException({ ... })` itself');
    };
    if (!base || !ts.isIdentifier(unwrap(base))) refuse(name);
    // `initMessage()` makes a message of the thrown class's name.
    words ??= declaration.name?.text.match(/[A-Z][a-z]+|[0-9]+/g)?.join(' ');
    if (!words) refuse(name);
    const constructor = declaration.members.find((member) => ts.isConstructorDeclaration(member) && member.body);
    const other = declaration.members.find((member) => !ts.isConstructorDeclaration(member) && !ts.isSemicolonClassElement(member));
    if (other) refuse(other);
    const out = [];
    const bind = (prefix, value) => {
      const hidden = this.hidden(prefix);
      out.push({ kind: 'const', name: hidden, value });
      return { kind: 'local', name: hidden };
    };
    let passed = args.map((arg) => bind('x', arg));
    if (constructor) {
      const [call, more] = constructor.body.statements;
      const inner = call && ts.isExpressionStatement(call) ? unwrap(call.expression) : null;
      if (more) refuse(more);
      if (!inner || !ts.isCallExpression(inner) || inner.expression.kind !== ts.SyntaxKind.SuperKeyword) refuse(call ?? constructor);
      constructor.parameters.forEach((parameter, index) => {
        if (parameter.modifiers?.length || parameter.dotDotDotToken || !ts.isIdentifier(parameter.name)) refuse(parameter);
        const value = passed[index] ?? { kind: 'undefined' };
        const local = bind('p', parameter.initializer ? this.defaulted(value, parameter.initializer) : value);
        this.declare(resolveSymbol(this.checker, parameter.name), local.name);
      });
      for (const arg of inner.arguments) if (ts.isSpreadElement(arg)) refuse(arg);
      passed = inner.arguments.map((arg) => bind('x', this.expression(arg)));
    }
    return [...out, ...this.ownWsException(unwrap(base), passed, words)];
  }

  /** Which of Nest's exceptions the class `identifier` names is, or extends, or null. */
  extendedError(identifier) {
    const type = this.checker.getTypeAtLocation(identifier);
    const construct = type.getConstructSignatures()[0];
    if (!construct) return null;
    for (let instance = construct.getReturnType(); instance; ) {
      const symbol = instance.getSymbol();
      const file = symbol?.declarations?.[0]?.getSourceFile().fileName;
      if ((symbol?.name === 'HttpException' && file?.includes('/@nestjs/common/')) || (symbol?.name === 'WsException' && file?.includes('/@nestjs/websockets/'))) return symbol.name;
      instance = instance.isClassOrInterface() ? this.checker.getBaseTypes(instance)[0] : undefined;
    }
    return null;
  }

  /** `...list` of an array literal, or among the arguments of `call`, for which V8 has other texts. */
  spreadItem(element, call = null) {
    this.checkIterable(element.expression);
    return { kind: 'spread', value: this.expression(element.expression), message: call ? (call.arguments.filter(ts.isSpreadElement).length === 1 && call.arguments.at(-1) === element ? `...${v8Text(element.expression)}` : null) : iterableMessage(element.expression) };
  }

  expression(node) {
    node = unwrap(node);
    if (this.substitutes.has(node)) return { kind: 'local', name: this.substitutes.get(node) };
    if (node.flags & ts.NodeFlags.OptionalChain && !this.chainLinks.has(node) && (ts.isPropertyAccessExpression(node) || ts.isElementAccessExpression(node) || ts.isCallExpression(node))) {
      return this.optionalChain(node);
    }
    const promiseOk = this.promiseOk;
    this.promiseOk = false;
    const observableOk = this.observableOk;
    this.observableOk = false;
    if (!observableOk && this.isObservable(node)) {
      if (this.fn.sse) throw new Unsupported(node, 'an Observable is supported here only as the value the `@Sse()` handler returns', SSE_HELP);
      if (this.fn.streams) throw new Unsupported(node, 'an Observable is supported here only as the value a message handler, `intercept()` or a method of that type returns', STREAM_HELP);
      throw new Unsupported(node, 'an Observable is supported only as the value `intercept()` returns: `next.handle()`, optionally with `.pipe(map(...), tap(...))`', RX_HELP);
    }
    if (observableOk && (this.fn.sse || this.fn.streams)) {
      const source = this.rxSource(node);
      if (source) return source;
    }
    if (this.appSymbol && ts.isAwaitExpression(node) && this.isAppGetUrl(node.expression)) return { kind: 'appUrl' };
    if (!promiseOk && !ts.isAwaitExpression(node) && isPromiseType(this.checker.getTypeAtLocation(node)) && !(ts.isCallExpression(node) && (joinsAtOnce(this.gatewayContext(), node) || joinedThen(this.gatewayContext(), node)))) {
      const method = this.calledAsyncMethod(node);
      throw new Unsupported(
        node,
        method ? `\`${method}\` is async: its promise must be awaited or returned here` : 'this promise must be awaited or returned here',
        PROMISE_HELP,
      );
    }
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return this.string(node, node.text);
    if (ts.isNumericLiteral(node)) return { kind: 'number', value: String(Number(node.text)) };
    // `require.main === module`: true in the entry file, which Node runs as the main module.
    const main = requireMainTest(this.checker, node);
    if (main) {
      if (!this.entry) throw new Unsupported(node, '`require.main === module` is supported in the entry file only', SUBSET_HELP);
      return { kind: 'bool', value: main === '===' };
    }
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
    // `import.meta.filename` / `import.meta.dirname` (Node 20.11+): the compiled module's path.
    if (ts.isPropertyAccessExpression(node) && ts.isMetaProperty(node.expression) && node.expression.keywordToken === ts.SyntaxKind.ImportKeyword && ['filename', 'dirname'].includes(node.name.text)) {
      return modulePath(this.program, node, node.name.text === 'dirname');
    }
    if (ts.isPropertyAccessExpression(node)) return this.member(node);
    if (ts.isElementAccessExpression(node)) return this.element(node);
    if (ts.isTaggedTemplateExpression(node)) {
      // A tag a registered package recognizes (Prisma's `this.prisma.$queryRaw\`...\``).
      const tagged = packageTaggedTemplate({ checker: this.checker, expression: (n) => this.expression(n) }, node);
      if (tagged?.problem) throw new Unsupported(tagged.node ?? node, tagged.problem, tagged.help, Code.PACKAGE);
      if (tagged) return tagged.ir;
      throw new Unsupported(node, 'tagged templates are not supported yet', SUBSET_HELP);
    }
    if (ts.isTemplateExpression(node)) {
      return {
        kind: 'template',
        quasis: [this.cooked(node.head), ...node.templateSpans.map((span) => this.cooked(span.literal))],
        values: node.templateSpans.map((span) => this.caughtString(span.expression) ?? this.expression(this.notTimeout(span.expression))),
      };
    }
    if (ts.isBinaryExpression(node)) {
      const assignment = ASSIGNMENT.get(node.operatorToken.kind);
      if (assignment) {
        const left = unwrap(node.left);
        const field = ts.isPropertyAccessExpression(left) && !left.questionDotToken ? this.providerField(left) : null;
        if (field) {
          if (assignment !== '=') throw new Unsupported(node.left, `\`${firstLineOf(left)}\` is a field of an injected provider: only \`=\` is supported for it here`, THIS_HELP);
          return { ...field.call, method: field.owner.fieldWriter(field.target, left.name.text), args: [this.expression(node.right)] };
        }
        if (ts.isElementAccessExpression(left) && !this.isConstantKey(left.argumentExpression) && isClientData(this.gatewayContext(), left.expression)) {
          if (assignment !== '=') throw new Unsupported(node.left, `only \`=\` is supported for \`${firstLineOf(left)}\` here: write \`${firstLineOf(left)} = ...\``, SUBSET_HELP);
          return { kind: 'package', function: 'gateway.set_data', args: [this.expression(left.expression), this.expression(left.argumentExpression), this.expression(node.right)] };
        }
        return { kind: 'assign', target: this.target(node.left), op: assignment, value: this.expression(node.right) };
      }
      if (node.operatorToken.kind === ts.SyntaxKind.InstanceOfKeyword) return this.instanceOf(node);
      if (node.operatorToken.kind === ts.SyntaxKind.EqualsEqualsToken) return this.looseNull(node, false);
      if (node.operatorToken.kind === ts.SyntaxKind.ExclamationEqualsToken) return this.looseNull(node, true);
      const operator = BINARY.get(node.operatorToken.kind);
      if (!operator) {
        throw new Unsupported(node.operatorToken, `the \`${node.operatorToken.getText()}\` operator is not supported yet`, SUBSET_HELP);
      }
      const [kind, op] = operator;
      if (kind === 'binary' && op !== '===' && op !== '!==') {
        this.notTimeout(node.left);
        this.notTimeout(node.right);
      }
      const operand = (side) => ((op === '===' || op === '!==') && this.classValue(side)) || this.expression(side);
      return { kind, op, left: operand(node.left), right: operand(node.right) };
    }
    if (ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) {
      const update = UPDATE.get(node.operator);
      if (update) {
        return { kind: 'update', target: this.target(node.operand), op: update, prefix: ts.isPrefixUnaryExpression(node) };
      }
      const op = ts.isPrefixUnaryExpression(node) ? UNARY.get(node.operator) : null;
      if (!op) throw new Unsupported(node, `the \`${ts.tokenToString(node.operator)}\` operator is not supported yet`, SUBSET_HELP);
      return { kind: 'unary', op, operand: op === '!' ? this.test(node.operand) : this.expression(this.notTimeout(node.operand)) };
    }
    if (ts.isConditionalExpression(node)) {
      return {
        kind: 'conditional',
        test: this.test(node.condition),
        then: this.expression(node.whenTrue),
        otherwise: this.expression(node.whenFalse),
      };
    }
    if (ts.isArrayLiteralExpression(node)) {
      for (const element of node.elements) {
        if (ts.isOmittedExpression(element)) throw new Unsupported(element, 'holes in array literals are not supported yet');
      }
      if (node.elements.some(ts.isSpreadElement)) {
        // `[a, ...b]`: each spread iterates its array (or string) when it is reached.
        return {
          kind: 'spreadArray',
          items: node.elements.map((element) => (ts.isSpreadElement(element) ? this.spreadItem(element) : { kind: 'item', value: this.classValue(element) ?? this.expression(element) })),
        };
      }
      return { kind: 'array', items: node.elements.map((element) => this.classValue(element) ?? this.expression(element)) };
    }
    if (ts.isTypeOfExpression(node)) return { kind: 'typeOf', value: this.expression(node.expression) };
    if (ts.isRegularExpressionLiteral(node)) {
      throw new Unsupported(node, "regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `RegExp` yet", SUBSET_HELP);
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
      throw new Unsupported(node, 'functions are supported only as the callback of an array method (`map`, `forEach`, `reduce`, `sort`, ...) or another built-in that calls them (`Map.prototype.forEach`, `Array.from`, `JSON.stringify`)', SUBSET_HELP);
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

  /** `symbol`: the variable a shorthand property (`{ list }`) reads, not the property. */
  identifier(node, symbol = resolveSymbol(this.checker, node)) {
    if (this.locals.get(symbol)?.kind === 'poisoned') throw POISONED;
    if ((node.text === '__dirname' || node.text === '__filename') && (symbol?.declarations ?? []).length > 0 && symbol.declarations.every((d) => d.getSourceFile().isDeclarationFile)) {
      if (isEsmFile(this.program, node.getSourceFile())) {
        throw new Unsupported(node, `\`${node.text}\` is not defined in an ES module: Node throws a ReferenceError (\`dirname(fileURLToPath(import.meta.url))\` is the module's directory)`, SUBSET_HELP);
      }
      return modulePath(this.program, node, node.text === '__dirname');
    }
    if (this.locals.has(symbol)) {
      const local = this.useLocal(node, symbol);
      // The `data` of a parameter decorator's factory: a constant for each use.
      if (local.kind === 'data') return local.value === undefined ? { kind: 'undefined' } : this.string(node, local.value);
      const uses = {
        context: '`context.switchToHttp().getRequest()`, `context.getHandler()` and `context.getClass()`',
        callHandler: '`next.handle()`',
        request: 'reading and writing its properties (`request.user`)',
        response: `calling its methods as a statement (\`${node.text}.status(201).json(value);\`)`,
        messageHost: 'calling its `getClient()`, `getData()` and `getPattern()`',
        contextResponse: `reading its status (\`${node.text}.statusCode\`)`,
        function: 'calling it',
        next: `calling it as the last thing the middleware does (\`${node.text}();\`, \`${node.text}(err);\`, \`return ${node.text}();\`)`,
        logger: `writing its lines (\`${node.text}.log(...)\`)`,
        dependency: `calling its methods (\`${node.text}.method()\`): it is an injected provider`,
        injected: `calling its methods (\`${node.text}.method()\`): it is the instance \`inject\` gives the factory`,
        depValue: `nothing yet: a constructor parameter that holds a value can be read as a parameter property (\`private readonly ${node.text}\`, then \`this.${node.text}\`)`,
      };
      if (local.kind === 'caught') {
        throw new Unsupported(node, `\`${node.text}\` holds a caught error: ${CAUGHT_USES}`, CATCH_HELP);
      }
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
    // A value a package reads as its own (typeorm's entity class in `entities: [...]`).
    const packaged = packageValueOf(this.checker, node, this.program);
    if (packaged?.problem) throw new Unsupported(node, packaged.problem, undefined, Code.PACKAGE);
    if (packaged) return packaged;
    const binding = this.moduleBinding(node, symbol);
    if (binding) return binding;
    const constant = this.constants ? constantLiteral(symbol) : null;
    if (constant) return this.expression(constant);
    const owner = this.libraryOf(symbol?.declarations?.[0]);
    if (owner) throw new Unsupported(node, `\`${node.text}\` is a value of ${owner}: reading it is not supported`, SUBSET_HELP, Code.PACKAGE);
    const unready = this.capturedTooEarly(node, symbol);
    if (unready) throw new Unsupported(node, unready, SUBSET_HELP);
    throw new Unsupported(node, `\`${node.text}\` is not a parameter or a local of this method`, SUBSET_HELP);
  }

  /**
   * Why a function made here cannot read local `node` (no local yet): its declaration
   * has not run when the function is made, because the function is part of the value
   * that declaration computes (`const t = setTimeout(() => clearTimeout(t), 10)`) or the
   * declaration comes later. A function stored for later copies what it reads when it is
   * made, where V8 reads the variable when the function runs. Null otherwise.
   */
  capturedTooEarly(node, symbol) {
    if (this.captures.length === 0) return null;
    const declaration = symbol?.declarations?.find((d) => ts.isVariableDeclaration(d) || ts.isBindingElement(d));
    if (!declaration || declaration.getSourceFile() !== node.getSourceFile()) return null;
    const statement = ts.findAncestor(declaration, (n) => ts.isVariableStatement(n) || ts.isForStatement(n) || ts.isForOfStatement(n) || ts.isForInStatement(n));
    if (!statement || ts.isSourceFile(statement.parent)) return null;
    const store = '; store it where the function reads it when it runs, such as a field (`this.timer = setTimeout(...)`)';
    if (node.pos >= declaration.pos && node.end <= declaration.end) {
      return `\`${node.text}\` is read by a function made while its own declaration is computed: the function copies the variables it reads when it is made, and \`${node.text}\` has no value yet then (V8 reads it when the function runs)${store}`;
    }
    if (node.pos < declaration.pos) {
      return `\`${node.text}\` is declared after the function that reads it is made: the function copies the variables it reads when it is made, and \`${node.text}\` has no value yet then (V8 reads it when the function runs)${store}`;
    }
    return null;
  }

  /**
   * A module-level binding of the application read as a value: a `const` of a literal
   * (its value), another `const` or an `enum` (a scope value, `{ kind: 'scope' }`).
   * Null for anything else.
   */
  moduleBinding(node, symbol) {
    const declaration = symbol?.declarations?.[0];
    if (!declaration || isFromPackage(declaration) || isAmbient(declaration)) return null;
    if (ts.isEnumDeclaration(declaration)) {
      this.checkEnum(node, symbol);
      return this.scopeRead(node, declaration);
    }
    if (ts.isFunctionDeclaration(declaration) && ts.isSourceFile(declaration.parent)) {
      throw new Unsupported(node, `\`${node.text}\` is a function of this module: it can only be called here (\`${node.text}(...)\`)`, MODULE_HELP);
    }
    if (ts.isBindingElement(declaration)) {
      let root = declaration.parent;
      while (root && !ts.isVariableDeclaration(root)) root = root.parent;
      if (root && entryConsts.has(root)) throw new Unsupported(node, ENTRY_CONST(node.text), MODULE_HELP);
      if (root && isModuleVariable(root)) {
        throw new Unsupported(node, `\`${node.text}\` comes from a destructuring module-level declaration, which is not supported yet`, MODULE_HELP);
      }
      return null;
    }
    if (!isModuleVariable(declaration)) return null;
    if (entryConsts.has(declaration)) throw new Unsupported(node, ENTRY_CONST(node.text), MODULE_HELP);
    const flags = declaration.parent.flags;
    if (!(flags & ts.NodeFlags.Const)) {
      throw new Unsupported(node, `\`${node.text}\` is a module-level \`${flags & ts.NodeFlags.Let ? 'let' : 'var'}\`: only module-level \`const\`s are supported yet`, MODULE_HELP);
    }
    if (!ts.isIdentifier(declaration.name)) {
      throw new Unsupported(node, `\`${node.text}\` comes from a destructuring module-level \`const\`, which is not supported yet`, MODULE_HELP);
    }
    if (!declaration.initializer) return null;
    const init = unwrap(declaration.initializer);
    if (ts.isArrowFunction(init) || ts.isFunctionExpression(init)) {
      throw new Unsupported(node, `\`${node.text}\` is a function of this module: it can only be called here (\`${node.text}(...)\`)`, MODULE_HELP);
    }
    if (!this.reads.has(declaration)) this.reads.set(declaration, node);
    const literal = constantLiteral(symbol);
    if (literal) return this.expression(literal);
    return this.scopeRead(node, declaration);
  }

  scopeRead(node, declaration) {
    if (!this.reads.has(declaration)) this.reads.set(declaration, node);
    return { kind: 'scope', id: scopeId(declaration) };
  }

  /** An `enum` of the application whose object can be read: one declaration, not `const`. */
  checkEnum(node, symbol) {
    const declarations = symbol.declarations.filter(ts.isEnumDeclaration);
    if (declarations.length > 1) {
      throw new Unsupported(node, `\`${node.text}\` is declared by more than one \`enum\` block, which is not supported yet`, MODULE_HELP);
    }
    if ((ts.getModifiers(declarations[0]) ?? []).some((m) => m.kind === ts.SyntaxKind.ConstKeyword)) {
      throw new Unsupported(node, `\`${node.text}\` is a \`const enum\`: only its members can be read (\`${node.text}.Member\`)`, MODULE_HELP);
    }
  }

  /**
   * `E.A` or `E['A']` of an `enum`: the member's value (TypeScript knows it; the
   * enum's members cannot be assigned), or null when `node` reads no enum member.
   * Package enums: those of @nestjs/common only (`HttpStatus.OK`).
   */
  enumMember(node) {
    const object = unwrap(node.expression);
    if (!ts.isIdentifier(object) && !ts.isPropertyAccessExpression(object)) return null;
    const target = resolveSymbol(this.checker, object);
    if (!target || !(target.flags & ts.SymbolFlags.Enum)) return null;
    const declaration = target.declarations?.find(ts.isEnumDeclaration);
    if (!declaration) return null;
    const key = ts.isPropertyAccessExpression(node) ? node.name.text : stringLiteral(unwrap(node.argumentExpression));
    const member = target.declarations
      .filter(ts.isEnumDeclaration)
      .flatMap((d) => d.members)
      .find((m) => (ts.isIdentifier(m.name) || ts.isStringLiteral(m.name)) && m.name.text === key);
    const value = member ? this.checker.getConstantValue(member) : undefined;
    if (isFromPackage(declaration)) {
      if (!declaration.getSourceFile().fileName.split('\\').join('/').includes('/node_modules/@nestjs/common/')) {
        throw new Unsupported(node, `\`${object.getText()}\` is an enum of a package: only the enums of @nestjs/common are supported yet`, MODULE_HELP);
      }
      if (value === undefined) throw new Unsupported(node, `only the members of \`${object.getText()}\` can be read here`, MODULE_HELP);
    } else {
      if (!this.reads.has(declaration)) this.reads.set(declaration, node);
      if (value === undefined) {
        if (ts.isElementAccessExpression(node)) {
          this.checkEnum(object, target);
          return null;
        }
        throw new Unsupported(node, `\`${node.getText()}\` is not a constant member of \`${object.getText()}\`: computed enum members are not supported yet`, MODULE_HELP);
      }
    }
    return typeof value === 'string' ? this.string(node, value) : { kind: 'number', value: String(value) };
  }

  /**
   * `Cls.member` of a static member of a class of the application (read through `Cls`
   * or a subclass): `{ owner, declaration }`, else null.
   */
  staticMember(node) {
    if (!ts.isPropertyAccessExpression(node) || !ts.isIdentifier(node.name)) return null;
    const object = unwrap(node.expression);
    const owner = ts.isIdentifier(object) ? classDeclarationOf(this.checker, object) : null;
    if (!owner || isFromPackage(owner)) return null;
    const declaration = resolveSymbol(this.checker, node)?.valueDeclaration;
    if (!declaration || !ts.isClassDeclaration(declaration.parent) || !isStaticMember(declaration)) return null;
    return { owner, declaration };
  }

  /** The id of a top-level function of the application `callee` names, or null. */
  helperOf(callee) {
    const symbol = resolveSymbol(this.checker, callee);
    if (!symbol || this.locals.has(symbol)) return null;
    const declarations = symbol.declarations ?? [];
    const fn = declarations.find((d) => ts.isFunctionDeclaration(d) && d.body);
    if (fn) {
      if (!ts.isSourceFile(fn.parent) || isFromPackage(fn)) return null;
      if (fn.asteriskToken) throw new Unsupported(callee, 'generator functions are not supported');
      if (!this.reads.has(fn)) this.reads.set(fn, callee);
      return helperId(fn);
    }
    const declaration = declarations[0];
    if (!declaration || isFromPackage(declaration) || !isModuleVariable(declaration) || !(declaration.parent.flags & ts.NodeFlags.Const)) return null;
    const init = declaration.initializer && unwrap(declaration.initializer);
    if (!init || !(ts.isArrowFunction(init) || ts.isFunctionExpression(init)) || !ts.isIdentifier(declaration.name)) return null;
    if (init.asteriskToken) throw new Unsupported(callee, 'generator functions are not supported');
    if (!this.reads.has(declaration)) this.reads.set(declaration, callee);
    return helperId(declaration);
  }

  /** A global of Node (`console`, `setTimeout`): declared by @types/node, or by the default library. */
  isNodeGlobal(symbol) {
    return (symbol?.declarations ?? []).some((declaration) => {
      const file = declaration.getSourceFile();
      return this.program.isSourceFileDefaultLibrary(file) || file.fileName.includes('/node_modules/@types/node/');
    });
  }

  /**
   * `the package <name>` for a declaration in a declaration file of a library (a
   * package's or a workspace library's `.d.ts`, not the default library or
   * `@types/node`), or null.
   */
  libraryOf(declaration) {
    const file = declaration?.getSourceFile();
    if (!file?.isDeclarationFile || this.program.isSourceFileDefaultLibrary(file)) return null;
    const owner = declaringPackage(file.fileName);
    // Type packages, Nest itself, the packages nest-ultrafast supports parts of (their
    // other calls keep the subset's messages) and Prisma's generated clients are not
    // named as a library the build does not read.
    if (!owner || /^(@types\/|@nestjs\/|@prisma\/|prisma-client|\.prisma)/.test(owner) || LIBRARY_EXCLUDED.has(owner)) return null;
    return `the package ${owner}`;
  }

  /** Declared by the TypeScript default library (`NaN`, `String`, `JSON`, ...). */
  isGlobal(symbol) {
    const declaration = symbol?.declarations?.[0];
    return Boolean(declaration && this.program.isSourceFileDefaultLibrary(declaration.getSourceFile()));
  }

  /** Whether `expression` reads, at its base, a name a failed statement declared. */
  readsPoisoned(expression) {
    let base = unwrap(expression);
    while (ts.isPropertyAccessExpression(base) || ts.isElementAccessExpression(base) || ts.isCallExpression(base)) base = unwrap(base.expression);
    return ts.isIdentifier(base) && this.locals.get(resolveSymbol(this.checker, base))?.kind === 'poisoned';
  }

  member(node) {
    if (node.questionDotToken && !this.chainLinks.has(node)) throw new Unsupported(node, 'optional chaining is not supported here', SUBSET_HELP);
    if (ts.isIdentifier(node.name) && node.name.text === 'argv' && ts.isIdentifier(unwrap(node.expression)) && unwrap(node.expression).text === 'process' && this.isNodeGlobal(resolveSymbol(this.checker, unwrap(node.expression)))) {
      throw new Unsupported(node, '`process.argv` is not supported: the binary is started with its own command line, not `node dist/main.js ...`, so a dispatch on the arguments would see other values', undefined, Code.BOOTSTRAP);
    }
    if (!ts.isIdentifier(node.name)) throw new Unsupported(node.name, 'private names are not supported');
    if (this.isProcessEnv(node.expression)) return this.processEnv(node.name, node.name.text);
    if (this.isProcessEnv(node)) throw new Unsupported(node, PROCESS_ENV_USE, SUBSET_HELP);
    const socket = gatewayMember(this.gatewayContext(), node);
    if (socket?.problem) throw new Unsupported(socket.node, socket.problem, socket.help);
    if (socket) return socket.ir;
    // `Math.PI`, `Number.MAX_SAFE_INTEGER`: constants of the standard library.
    const constant = constantOf(this.checker, this.program, node);
    if (typeof constant === 'string') return this.string(node, constant);
    if (constant !== undefined) return { kind: 'number', value: String(constant) };
    const enumValue = this.enumMember(node);
    if (enumValue) return enumValue;
    const statik = this.staticMember(node);
    if (statik) {
      if (ts.isPropertyDeclaration(statik.declaration)) return this.scopeRead(node, statik.declaration);
      throw new Unsupported(node, ts.isMethodDeclaration(statik.declaration) ? `\`${node.getText()}\` is a static method: it can only be called here` : 'static accessors are not supported yet', CLASS_HELP);
    }
    if (isThis(node.expression)) {
      if (this.entity) return { kind: 'member', object: { kind: 'this' }, property: this.propertyName(node.name, node.name.text) };
      return this.thisMember(node, node.name.text);
    }
    // `this.gateway.server` of an injected gateway.
    const provider = unwrap(node.expression);
    if (ts.isPropertyAccessExpression(provider) && isThis(provider.expression) && this.owner?.deps.has(provider.name.text) && usesGateways(this.program) && readsServerField(this.checker, node)) {
      const target = this.owner.deps.get(provider.name.text);
      return { kind: 'methodCall', receiver: { kind: 'dependency', name: provider.name.text }, class: target ? this.owner.idOf(target) : null, method: serverReader(node.name.text), args: [] };
    }
    const field = this.providerField(node);
    if (field) return { ...field.call, method: field.owner.fieldReader(field.target, node.name.text), args: [] };
    // `job.isActive` of cron's `CronJob`: a getter of a registered package's object.
    const getter = packagePropertyOf(this.checker, node);
    if (getter?.problem) throw new Unsupported(node.name, getter.problem, getter.help, Code.PACKAGE);
    if (getter) return { kind: 'package', function: getter.function, args: [this.expression(node.expression), { kind: 'string', value: node.name.text }] };
    const special = this.specialMember(node, node.expression, node.name.text);
    if (special) return special;
    this.notOfApplication(node, node.expression, node.name.text);
    return this.memberRead(this.expression(node.expression), node.name, node.name.text);
  }

  /**
   * `this.service.field`, a field of an injected provider's class: `{ owner, target, call }`,
   * the class and the call of a method that reads or writes it, which that class gets; or
   * null. A dependency or a logger of that class is none.
   */
  providerField(node) {
    const provider = unwrap(node.expression);
    if (!ts.isPropertyAccessExpression(provider) || !isThis(provider.expression) || !this.owner?.fieldReader) return null;
    const target = this.owner.deps.get(provider.name.text);
    const field = target && this.checker.getTypeAtLocation(provider).getProperty(node.name.text)?.valueDeclaration;
    if (!field || !ts.isPropertyDeclaration(field) || !ts.isClassDeclaration(field.parent) || isFromPackage(field.parent)) return null;
    if (ts.getDecorators(field)?.length || (field.initializer && newNestLogger(this.checker, field.initializer))) return null;
    return { owner: this.owner, target, call: { kind: 'methodCall', receiver: { kind: 'dependency', name: provider.name.text }, class: this.owner.idOf(target) } };
  }

  /** Refuses a property of Nest's application (or a context) that is not called there. */
  notOfApplication(node, object, name) {
    if (!bootRegistry || !isNestApplication(this.checker, unwrap(object))) return;
    throw new Unsupported(node, `${name ? `\`${name}\`` : 'a property'} of the application is supported only as a method called there (\`app.${name ?? 'method'}()\`)`, undefined, Code.BOOTSTRAP);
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
   * `request.user`, `context.getClass().name`: property reads on the
   * values of guards and interceptors. Null for any other object.
   */
  specialMember(node, objectNode, property) {
    const object = unwrap(objectNode);
    const local = this.localOf(object);
    if (local?.kind === 'caught') return this.caughtRead(node, object, local, property, false);
    if (local?.kind === 'request' || this.isGetRequest(object)) {
      const request = local ? { kind: 'local', name: local.name } : this.expression(object);
      return this.requestMember(node, request, property);
    }
    // `response.statusCode` of `context.switchToHttp().getResponse()`
    const responseOf = local?.kind === 'contextResponse' ? local.context : this.getResponseContext(object);
    if (responseOf) {
      if (property !== 'statusCode') {
        throw new Unsupported(node, `only \`${local ? object.text : 'getResponse()'}.statusCode\` of the response can be read here`, ENHANCER_HELP);
      }
      this.useLocal(object, responseOf.symbol);
      return { kind: 'contextStatus', context: responseOf.name };
    }
    if (property === 'name' && ts.isCallExpression(object)) {
      const target = this.contextTarget(object);
      if (target) return { kind: 'contextName', context: target.context, target: target.target };
    }
    return null;
  }

  requestMember(node, request, property, write = false) {
    if (property.startsWith('\0') || property === '__proto__') throw new Unsupported(node, 'this request property is not supported');
    if (onFastify()) {
      const problem = INHERITED_NAMES.has(property) ? `\`request.${property}\` is not supported yet` : fastifyRequestProblem(property, write);
      if (problem) throw new Unsupported(node, problem, FASTIFY_REQUEST_HELP);
      return { kind: 'member', object: request, property };
    }
    if (EXPRESS_REQUEST_NAMES.has(property) || INHERITED_NAMES.has(property)) {
      if (write || !MODELED_REQUEST_NAMES.has(property)) {
        throw new Unsupported(
          node,
          write ? `assigning \`request.${property}\` is not supported` : `\`request.${property}\` is not supported yet`,
          REQUEST_HELP,
        );
      }
      if (property === 'query') return { kind: 'requestQuery', object: request };
      if (property === 'path') return { kind: 'requestPath', object: request };
    }
    return { kind: 'member', object: request, property };
  }

  /** `request.get(name)` / `request.header(name)` (Express): `request.headers[name]`. */
  requestCall(node, callee) {
    if (!ts.isPropertyAccessExpression(callee) || !ts.isIdentifier(callee.name)) return null;
    const object = unwrap(callee.expression);
    const local = this.localOf(object);
    if (local?.kind !== 'request' && !this.isGetRequest(object)) return null;
    const name = callee.name.text;
    if (name !== 'get' && name !== 'header') return null;
    if (onFastify()) throw new Unsupported(node, `\`request.${name}()\` is Express's: Fastify's request has no such method (read \`request.headers\`)`, FASTIFY_REQUEST_HELP);
    const key = node.arguments.length === 1 ? stringLiteral(unwrap(node.arguments[0])) : null;
    if (!key) {
      throw new Unsupported(node, `\`request.${name}()\` takes a header name as a string literal here`, REQUEST_HELP);
    }
    const lower = key.toLowerCase();
    if (INHERITED_NAMES.has(lower) || lower === '__proto__' || lower.startsWith('\0')) {
      throw new Unsupported(node.arguments[0], `\`${key}\` is inherited from a JavaScript prototype; reading it is not supported`, REQUEST_HELP);
    }
    const request = local ? { kind: 'local', name: this.useLocal(object, resolveSymbol(this.checker, object)).name } : this.expression(object);
    const headers = { kind: 'member', object: request, property: 'headers' };
    const read = (property) => ({ kind: 'member', object: headers, property });
    // `this.headers.referrer || this.headers.referer`
    if (lower === 'referer' || lower === 'referrer') return { kind: 'logical', op: '||', left: read('referrer'), right: read('referer') };
    return read(lower);
  }

  /** The `@Res()` local that `node`, a call of its methods (`res.status(201).json()`), starts from. */
  responseRoot(node) {
    let current = unwrap(node);
    while (ts.isCallExpression(current)) {
      const callee = unwrap(current.expression);
      if (!ts.isPropertyAccessExpression(callee)) return null;
      current = unwrap(callee.expression);
    }
    const local = this.localOf(current);
    return local?.kind === 'response' ? { node: current, local } : null;
  }

  /**
   * A call of `@Res()`'s methods, possibly chained (`res.status(201).json(value)`), as a
   * statement or (without `passthrough`) a returned value: IR `responseCall`.
   */
  responseCall(node, root) {
    const name = root.node.text;
    if (!this.responseStatements.has(node)) {
      throw new Unsupported(node, `the methods of \`${name}\` can only be called as a statement here (\`${name}.status(201).json(value);\`${this.fn.response === 'owned' ? `, or \`return ${name}.json(value);\`` : ''})`, RESPONSE_HELP);
    }
    return this.responseMethod(node, root, true);
  }

  responseMethod(node, root, outermost) {
    const name = root.node.text;
    if (node.questionDotToken) throw new Unsupported(node, 'optional calls are not supported', RESPONSE_HELP);
    const callee = unwrap(node.expression);
    if (callee.questionDotToken || !ts.isIdentifier(callee.name)) throw new Unsupported(callee, 'optional calls are not supported', RESPONSE_HELP);
    const receiver = unwrap(callee.expression);
    const object = ts.isCallExpression(receiver)
      ? this.responseMethod(receiver, root, false)
      : { kind: 'local', name: this.useLocal(receiver, resolveSymbol(this.checker, receiver)).name };
    const method = callee.name.text;
    const args = node.arguments;
    const fail = (at, message) => {
      throw new Unsupported(at, message, RESPONSE_HELP);
    };
    const arity = (min, max) => {
      if (args.length < min || args.length > max) {
        fail(node, `\`${name}.${method}()\` takes ${min === max ? min : `${min} to ${max}`} argument${max === 1 ? '' : 's'} here`);
      }
    };
    const call = (call, values = []) => ({ kind: 'responseCall', object, call, args: values });
    const sending = ['json', 'send', 'end', 'redirect', 'sendStatus'];
    if (sending.includes(method)) {
      if (this.fn.response === 'passthrough') {
        fail(node, `\`${name}.${method}()\` sends the response, which \`@Res({ passthrough: true })\` leaves to Nest: return the value instead`);
      }
      if (!outermost) fail(node, `\`${name}.${method}()\` sends the response: nothing can be chained after it`);
    }
    const packages = expressPackages(node.getSourceFile().fileName);
    const statusLiteral = (arg) => {
      const value = numberValue(arg);
      if (value === null || !Number.isInteger(value) || value < 100 || value > 999) {
        fail(arg, 'the status must be an integer literal between 100 and 999 here');
      }
      return value;
    };
    switch (method) {
      case 'status':
        arity(1, 1);
        return call({ method: 'status' }, [this.expression(args[0])]);
      case 'setHeader':
      case 'set':
      case 'header': {
        arity(2, 2);
        const header = stringLiteral(unwrap(args[0]));
        if (header === null) fail(args[0], `the header name of \`${name}.${method}()\` must be a string literal here`);
        if (!/^[!#$%&'*+.^_\`|~0-9A-Za-z-]+$/.test(header)) fail(args[0], `\`${header}\` is not a valid header name`);
        if (['content-length', 'transfer-encoding'].includes(header.toLowerCase())) {
          fail(args[0], `setting \`${header}\` is not supported: it changes how the body is framed`);
        }
        const type = this.checker.getTypeAtLocation(args[1]);
        const scalar = (t) => Boolean(t.flags & (ts.TypeFlags.StringLike | ts.TypeFlags.NumberLike));
        if (!(type.isUnion() ? type.types.every(scalar) : scalar(type))) {
          fail(args[1], 'header values must be strings or numbers here');
        }
        if (header.toLowerCase() === 'content-type') {
          const value = literalScalar(args[1]);
          if (value === null) fail(args[1], `\`Content-Type\` must be set to a string literal here`);
          // `res.set()` passes it through `mime.contentType()`; `setHeader()` does not.
          return call({ method: 'contentType', value: method === 'setHeader' ? String(value) : String(packages.mime.contentType(String(value))) });
        }
        return call({ method: 'setHeader', name: header }, [this.expression(args[1])]);
      }
      case 'type':
      case 'contentType': {
        arity(1, 1);
        const type = stringLiteral(unwrap(args[0]));
        if (type === null) fail(args[0], `\`${name}.${method}()\` takes a string literal here`);
        const ct = type.indexOf('/') === -1 ? packages.mime.contentType(type) || 'application/octet-stream' : type;
        return call({ method: 'contentType', value: String(packages.mime.contentType(ct)) });
      }
      case 'cookie':
      case 'clearCookie': {
        arity(method === 'cookie' ? 2 : 1, method === 'cookie' ? 3 : 2);
        const cookie = stringLiteral(unwrap(args[0]));
        if (cookie === null || !/^[!#$%&'*+\-.^_\`|~0-9A-Za-z]+$/.test(cookie)) fail(args[0], 'the cookie name must be a valid string literal here');
        const optionsNode = args[method === 'cookie' ? 2 : 1];
        const options = optionsNode ? cookieOptions(optionsNode, fail) : {};
        if (options.signed) fail(optionsNode, 'signed cookies need `cookie-parser`\'s secret, which is not supported yet');
        if (method === 'clearCookie') {
          const opts = { path: '/', ...options, expires: true };
          delete opts.maxAge;
          const line = `${cookie}=${cookieAttributes(opts, optionsNode, fail).before}; Expires=Thu, 01 Jan 1970 00:00:00 GMT${cookieAttributes(opts, optionsNode, fail).after}`;
          return call({ method: 'appendCookie', line });
        }
        const opts = { ...options };
        let ms = null;
        if (opts.maxAge != null) {
          ms = opts.maxAge;
          if (!Number.isFinite(Math.floor(ms / 1000))) fail(optionsNode, '`maxAge` must be a finite number here');
        }
        if (opts.path == null) opts.path = '/';
        const { before, after } = cookieAttributes(opts, optionsNode, fail);
        return call({ method: 'cookie', name: cookie, ms, before, after }, [this.expression(args[1])]);
      }
      case 'json':
        arity(0, 1);
        return call({ method: 'json' }, [args[0] ? this.expression(args[0]) : { kind: 'undefined' }]);
      case 'send': {
        arity(0, 1);
        if (args[0]) {
          const text = this.checker.typeToString(this.checker.getTypeAtLocation(args[0]));
          // A `Buffer` (the only binary value the runtime makes; a `Uint8Array` type may
          // hold one) is sent as bytes; other binary views are not supported.
          if (/Int\d+Array|Uint(16|32)Array|Float\d+Array|Uint8ClampedArray|BigU?Int64Array|DataView|ArrayBuffer/.test(text.replace(/\b(Uint8Array|Buffer)(<[^<>]*>)?/g, ''))) {
            fail(args[0], `\`${name}.send()\` of binary data other than a \`Buffer\` is not supported yet`);
          }
        }
        return call({ method: 'send', arg: args.length === 1 }, args.map((arg) => this.expression(arg)));
      }
      case 'end': {
        arity(0, 1);
        if (args[0] && !(this.checker.getTypeAtLocation(args[0]).flags & ts.TypeFlags.StringLike)) {
          fail(args[0], `\`${name}.end()\` takes a string here`);
        }
        return call({ method: 'end', arg: args.length === 1 }, args.map((arg) => this.expression(arg)));
      }
      case 'redirect': {
        arity(1, 2);
        const status = args.length === 2 ? statusLiteral(args[0]) : 302;
        const url = args[args.length - 1];
        if (!(this.checker.getTypeAtLocation(url).flags & ts.TypeFlags.StringLike)) fail(url, 'the redirect URL must be a string here');
        return call({ method: 'redirect', status, text: String(packages.statuses.message[status]) }, [this.expression(url)]);
      }
      case 'sendStatus': {
        arity(1, 1);
        const status = statusLiteral(args[0]);
        return call({ method: 'sendStatus', status, text: packages.statuses.message[status] || String(status) });
      }
      default:
        return fail(callee.name, `\`${name}.${method}()\` is not supported yet`);
    }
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
    return isObservableType(this.checker.getTypeAtLocation(node));
  }

  /**
   * `context.getType()`, or `getClient()`, `getData()` or `getPattern()` of
   * `context.switchToWs()` (or of a `const` of it) (M24): `{ context, part }`, or null.
   */
  contextMessage(node) {
    node = unwrap(node);
    if (!ts.isCallExpression(node) || node.arguments.length > 0) return null;
    const callee = unwrap(node.expression);
    if (!ts.isPropertyAccessExpression(callee)) return null;
    if (callee.name.text === 'getType') {
      const local = this.localOf(callee.expression);
      return local?.kind === 'context' ? { context: local.name, part: 'type' } : null;
    }
    const part = { getClient: 'client', getData: 'data', getPattern: 'pattern' }[callee.name.text];
    const context = part && this.messageHost(callee.expression);
    return context ? { context, part } : null;
  }

  /** `context.getArgs()`, or `context.getArgByIndex(index)`: `{ context, index }`, or null. */
  contextArgs(node) {
    node = unwrap(node);
    const callee = ts.isCallExpression(node) ? unwrap(node.expression) : null;
    if (!callee || !ts.isPropertyAccessExpression(callee)) return null;
    const local = this.localOf(callee.expression);
    if (local?.kind !== 'context') return null;
    const [index] = node.arguments;
    if (callee.name.text === 'getArgs' && !index) return { context: local.name };
    if (callee.name.text !== 'getArgByIndex' || !index || !(this.checker.getTypeAtLocation(index).flags & ts.TypeFlags.NumberLike)) return null;
    return { context: local.name, index };
  }

  /** Which argument `context.getArgByIndex(2)` or `context.getArgs()[2]` is, or null. */
  contextArgAt(node) {
    node = unwrap(node);
    const all = ts.isElementAccessExpression(node) ? this.contextArgs(node.expression) : null;
    const index = all && !all.index ? node.argumentExpression : this.contextArgs(node)?.index;
    return index && ts.isNumericLiteral(unwrap(index)) ? Number(unwrap(index).text) : null;
  }

  /** What `name` is when it is argument `index` of a message: its client, or its acknowledgement. */
  nameArgument(name, index) {
    if (!name || !ts.isIdentifier(name)) return;
    if (index === 0) this.clients.add(resolveSymbol(this.checker, name));
    if (index === 2 && this.gatewayContext().io) this.acks.add(resolveSymbol(this.checker, name));
  }

  /** The `ExecutionContext` local behind `context.switchToWs()` or a `const` of it, or null. */
  messageHost(node) {
    node = unwrap(node);
    const local = this.localOf(node);
    if (local) return local.kind === 'messageHost' ? local.context : null;
    if (!ts.isCallExpression(node) || node.arguments.length > 0) return null;
    const callee = unwrap(node.expression);
    if (!ts.isPropertyAccessExpression(callee) || callee.name.text !== 'switchToWs') return null;
    const context = this.localOf(callee.expression);
    return context?.kind === 'context' ? context.name : null;
  }

  /** What gateways.mjs asks of the compiler. */
  gatewayContext() {
    return {
      checker: this.checker,
      clients: this.clients,
      servers: this.servers,
      acks: this.acks,
      admits: this.admits,
      requests: this.requests,
      restRequests: this.restRequests,
      gateways: usesGateways(this.program),
      io: usesGateways(this.program) && !runsOnWs(this.program),
      functionValue: (node, options) => this.functionValue(node, options),
      listener: (node, kinds, what) => this.listener(node, kinds, what),
      symbolOf: (node) => resolveSymbol(this.checker, node),
      expression: (node) => this.expression(node),
      spread: (element, call) => this.spreadItem(element, call),
    };
  }

  /** Refuses `node` where its text would be an object of `ws` or socket.io (`what`: the use). */
  notGatewayObject(node, what, options) {
    const object = gatewayObjectName(this.gatewayContext(), node, options);
    if (object) throw new Unsupported(node, `${what} ${object} is not supported: its internal fields are not reproduced`, SUBSET_HELP);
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
    if (node.questionDotToken && !this.chainLinks.has(node)) throw new Unsupported(node, 'optional chaining is not supported here', SUBSET_HELP);
    if (this.isProcessEnv(node.expression)) {
      const key = unwrap(node.argumentExpression);
      if (!ts.isStringLiteral(key) && !ts.isNoSubstitutionTemplateLiteral(key)) throw new Unsupported(node, PROCESS_ENV_USE, SUBSET_HELP);
      return this.processEnv(key, key.text);
    }
    if (isThis(node.expression) && !this.entity) throw new Unsupported(node, THIS_USE, THIS_HELP);
    const enumValue = this.enumMember(node);
    if (enumValue) return enumValue;
    const index = this.arrayIndex(node);
    if (index) return index;
    if (!this.isConstantKey(node.argumentExpression) && isClientData(this.gatewayContext(), node.expression)) {
      return { kind: 'package', function: 'gateway.data', args: [this.expression(node.expression), this.expression(node.argumentExpression)] };
    }
    const property = this.constantKey(node.argumentExpression);
    const special = this.specialMember(node, node.expression, property);
    if (special) return special;
    this.notOfApplication(node, node.expression, property);
    return this.memberRead(this.expression(node.expression), node.argumentExpression, property);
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
    this.readsEnv = true;
    return { kind: 'call', callee: 'process.env', args: [this.string(node, name)] };
  }

  /**
   * `array[index]` read with an index that is not a literal: an array or a tuple (its
   * type) and a number (its type). Its value is the element or `undefined` for any number
   * (no numeric key is a property of `Array.prototype`). Null for another read.
   */
  arrayIndex(node) {
    const key = unwrap(node.argumentExpression);
    if (ts.isStringLiteral(key) || ts.isNoSubstitutionTemplateLiteral(key) || ts.isNumericLiteral(key)) return null;
    if (this.localOf(key)?.kind === 'data') return null;
    const objectType = this.checker.getTypeAtLocation(node.expression);
    const keyType = this.checker.getTypeAtLocation(key);
    if (!(this.checker.isArrayType(objectType) || this.checker.isTupleType(objectType))) return null;
    if (!(keyType.flags & ts.TypeFlags.NumberLike)) return null;
    return { kind: 'index', object: this.expression(node.expression), index: this.expression(key) };
  }

  isConstantKey(node) {
    const key = unwrap(node);
    return ts.isStringLiteralLike(key) || ts.isNumericLiteral(key) || this.localOf(key)?.kind === 'data';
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
    // `get name() { ... }`: called on each read.
    if (owner.getters?.has(name) && this.overridden.has(name)) {
      throw new Unsupported(node, `\`this.${name}\` is overridden by a subclass: read from a base class's constructor, it would run before the subclass's constructor`, CLASS_HELP);
    }
    if (owner.getters?.has(name)) return { kind: 'methodCall', receiver: { kind: 'this' }, class: owner.id, method: name, args: [] };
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

  /**
   * A read of `object.name`: a plain `member`, or a `checkedMember` when `name` is a
   * property of a built-in prototype other than `Object.prototype` (`payload.sub`,
   * `String.prototype.sub`), which only the value at run time decides. A name of
   * `Object.prototype` (`toString`, `constructor`) is rejected: every object has it.
   */
  memberRead(object, node, name) {
    if (OBJECT_NAMES.has(name) || name === '__proto__' || !INHERITED_NAMES.has(name)) {
      return { kind: 'member', object, property: this.propertyName(node, name) };
    }
    const prototypes = PROTOTYPES.filter(([, prototype]) => Object.hasOwn(prototype, name)).map(([kind]) => kind);
    return { kind: 'checkedMember', object, property: name, prototypes };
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
      if (local.kind !== 'value') throw new Unsupported(node, `assigning \`${node.text}\` is not supported here`, SUBSET_HELP);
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
        if (this.owner?.getters?.has(name)) {
          throw new Unsupported(node, `\`this.${name}\` has a getter and no setter: assigning it throws a \`TypeError\` in a class`, CLASS_HELP);
        }
        if (!this.owner?.fields.has(name)) this.thisMember(node, name);
        return { kind: 'field', name };
      }
      const statik = this.staticMember(node);
      if (statik) {
        if (!ts.isPropertyDeclaration(statik.declaration)) throw new Unsupported(node, 'only static fields can be assigned', CLASS_HELP);
        if (statik.owner !== statik.declaration.parent) {
          throw new Unsupported(node, `\`${node.getText()}\` assigns a static field through a subclass, which gives the subclass its own property: assign it on \`${statik.declaration.parent.name?.text}\``, CLASS_HELP);
        }
        return this.scopeRead(node, statik.declaration);
      }
      const socket = gatewaySetter(this.gatewayContext(), node);
      if (socket) throw new Unsupported(socket.node, socket.problem, socket.help);
      const local = this.localOf(node.expression);
      if (local?.kind === 'request') return this.requestMember(node, { kind: 'local', name: local.name }, node.name.text, true);
      return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(node.name, node.name.text) };
    }
    if (ts.isElementAccessExpression(node) && !node.questionDotToken && (this.entity || !isThis(node.expression))) {
      // `array[i] = value`: an array (its type) and a number index (its type).
      const index = this.arrayIndex(node);
      if (index) return { ...index, kind: 'index' };
      const property = this.constantKey(node.argumentExpression);
      const local = this.localOf(node.expression);
      if (local?.kind === 'request') return this.requestMember(node, { kind: 'local', name: local.name }, property, true);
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
        const value = this.locals.has(symbol) ? { kind: 'local', name: this.locals.get(symbol).name } : this.identifier(property.name, symbol && symbol.flags & ts.SymbolFlags.Alias ? this.checker.getAliasedSymbol(symbol) : symbol);
        properties.push({ kind: 'property', key: this.objectKey(property.name, property.name.text), value });
      } else if (ts.isPropertyAssignment(property)) {
        const name = property.name;
        let key;
        if (ts.isIdentifier(name) || ts.isStringLiteral(name) || ts.isNoSubstitutionTemplateLiteral(name)) key = name.text;
        else if (ts.isNumericLiteral(name)) key = String(Number(name.text));
        else throw new Unsupported(name, 'computed and private property names are not supported yet');
        properties.push({ kind: 'property', key: this.objectKey(name, key), value: this.expression(property.initializer) });
      } else if (ts.isSpreadAssignment(property)) {
        this.notGatewayObject(property.expression, 'copying');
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
    if (node.questionDotToken && !this.chainLinks.has(node)) throw new Unsupported(node, 'optional calls are not supported');
    for (const arg of node.arguments) {
      if (ts.isSpreadElement(arg) && !takesSpread(this.gatewayContext(), node)) throw new Unsupported(arg, 'spread arguments are not supported yet');
    }
    if (this.nextLocalOf(node)) {
      throw new Unsupported(node, '`next()` of a middleware is supported as a statement here (`next();`, `next(err);`, `return next();`)', MIDDLEWARE_HELP);
    }
    // `NestFactory.create()` and the methods of the application (bootstrap code).
    if (this.recovered && this.readsPoisoned(node.expression)) throw POISONED;
    const booted = this.bootCall(node);
    if (booted) return booted;
    // `SwaggerModule.setup()` and what it takes (computed when the application is built).
    const swagger = bootRegistry?.swaggerCall?.(this, node);
    if (swagger) return swagger;
    const refused = startupRefusal(this.checker, this.program, node);
    if (refused) throw new Unsupported(refused.at, refused.message, undefined, Code.BOOTSTRAP);
    // A call a package reads as a value of its own (typeorm's `join(__dirname, glob)` in `migrations`).
    const packaged = packageValueOf(this.checker, node, this.program);
    if (packaged?.problem) throw new Unsupported(node, packaged.problem, undefined, Code.PACKAGE);
    if (packaged) return packaged;
    const callee = unwrap(node.expression);
    const joined = joinedThen(this.gatewayContext(), node);
    if (joined?.problem) throw new Unsupported(joined.node, joined.problem, joined.help);
    // `client.send(...)` of a gateway's client.
    const socket = gatewayCall(this.gatewayContext(), node, callee);
    if (socket?.problem) throw new Unsupported(socket.node, socket.problem, socket.help);
    if (socket) return socket.ir;
    // A call a package recognizes by its receiver (Prisma's `this.prisma.user.findMany()`).
    const member = packageMemberCall({ checker: this.checker, expression: (n) => this.expression(n), functionValue: (n, options) => this.functionValue(n, options) }, node, callee);
    if (member?.problem) throw new Unsupported(member.node ?? node, member.problem, member.help, Code.PACKAGE);
    if (member) return member.ir;
    // `CronJob.from({ ... })`: a static method of a registered package's class.
    const packageStatic = ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.name) ? packageStaticOf(this.checker, callee) : undefined;
    if (packageStatic?.problem) throw new Unsupported(callee.name, packageStatic.problem, packageStatic.help, Code.PACKAGE);
    if (packageStatic) return packageStatic.read(this.packageContext(packageStatic), node);
    const response = this.responseRoot(node);
    if (response) return this.responseCall(node, response);
    const requestCall = this.requestCall(node, callee);
    if (requestCall) return requestCall;
    const special = this.enhancerCall(node, callee);
    if (special) return special;
    // `toDto(x)`: a top-level function of the application; `Cls.create(x)`: a static method.
    const helper = ts.isIdentifier(callee) ? this.helperOf(callee) : null;
    if (helper) return { kind: 'functionCall', function: helper, args: node.arguments.map((arg) => this.expression(arg)) };
    const statik = ts.isPropertyAccessExpression(callee) ? this.staticMember(callee) : null;
    if (statik && ts.isMethodDeclaration(statik.declaration) && statik.declaration.body) {
      if (statik.declaration.asteriskToken) throw new Unsupported(callee, 'generator functions are not supported');
      if (!this.reads.has(statik.declaration)) this.reads.set(statik.declaration, callee);
      return { kind: 'functionCall', function: helperId(statik.declaration), args: node.arguments.map((arg) => this.expression(arg)) };
    }
    if (ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.name) && (!callee.questionDotToken || this.chainLinks.has(callee))) {
      const name = callee.name.text;
      const receiver = unwrap(callee.expression);
      // `e.getStatus()` of a caught HttpException
      const caught = ts.isIdentifier(receiver) ? this.localOf(receiver) : null;
      if (caught?.kind === 'caught') return this.caughtRead(node, receiver, caught, name, true);
      // `super.method(...)`: the base class's method, with this instance.
      if (receiver.kind === ts.SyntaxKind.SuperKeyword) return this.superCall(node, callee);
      // `this.method(...)`
      if (isThis(receiver) && this.owner?.methods.has(name)) {
        if (this.overridden.has(name)) {
          throw new Unsupported(node, `\`this.${name}()\` is overridden by a subclass: called from a base class's constructor, it would run before the subclass's constructor`, CLASS_HELP);
        }
        return this.methodCall(node, { kind: 'this' }, this.owner.declaration, this.owner.methods.get(name));
      }
      // `this.logger.log(...)` of a field `logger = new Logger(...)`
      if (ts.isPropertyAccessExpression(receiver) && isThis(receiver.expression) && ts.isIdentifier(receiver.name) && this.owner?.loggers?.has(receiver.name.text)) {
        return this.logCall(node, name, this.owner.loggers.get(receiver.name.text));
      }
      // `Logger.log(...)`
      if (isNestLogger(this.checker, receiver)) return this.logCall(node, name, null);
      // `logger.log(...)` of `const logger = new Logger(context)`, local or module-level
      const created = ts.isIdentifier(receiver) ? this.loggerConst(receiver) : null;
      if (created) return this.logCall(node, name, this.newLogger(created));
      // `this.dependency.method(...)`, or `dependency.method(...)` of a constructor's parameter
      const parameter = ts.isIdentifier(receiver) ? this.localOf(receiver) : null;
      // `config.get('X')` in `useFactory: (config: ConfigService) => ...`
      if (parameter?.kind === 'injected') return this.injectedCall(node, callee, receiver, parameter, name);
      // `app.get(ConfigService).get('X')` in the bootstrap's code: the same call without a `const`.
      const got = bootRegistry?.gotProvider(this, receiver);
      if (got) return this.injectedCall(node, callee, receiver, got, name);
      const dependency =
        parameter?.kind === 'dependency'
          ? parameter.name
          : ts.isPropertyAccessExpression(receiver) && isThis(receiver.expression) && ts.isIdentifier(receiver.name)
            ? receiver.name.text
            : null;
      if (dependency !== null) {
        if (this.owner?.deps.has(dependency)) {
          const target = this.owner.deps.get(dependency);
          const method = target && findMethod(target, name, this.checker);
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
        // A caught error is printed as `util.inspect` prints it, without V8's stack frames
        // (refused at run time where its text is not reproduced).
        const args = node.arguments.map((arg) => {
          const caught = this.caughtBinding(arg);
          if (!caught) this.printable(arg);
          return caught ? { kind: 'local', name: caught.name } : this.expression(arg);
        });
        return { kind: 'call', callee: `console.${name}`, args };
      }
      if (ts.isIdentifier(receiver) && receiver.text === 'Object' && this.isGlobal(resolveSymbol(this.checker, receiver))) {
        // (`Object.assign(client, { user })` sets properties of the application's own.)
        for (const arg of node.arguments.slice(name === 'assign' ? 1 : 0)) this.notGatewayObject(arg, 'listing the properties of');
      }
      // `Object.assign(target, ...sources)`
      if (ts.isIdentifier(receiver) && receiver.text === 'Object' && name === 'assign' && this.isGlobal(resolveSymbol(this.checker, receiver))) {
        if (node.arguments.length === 0) throw new Unsupported(node, '`Object.assign()` needs a target');
        return { kind: 'call', callee: 'Object.assign', args: node.arguments.map((arg) => this.expression(arg)) };
      }
      // `config.get('X')` of a factory parameter without a class type
      if (ts.isIdentifier(receiver) && this.factoryParams.has(resolveSymbol(this.checker, receiver))) {
        throw new Unsupported(
          callee,
          `\`${callee.getText()}()\` calls a method of a factory parameter whose type is not a class: give it the class of what \`inject\` gives it (\`(config: ConfigService) => ...\`)`,
          'a factory calls the methods of the class instances `inject` gives it through parameters typed with their class (`useFactory: (config: ConfigService) => ...`), and reads values (`useValue`/`useFactory` tokens) through other parameters',
          Code.MODULE_METADATA,
        );
      }
      if (['then', 'catch', 'finally'].includes(name) && isPromiseType(this.checker.getTypeAtLocation(receiver))) {
        throw new Unsupported(callee.name, `\`.${name}()\` is not supported: write \`await\` instead`, PROMISE_HELP);
      }
    }
    let name = null;
    if (ts.isIdentifier(callee) && ['parseInt', 'isNaN'].includes(callee.text) && this.isGlobal(resolveSymbol(this.checker, callee))) {
      return this.parseIntOrIsNaN(node, callee.text);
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
    if (ts.isIdentifier(callee) && callee.text === 'String' && node.arguments.length === 1 && this.isGlobal(resolveSymbol(this.checker, callee))) {
      const caught = this.caughtString(node.arguments[0]);
      if (caught) return caught;
    }
    if (ts.isIdentifier(callee) && ['String', 'Number'].includes(callee.text) && this.isGlobal(resolveSymbol(this.checker, callee))) {
      name = callee.text;
    } else if (
      ts.isPropertyAccessExpression(callee) &&
      ts.isIdentifier(callee.expression) &&
      callee.expression.text === 'JSON' &&
      callee.name.text === 'stringify' &&
      node.arguments.length <= 1 &&
      this.isGlobal(resolveSymbol(this.checker, callee.expression))
    ) {
      name = 'JSON.stringify';
    }
    if (name && name !== 'JSON.stringify' && node.arguments[0] && this.isTimeout(node.arguments[0])) this.notTimeout(node.arguments[0]);
    if (name === 'JSON.stringify' && node.arguments[0]) this.serializable(node.arguments[0], '`JSON.stringify()` of');
    if (!name) {
      // A method of an object a registered package hands out (typeorm's query builders).
      const method = ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.name) ? packageMethodOf(this.checker, callee) : undefined;
      if (method?.problem) throw new Unsupported(callee.name, method.problem, method.help, Code.PACKAGE);
      if (method) return this.packageMethodCall(node, callee, method);
      const builtin = this.builtinCall(node, callee);
      if (builtin) return builtin;
      // A function of a registered package (typeorm's `In([...])`).
      const packaged = packageFunctionOf(this.checker, callee);
      if (packaged?.problem) throw new Unsupported(node, packaged.problem, packaged.help, Code.PACKAGE);
      if (packaged) return { kind: 'package', function: packaged.function, args: node.arguments.map((arg) => this.expression(arg)) };
      const owner = this.libraryOf(this.checker.getResolvedSignature(node)?.getDeclaration());
      if (owner) throw new Unsupported(node, `\`${firstLineOf(callee)}()\` is code of ${owner}: calling it is not supported`, SUBSET_HELP, Code.PACKAGE);
      throw new Unsupported(node, 'this call is not supported yet', SUBSET_HELP);
    }
    if (node.arguments.length > 1) {
      throw new Unsupported(node, `only \`${name}(value)\` with one argument is supported`);
    }
    return { kind: 'call', callee: name, args: node.arguments.map((arg) => this.expression(arg)) };
  }

  /**
   * `object.method(args)` on an object of a registered package: the package call
   * `method.function` with the object, the method's name and the arguments (no
   * functions: subqueries and `Brackets` factories are not supported).
   */
  packageMethodCall(node, callee, method) {
    const name = callee.name.text;
    if (method.max !== undefined && node.arguments.length > method.max) {
      throw new Unsupported(node.arguments[method.max], `${method.max === 0 ? 'arguments' : `more than ${method.max} argument${method.max === 1 ? '' : 's'}`} of \`${name}()\` of \`${method.name}\` (${method.specifier}) ${method.max === 0 ? 'are' : 'are'} not supported yet`, method.help, Code.PACKAGE);
    }
    const args = node.arguments.map((arg) => {
      const value = unwrap(arg);
      if (ts.isArrowFunction(value) || ts.isFunctionExpression(value) || ts.isSpreadElement(value)) {
        throw new Unsupported(arg, `${ts.isSpreadElement(value) ? 'a spread argument' : 'a function argument (a subquery or `Brackets` factory)'} of \`${name}()\` is not supported yet`, SUBSET_HELP, Code.PACKAGE);
      }
      return method.argument?.({ checker: this.checker, program: this.program }, value) ?? this.expression(arg);
    });
    return { kind: 'package', function: method.function, args: [this.expression(callee.expression), { kind: 'string', value: name }, ...args] };
  }

  /** `parseInt(x)`, `parseInt(x, 10)` (also as `Number.parseInt`) and `isNaN(x)`. */
  parseIntOrIsNaN(node, name) {
    const args = [...node.arguments];
    if (name === 'parseInt' && args.length === 2) {
      const radix = unwrap(args[1]);
      if (!ts.isNumericLiteral(radix) || Number(radix.text) !== 10) {
        throw new Unsupported(args[1], '`parseInt()` is supported with no radix or the radix `10` here');
      }
    } else if (args.length > 1) {
      throw new Unsupported(node, `only \`${name}(value)\` with one argument is supported`);
    }
    return { kind: 'call', callee: name, args: args.map((arg) => this.expression(arg)) };
  }

  /** `client.nsp.adapter.rooms.get(room)` of a client without a type. */
  collectionMethod(receiver, callee) {
    const owner = receiver && this.isAny(receiver) ? gatewayCollection(this.gatewayContext(), receiver) : null;
    const id = `${owner}.prototype.${callee.name?.text}`;
    return owner && SUPPORTED.has(id) ? { id, method: true, owner, dynamic: true } : null;
  }

  /**
   * A call of a JavaScript built-in of the registry (frontend/lib/builtins.mjs), resolved
   * by the declaration of its callee: an IR `builtin`, a located refusal for one that is
   * not reproduced, or null for a call that is no built-in.
   */
  builtinCall(node, callee) {
    const receiver = ts.isPropertyAccessExpression(callee) ? unwrap(callee.expression) : null;
    const found = builtinOf(this.checker, this.program, node, receiver !== null && this.isAny(receiver)) ?? this.collectionMethod(receiver, callee);
    if (!found || (found.method && !receiver)) return null;
    if (found.id === 'Number.parseInt') return this.parseIntOrIsNaN(node, 'parseInt');
    const where = ts.isPropertyAccessExpression(callee) ? callee.name : callee;
    if (found.id === 'url.fileURLToPath') {
      if (node.arguments.length === 1 && isImportMetaUrl(node.arguments[0])) return modulePath(this.program, node, false);
      throw new Unsupported(where, '`fileURLToPath()` is supported of `import.meta.url` only yet', SUBSET_HELP);
    }
    if (REFUSED.has(found.id)) throw new Unsupported(where, `\`${found.id}()\` is not supported: ${REFUSED.get(found.id)}`, SUBSET_HELP);
    if (!SUPPORTED.has(found.id)) throw new Unsupported(where, `\`${found.id}()\` is not supported yet`, SUBSET_HELP);
    if (found.method && !found.dynamic) {
      const problem = receiverProblem(found, this.checker.getNonNullableType(this.checker.getTypeAtLocation(receiver)), this.program);
      if (problem) throw new Unsupported(where, problem, SUBSET_HELP);
    }
    if (found.id === 'String.prototype.replace' || found.id === 'String.prototype.replaceAll') {
      const replacement = node.arguments[1] && unwrap(node.arguments[1]);
      if (replacement && (ts.isArrowFunction(replacement) || ts.isFunctionExpression(replacement) || this.checker.getTypeAtLocation(replacement).getCallSignatures().length > 0)) {
        throw new Unsupported(replacement, `a replacement function of \`${found.id.split('.').at(-1)}()\` is not supported yet`, SUBSET_HELP);
      }
    }
    if (found.id === 'JSON.parse' && node.arguments.length > 1) {
      throw new Unsupported(node.arguments[1], 'a reviver of `JSON.parse()` is not supported yet', SUBSET_HELP);
    }
    // Node's built-ins: the forms nest-ultrafast reproduces.
    if (found.id === 'fs.readFileSync') this.readFileSyncArguments(node);
    if (found.path && isWin32Path(this.checker, receiver)) {
      throw new Unsupported(where, `\`path.win32.${found.id.slice('path.'.length)}()\` is not supported: only the POSIX functions of \`node:path\` are`, SUBSET_HELP);
    }
    const extra = { 'crypto.randomBytes': [1, 'a callback of `randomBytes()` is not supported yet: call it without one'], 'crypto.createHash': [1, 'options of `createHash()` are not supported yet'], 'crypto.createHmac': [2, 'options of `createHmac()` are not supported yet'] }[found.id];
    if (extra && node.arguments.length > extra[0]) throw new Unsupported(node.arguments[extra[0]], extra[1], SUBSET_HELP);
    const iterated = ['new Map', 'new Set', 'Array.from', 'Object.fromEntries'].includes(found.id) ? node.arguments?.[0] : undefined;
    if (iterated) this.checkIteratedArgument(iterated);
    if (TIMERS.has(found.id)) return this.timerCall(node, found.id, callee);
    if (found.id === 'JSON.stringify' && node.arguments[0]) this.serializable(node.arguments[0], '`JSON.stringify()` of');
    const call = { kind: 'builtin', id: found.id, args: [], callee: callee.getText(), prototypes: [] };
    if (found.method) {
      call.this = this.expression(callee.expression);
      call.prototypes = prototypesWith(callee.name.text);
    }
    const callback = CALLBACKS.get(found.id);
    (node.arguments ?? []).forEach((arg, index) => {
      if (callback?.index !== index) {
        call.args.push(this.expression(arg));
        return;
      }
      // A function argument: an arrow function (or a top-level function of the
      // application), which the built-in calls synchronously.
      const fn = unwrap(arg);
      const helper = this.callbackHelper(fn);
      if (helper) {
        call.callbacks = [this.forwardingArrow(helper, callback.maxParams)];
        return;
      }
      if (!ts.isArrowFunction(fn)) {
        // `sort()`'s comparator and `JSON.stringify()`'s replacer may be another value
        // (`undefined`, a replacer array), but not another function.
        if (callback.optional && !ts.isFunctionExpression(fn) && this.checker.getTypeAtLocation(fn).getCallSignatures().length === 0) {
          call.args.push(this.expression(arg));
          return;
        }
        throw new Unsupported(arg, `\`${found.id}()\` takes an arrow function here`, SUBSET_HELP);
      }
      call.callbacks = [this.arrow(fn, false, { maxParams: callback.maxParams })];
    });
    return call;
  }

  /**
   * `fs.readFileSync(path)` and `fs.readFileSync(path, encoding | { encoding })`: a path
   * typed `string` (a file descriptor moves its position; a Buffer or URL path is not
   * read yet) and an encoding name written in place (js/buffer.rs `encoding_ops`).
   */
  readFileSyncArguments(node) {
    const [file, options, ...rest] = node.arguments;
    const help = 'nest-ultrafast reads `fs.readFileSync(path)` (a Buffer) and `fs.readFileSync(path, encoding)` or `fs.readFileSync(path, { encoding })` (a string) with a string path and an encoding written as a string literal (`utf8`, `utf-8`, `latin1`, `ascii`, `base64`, `base64url`, `hex`, `utf16le`, `ucs2`)';
    if (!file || rest.length > 0 || node.arguments.some(ts.isSpreadElement)) throw new Unsupported(node, '`readFileSync()` takes a path and an encoding here', help);
    const type = this.checker.getTypeAtLocation(file);
    const parts = type.isUnion() ? type.types : [type];
    if (!parts.every((part) => part.flags & ts.TypeFlags.StringLike)) {
      throw new Unsupported(file, '`readFileSync()` of a path that is not typed `string` (a file descriptor, a Buffer or a URL) is not supported yet', help);
    }
    if (!options) return;
    const encodingOf = (value) => {
      value = unwrap(value);
      if (!ts.isStringLiteralLike(value) || !READ_ENCODINGS.has(value.text.toLowerCase())) throw new Unsupported(value, '`readFileSync()` takes an encoding written as a string literal here', help);
    };
    const written = unwrap(options);
    if (!ts.isObjectLiteralExpression(written)) return encodingOf(written);
    for (const property of written.properties) {
      if (!ts.isPropertyAssignment(property) || !(ts.isIdentifier(property.name) || ts.isStringLiteral(property.name)) || property.name.text !== 'encoding') {
        throw new Unsupported(property, '`readFileSync()` takes `{ encoding }` only here', help);
      }
      encodingOf(property.initializer);
    }
  }

  /**
   * `config.get('X')` on a factory parameter that holds what `inject` gives it: called
   * by name on whatever instance that is (the wiring check makes sure it is one), as
   * Node calls `config.get` on the instance Nest passes. A provider without a name
   * (`app.get(X)` itself) is the receiver's value.
   */
  injectedCall(node, callee, receiver, local, name) {
    const call = (target) => ({
      kind: 'methodCall',
      receiver: local.name === undefined ? { kind: 'value', object: this.expression(receiver), callee: callText(receiver) } : { kind: 'local', name: local.name },
      class: target,
      method: name,
      args: node.arguments.map((arg) => this.expression(arg)),
    });
    const { packageType } = local;
    if (packageType) {
      if (!packageType.methods.includes(name)) {
        throw new Unsupported(
          callee.name,
          `\`${name}()\` of \`${packageType.name}\` (${packageType.specifier}) is not supported yet`,
          `nest-ultrafast supports ${packageType.methods.map((m) => `\`${m}()\``).join(', ')} of \`${packageType.name}\``,
          Code.PACKAGE,
        );
      }
      return call(null);
    }
    if (local.target) {
      const method = findMethod(local.target, name, this.checker);
      // The class's own method: the translator checks it can be called by name.
      if (method) return call(local.classId);
    }
    const declared = this.checker.getTypeAtLocation(receiver).getProperty(name);
    if (declared && this.checker.getTypeOfSymbolAtLocation(declared, receiver).getCallSignatures().length > 0) return call(null);
    throw new Unsupported(callee.name, `\`${name}\` is not a method of \`${receiver.getText()}\` that can be called here`, THIS_HELP);
  }

  /**
   * The calls of guards, interceptors and the bootstrap: `getRequest()`,
   * `next.handle()`, `observable.pipe(...)`, `this.reflector.get(...)`, a local
   * function. Null for any other call.
   */
  enhancerCall(node, callee) {
    const getRequest = this.getRequestContext(node);
    if (getRequest) return { kind: 'contextRequest', context: getRequest };
    if (this.getResponseContext(node)) {
      throw new Unsupported(node, '`getResponse()` is supported as `const response = context.switchToHttp().getResponse()` read for `response.statusCode` here', ENHANCER_HELP);
    }
    const message = this.contextMessage(node);
    if (message) return { kind: 'contextMessage', ...message };
    const args = this.contextArgs(node);
    if (args) {
      const all = { kind: 'contextMessage', context: args.context, part: 'args' };
      return args.index ? { kind: 'index', object: all, index: this.expression(args.index) } : all;
    }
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

  /**
   * `context.switchToHttp().getResponse()` (no type argument): `{ name, symbol }` of the
   * `ExecutionContext` local, or null.
   */
  getResponseContext(node) {
    node = unwrap(node);
    if (!ts.isCallExpression(node) || node.arguments.length > 0 || (node.typeArguments?.length ?? 0) > 0) return null;
    const callee = unwrap(node.expression);
    if (!ts.isPropertyAccessExpression(callee) || callee.name.text !== 'getResponse') return null;
    const http = unwrap(callee.expression);
    if (!ts.isCallExpression(http) || http.arguments.length > 0) return null;
    const switchTo = unwrap(http.expression);
    if (!ts.isPropertyAccessExpression(switchTo) || switchTo.name.text !== 'switchToHttp') return null;
    const context = unwrap(switchTo.expression);
    const local = this.localOf(context);
    return local?.kind === 'context' ? { name: local.name, symbol: resolveSymbol(this.checker, context) } : null;
  }

  getRequestContext(node) {
    if (!this.isGetRequest(node)) return null;
    const switchTo = unwrap(unwrap(unwrap(unwrap(node).expression).expression).expression);
    return this.localOf(switchTo.expression).name;
  }

  /**
   * `interval(ms)`, `timer(ms)`, `of(...values)`, `from(value)` or `EMPTY` of RxJS, as
   * what an `@Sse()` handler returns (M20): its IR, or null for another expression.
   */
  rxSource(node) {
    node = unwrap(node);
    if (ts.isIdentifier(node)) {
      const exported = packageExport(this.checker, node, ['rxjs']);
      if (exported?.name !== 'EMPTY') return null;
      if (this.fn.streams && this.owner) this.owner.streams = true;
      return { kind: 'rxSource', source: 'empty', args: [] };
    }
    if (!ts.isCallExpression(node) || !ts.isIdentifier(node.expression)) return null;
    const exported = packageExport(this.checker, node.expression, ['rxjs']);
    if (!exported || !RX_SOURCES.has(exported.name)) return null;
    const args = node.arguments;
    const help = this.fn.sse ? SSE_HELP : STREAM_HELP;
    if (this.fn.streams && this.owner) this.owner.streams = true;
    const spread = args.find(ts.isSpreadElement);
    if (spread) throw new Unsupported(spread, `a spread argument of \`${exported.name}()\` is not supported yet`, help);
    if (exported.name === 'interval' || exported.name === 'timer') {
      // A scheduler, `timer(due, period)` or a `Date` due time: not supported.
      if (args.length > 1) throw new Unsupported(args[1], `\`${exported.name}()\` takes one number of milliseconds here`, help);
      if (args[0] && !(this.checker.getTypeAtLocation(args[0]).flags & (ts.TypeFlags.NumberLike | ts.TypeFlags.Any))) {
        throw new Unsupported(args[0], `\`${exported.name}()\` takes one number of milliseconds here`, help);
      }
    } else if (exported.name === 'from') {
      // (A second one is a scheduler.)
      if (args.length !== 1) throw new Unsupported(args[1] ?? node, '`from()` takes one value here', help);
      const type = this.checker.getTypeAtLocation(args[0]);
      const later = this.checker.getPropertiesOfType(type).some((property) => property.name.startsWith('__@asyncIterator'));
      if (later) throw new Unsupported(args[0], '`from()` of a stream or another async iterable is not supported yet', help);
      this.promiseOk = true;
      this.observableOk = true;
    }
    return { kind: 'rxSource', source: exported.name, args: args.map((arg) => this.expression(arg)) };
  }

  /**
   * `map(callback)` or `tap(callback)` of RxJS; for an `@Sse()` handler (M20), also
   * `filter(callback)` and `take(count)`.
   */
  rxOperator(arg) {
    const call = unwrap(arg);
    const exported = ts.isCallExpression(call) && ts.isIdentifier(call.expression) ? packageExport(this.checker, call.expression, ['rxjs']) : null;
    const help = this.fn.sse ? SSE_HELP : STREAM_HELP;
    if (this.fn.sse || this.fn.streams) {
      if (!exported || !['map', 'tap', 'filter', 'take'].includes(exported.name)) {
        throw new Unsupported(arg, `only the RxJS operators \`map(callback)\`, \`filter(callback)\`, \`take(count)\` and \`tap(callback)\` are supported ${this.fn.sse ? 'in an \`@Sse()\` handler' : 'here'} yet`, help);
      }
      if (this.fn.streams && this.owner && ['filter', 'take'].includes(exported.name)) this.owner.streams = true;
      if (exported.name === 'take') {
        if (call.arguments.length !== 1 || ts.isSpreadElement(call.arguments[0])) throw new Unsupported(call, '`take()` takes one count here', help);
        return { kind: 'take', count: this.expression(call.arguments[0]) };
      }
    } else if (!exported || !['map', 'tap'].includes(exported.name)) {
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
      const owner = packageOfMetadataKey(key.value);
      if (owner) throw new Unsupported(node, `\`${key.value}\` is metadata that the decorators of ${owner.specifier} write, which the build leaves out; reading it is not supported`, ENHANCER_HELP);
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
    const args = [];
    for (const [i, arg] of node.arguments.entries()) {
      // A caught error, printed as Nest prints it without V8's stack frames, and its
      // `e.stack` as the stack of `error(message, e.stack)`; both refused at run time
      // where the error's text is not reproduced.
      const caught = this.caughtBinding(arg);
      if (caught) {
        args.push({ kind: 'local', name: caught.name });
        continue;
      }
      if (this.caughtStack(arg)) {
        if (method !== 'error' || node.arguments.length !== 2 || i !== 1) {
          throw new Unsupported(
            arg,
            `\`${unwrap(arg).getText()}\` is supported only as the second of two arguments of \`error(message, ${unwrap(arg).getText()})\`, which Nest prints as a stack (without V8's frames here); elsewhere \`ConsoleLogger\` prints it as a message or reads it as the context`,
            LOGGER_HELP,
          );
        }
        args.push({ kind: 'caught', read: 'stack', value: { kind: 'local', name: this.caughtBinding(unwrap(arg).expression).name } });
        continue;
      }
      if (this.caughtText(arg)) {
        args.push(this.expression(arg));
        continue;
      }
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
      const held = this.heldValue(arg);
      if (held?.what === 'DateTime') {
        throw new Unsupported(held.at, `printing ${held.of} with Nest's logger is not supported: \`ConsoleLogger\` prints it with \`util.inspect\`, and ${DATETIME_INSPECT}`, held.help, Code.PACKAGE);
      }
      if (!parts.every(primitive)) {
        throw new Unsupported(
          arg,
          "printing an object or an error with Nest's logger is not supported yet: `ConsoleLogger` prints an object with `util.inspect` (a plain object after the message as structured params) and an error with its stack",
          LOGGER_HELP,
        );
      }
      args.push(this.expression(arg));
    }
    if (!logger) return { kind: 'log', level: method, args };
    return { kind: 'log', level: method, logger: logger.context, timestamp: logger.timestamp, args };
  }

  /** The `new Logger(...)` a `const` holds (a local or a module-level one), else null. */
  loggerConst(identifier) {
    const declaration = resolveSymbol(this.checker, identifier)?.declarations?.[0];
    if (!declaration || !ts.isVariableDeclaration(declaration) || !declaration.initializer || isFromPackage(declaration)) return null;
    if (!(declaration.parent.flags & ts.NodeFlags.Const)) return null;
    return newNestLogger(this.checker, declaration.initializer);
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
    for (const arg of node.arguments ?? []) {
      if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported yet');
    }
    if (!declaration || isFromPackage(declaration)) {
      // `new CronJob(...)`: a class a registered package lets the application create.
      const newable = packageNewable(this.checker, callee);
      if (newable?.problem) throw new Unsupported(node, newable.problem, newable.help, Code.PACKAGE);
      if (newable) return newable.read(this.packageContext(newable), node);
      // `new DocumentBuilder()` in the bootstrap's code, outside a chain.
      const swagger = bootRegistry?.swaggerCall?.(this, node);
      if (swagger) return swagger;
      const adapter = bootRegistry?.adapterConst?.(this, node);
      if (adapter) return adapter;
      // A built-in constructor of the registry (`new Date(...)`), by its construct signature.
      const builtin = this.builtinCall(node, node.expression);
      if (builtin) return builtin;
      throw new Unsupported(node, '`new` is supported for classes of this application only', ENTITY_HELP);
    }
    // A class a declaration file declares (a workspace library's `dist/*.d.ts`): its code
    // is JavaScript this build does not read.
    if (declaration.getSourceFile().isDeclarationFile) {
      const owner = declaringPackage(declaration.getSourceFile().fileName);
      throw new Unsupported(node, `\`${callee.getText()}\` is a class of ${owner ? `the package ${owner}` : 'a declaration file'}, not of this application: \`new\` is supported for classes of this application only`, ENTITY_HELP, Code.PACKAGE);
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
    // `Promise.allSettled(array)`, `Promise.race(array)`: a built-in of the registry.
    if (name === 'allSettled' || name === 'race') {
      if (args.length !== 1) throw new Unsupported(node, `\`Promise.${name}()\` takes one array here`, PROMISE_HELP);
      return { kind: 'builtin', id: `Promise.${name}`, args: [this.promiseArray(args[0], `Promise.${name}`)], callee: `Promise.${name}`, prototypes: [] };
    }
    throw new Unsupported(node, `\`Promise.${name}()\` is not supported yet`, PROMISE_HELP);
  }

  /** The argument of `Promise.all` (and its kin): an array literal or `array.map(callback)` of promises. */
  promiseArray(node, combinator = 'Promise.all') {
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
    if (!this.isArray(node)) throw new Unsupported(node, `\`${combinator}()\` takes an array here`, PROMISE_HELP);
    return this.expression(node);
  }

  /** The name of the async method of the application that `node` calls, if it is one. */
  calledAsyncMethod(node) {
    if (!ts.isCallExpression(node)) return null;
    const declaration = this.checker.getResolvedSignature(node)?.getDeclaration();
    if (!declaration || !isAsync(declaration)) return null;
    if (ts.isMethodDeclaration(declaration) || ts.isFunctionDeclaration(declaration)) return declaration.name?.getText() ?? null;
    if ((ts.isArrowFunction(declaration) || ts.isFunctionExpression(declaration)) && ts.isVariableDeclaration(declaration.parent)) return declaration.parent.name.getText();
    return null;
  }

  /** A call of a method of the application. */
  methodCall(node, receiver, targetClass, method) {
    return {
      kind: 'methodCall',
      receiver,
      class: this.owner.idOf(targetClass),
      method: method.name.text,
      args: node.arguments.map((arg, i) => {
        // A parameter typed with Express's `Request` is the request in that method: only
        // the request itself may be passed to it.
        const parameter = method.parameters?.[i];
        if (parameter && !parameter.dotDotDotToken && isExpressRequestParameter(this.checker, parameter)) {
          if (!this.isRequest(arg)) {
            throw new Unsupported(arg, `\`${parameter.name.getText()}\` of \`${method.name.text}()\` is typed with Express's \`Request\`: only the request (\`context.switchToHttp().getRequest()\`, \`@Req()\`) can be passed to it here`, REQUEST_HELP);
          }
          const local = this.localOf(arg);
          return local ? { kind: 'local', name: local.name } : this.expression(arg);
        }
        return this.expression(arg);
      }),
    };
  }

  isArray(expression) {
    // `items?.map(...)`: the optional chain has already left out `null` and `undefined`.
    const type = this.checker.getNonNullableType(this.checker.getTypeAtLocation(expression));
    return this.checker.isArrayType(type) || this.checker.isTupleType(type);
  }

  arrayCall(node, callee, method, { promiseCallback = false } = {}) {
    const object = this.expression(callee.expression);
    let args;
    if (method === 'push') {
      args = node.arguments.map((arg) => this.expression(arg));
    } else {
      const [callback, ...rest] = node.arguments;
      const helper = callback && rest.length === 0 && !promiseCallback ? this.callbackHelper(unwrap(callback)) : null;
      if (helper) {
        args = [this.forwardingArrow(helper, 3)];
      } else {
        if (!callback || rest.length > 0 || !ts.isArrowFunction(unwrap(callback))) {
          throw new Unsupported(node, `\`${method}()\` takes one arrow function here`, SUBSET_HELP);
        }
        args = [this.arrow(unwrap(callback), promiseCallback)];
      }
    }
    return { kind: 'arrayCall', method, object, args, callee: callee.getText() };
  }

  /**
   * `(item, index, array) => expression` or `=> { statements }`. The callback of
   * `Promise.all(array.map(...))` may return a promise.
   */
  /**
   * `setTimeout(() => ..., delay)` / `setInterval(...)` of Node: IR `builtin` whose first
   * argument is the callback as a function value (`functionValue`: the runtime's timer
   * thread calls it later, on a copy of the variables it reads, taken when it is made),
   * the second the delay (Node's coercion and warnings at run time, `js/timers.rs`).
   * Refused: a callback that is no arrow function written here (a string, a method or a
   * local function by name), and arguments after the delay (passed on to the callback).
   */
  timerCall(node, id, callee) {
    const [callback, delay, ...extra] = node.arguments;
    if (extra.length > 0) {
      throw new Unsupported(extra[0], `arguments of \`${id}()\` after the delay (passed on to the callback) are not supported yet: read those values in the arrow function instead`, SUBSET_HELP);
    }
    if (!callback) throw new Unsupported(node, `\`${id}()\` needs a callback`, SUBSET_HELP);
    if (this.checker.getTypeAtLocation(callback).flags & ts.TypeFlags.StringLike) {
      throw new Unsupported(callback, `a string as the callback of \`${id}()\` is not supported: Node refuses it with \`ERR_INVALID_ARG_TYPE\``, SUBSET_HELP);
    }
    const args = [this.functionValue(callback, { maxParams: 1, what: `the callback of \`${id}()\`` })];
    if (delay) args.push(this.expression(delay));
    return { kind: 'builtin', id, args, callee: callee.getText(), prototypes: [] };
  }

  /** Whether `node`'s value is typed as Node's `Timeout` (`NodeJS.Timeout`, `NodeJS.Timer`). */
  isTimeout(node) {
    const type = this.checker.getNonNullableType(this.checker.getTypeAtLocation(node));
    const parts = type.isUnion() ? type.types : [type];
    return parts.some(isTimeoutType);
  }

  /**
   * `node`, refused where it is a `Timeout` read as a number or a string (`+t`, `${t}`),
   * or a `CronJob`/`CronTime` of cron (whose `toString()`, the expression's fields, is
   * not reproduced).
   */
  notTimeout(node) {
    this.notGatewayObject(node, 'the text or number of');
    if (this.isTimeout(node)) {
      throw new Unsupported(node, 'a `Timeout` used as a number or a string is not supported: Node gives its async id (`[Symbol.toPrimitive]`), which nest-ultrafast does not reproduce', SUBSET_HELP);
    }
    const object = packageObjectName(this.checker, node);
    if (object?.specifier === 'cron') {
      throw new Unsupported(node, `a \`${object.name}\` of cron used as a number or a string is not supported: its \`toString()\` is not reproduced`, SUBSET_HELP, Code.PACKAGE);
    }
    return node;
  }

  /**
   * A `Timeout` or a luxon `DateTime` that `node`'s value is, or holds one level down (a
   * property of its type, an element of its array or tuple type): `{ what, of, at, help }`
   * (`of`: "a `Timeout`", "a value that holds a `Timeout` (its property `t`)"; `at`: the
   * property or element written in place, else `node`), or null. A shallow walk of the
   * type: a value deeper down, or typed `any`, is refused at run time.
   */
  heldValue(node) {
    const kindOf = (type) => {
      const parts = (t) => (t.isUnion() ? t.types : [t]);
      for (const part of parts(this.checker.getNonNullableType(type))) {
        if (isTimeoutType(part)) return { what: 'Timeout', name: 'a `Timeout`' };
        const object = packageObjectOfType(part);
        if (object?.specifier === 'luxon' && object.name === 'DateTime') return { what: 'DateTime', name: 'a luxon `DateTime`', help: object.help };
      }
      return null;
    };
    const value = unwrap(node);
    const type = this.checker.getTypeAtLocation(value);
    const direct = kindOf(type);
    if (direct) return { what: direct.what, of: direct.name, at: node, help: direct.help ?? SUBSET_HELP };
    const nonNull = this.checker.getNonNullableType(type);
    for (const part of nonNull.isUnion() ? nonNull.types : [nonNull]) {
      if (!(part.flags & ts.TypeFlags.Object)) continue;
      if (this.checker.isArrayType(part) || this.checker.isTupleType(part)) {
        for (const element of this.checker.getTypeArguments(part)) {
          const held = kindOf(element);
          if (!held) continue;
          const at = ts.isArrayLiteralExpression(value) ? value.elements.find((e) => kindOf(this.checker.getTypeAtLocation(e))) : undefined;
          return { what: held.what, of: `a value that holds ${held.name} (an element)`, at: at ?? node, help: held.help ?? SUBSET_HELP };
        }
        continue;
      }
      for (const property of this.checker.getPropertiesOfType(part)) {
        const held = kindOf(this.checker.getTypeOfSymbolAtLocation(property, value));
        if (!held) continue;
        const name = property.getName();
        const at = ts.isObjectLiteralExpression(value) ? value.properties.find((p) => p.name && ts.isIdentifier(p.name) && p.name.text === name) : undefined;
        return { what: held.what, of: `a value that holds ${held.name} (its property \`${name}\`)`, at: at ?? node, help: held.help ?? SUBSET_HELP };
      }
    }
    return null;
  }

  /** Refuses printing (`console.*`) `node` where it is or holds a `Timeout` or a luxon `DateTime` ([`heldValue`]). */
  printable(node) {
    this.notGatewayObject(node, 'printing', { held: true });
    const held = this.heldValue(node);
    if (held?.what === 'Timeout') {
      throw new Unsupported(held.at, `printing ${held.of} is not supported: its \`util.inspect\` form (Node's internal fields) is not reproduced`, SUBSET_HELP);
    }
    if (held?.what === 'DateTime') throw new Unsupported(held.at, `printing ${held.of} is not supported: ${DATETIME_INSPECT}`, held.help, Code.PACKAGE);
  }

  /**
   * Refuses `JSON.stringify()` of `node` (`what` names the use, `where` follows the value)
   * where it is or holds a `Timeout` ([`heldValue`]); a luxon `DateTime` is its ISO text there.
   */
  serializable(node, what, where = '') {
    this.notGatewayObject(node, what);
    const held = this.heldValue(node);
    if (held?.what === 'Timeout') {
      throw new Unsupported(held.at, `${what} ${held.of}${where} is not supported: Node throws its circular-structure \`TypeError\`, whose text is not reproduced`, SUBSET_HELP);
    }
  }

  /** What a registered package's reader of `new X(...)` or `X.method(...)` gets. */
  packageContext(found) {
    return {
      checker: this.checker,
      dir: found.dir,
      expression: (n) => this.expression(n),
      functionValue: (n, options) => this.functionValue(n, options),
      fail: (n, message) => {
        throw new Unsupported(n, message, found.help, Code.PACKAGE);
      },
    };
  }

  /**
   * An arrow function a package's runtime support calls later, `async` or not
   * (`$transaction(async (tx) => { ... })`): IR `function`. The runtime runs it on a copy
   * of the enclosing function's variables taken when it is made, which is what
   * JavaScript's shared variables show as long as it reads only variables that are never
   * assigned again (checked as for a function stored for later) and assigns none of the
   * enclosing function's (checked here). It may return a promise: the package awaits
   * what it returns.
   */
  functionValue(node, { maxParams = 1, what = 'this callback', kinds = null } = {}) {
    const fn = unwrap(node);
    if (!ts.isArrowFunction(fn) && !(kinds && ts.isFunctionExpression(fn) && !fn.asteriskToken)) {
      throw new Unsupported(node, `${what} must be an arrow function written here (\`async (x) => { ... }\`)`, SUBSET_HELP);
    }
    const outside = (symbol) => !(symbol?.declarations ?? []).some((d) => d.pos >= fn.pos && d.end <= fn.end && d.getSourceFile() === fn.getSourceFile());
    const visit = (child) => {
      let target = null;
      if (ts.isBinaryExpression(child) && ASSIGNMENT.has(child.operatorToken.kind)) target = child.left;
      else if ((ts.isPrefixUnaryExpression(child) || ts.isPostfixUnaryExpression(child)) && UPDATE.has(child.operator)) target = child.operand;
      if (target && ts.isIdentifier(unwrap(target)) && outside(resolveSymbol(this.checker, unwrap(target)))) {
        throw new Unsupported(target, `\`${unwrap(target).text}\` is a variable of the enclosing function: ${what} cannot assign it yet (the value it returns can carry it out)`, SUBSET_HELP);
      }
      ts.forEachChild(child, visit);
    };
    visit(fn.body);
    const { arrow } = this.arrow(fn, true, { stored: true, maxParams, allowAsync: true, kinds });
    const isAsync = (ts.getModifiers(fn) ?? []).some((m) => m.kind === ts.SyntaxKind.AsyncKeyword);
    return { kind: 'function', params: arrow.params, body: arrow.body, async: isAsync };
  }

  /**
   * A function that `ws` keeps and calls (`client.on(event, listener)`), written there or
   * named: `{ value, key }`, its IR and what tells it from others when it is removed, which
   * a function written there needs not. `kinds`: those of the arguments it gets.
   */
  listener(node, kinds, what) {
    const fn = unwrap(node);
    const options = { maxParams: Math.max(kinds.length, 1), what, kinds };
    if (ts.isArrowFunction(fn)) return { value: this.functionValue(fn, options), key: null };
    if (ts.isFunctionExpression(fn)) {
      const own = ownThis(fn.body);
      if (own) throw new Unsupported(own, `\`${own.getText()}\` of ${what} (Node sets it to the client) is not supported: use the variable that holds the client`, SUBSET_HELP);
      return { value: this.functionValue(fn, options), key: null };
    }
    const forwards = (count, body) => {
      const params = Array.from({ length: count }, () => this.hidden('a'));
      return { kind: 'function', params, body: [{ kind: 'return', value: body(params.map((name) => ({ kind: 'local', name }))) }], async: false };
    };
    // `client.on('error', console.error)`
    if (ts.isPropertyAccessExpression(fn) && ts.isIdentifier(fn.expression) && fn.expression.text === 'console' && this.isNodeGlobal(resolveSymbol(this.checker, fn.expression)) && ['log', 'info', 'debug', 'error', 'warn'].includes(fn.name.text)) {
      const callee = `console.${fn.name.text}`;
      return { value: forwards(kinds.length, (args) => ({ kind: 'call', callee, args })), key: { kind: 'string', value: callee } };
    }
    if (ts.isIdentifier(fn)) {
      const symbol = resolveSymbol(this.checker, fn);
      if (this.localOf(fn)?.kind === 'function') {
        const id = this.functionIds.get(symbol);
        return { value: this.functionValue(unwrap(symbol.valueDeclaration.initializer), options), key: id && { kind: 'local', name: this.useLocal(fn, id).name } };
      }
      const declaration = symbol?.declarations?.map((d) => (ts.isVariableDeclaration(d) && d.initializer ? unwrap(d.initializer) : d)).find((d) => ts.isFunctionLike(d) && d.body);
      const own = declaration && !ts.isArrowFunction(declaration) && ownThis(declaration.body);
      if (own) throw new Unsupported(fn, `\`${fn.text}\` reads \`${own.getText()}\`, which Node sets for ${what}: write a function here that uses the variable of the client`, SUBSET_HELP);
      const helper = this.helperOf(fn);
      if (helper) {
        return { value: forwards(kinds.length, (args) => ({ kind: 'functionCall', function: helper, args })), key: { kind: 'string', value: helper } };
      }
    }
    const early = ts.isIdentifier(fn) && this.capturedTooEarly(fn, resolveSymbol(this.checker, fn));
    if (early) throw new Unsupported(node, early, SUBSET_HELP);
    throw new Unsupported(node, `${what} must be a function written here, a \`const\` of this function that holds one, or a function of the module`, SUBSET_HELP);
  }

  /** `next(error)` of a middleware of Socket.IO as statements, or null for another call. */
  refusedClient(node) {
    const call = node && unwrap(node);
    if (!call || !ts.isCallExpression(call) || !ts.isIdentifier(unwrap(call.expression)) || !this.admits.has(resolveSymbol(this.checker, unwrap(call.expression)))) return null;
    const [arg, more] = call.arguments;
    const inner = arg && unwrap(arg);
    const caught = inner && ts.isIdentifier(inner) ? this.localOf(inner) : null;
    const next = (error) => ({ kind: 'expression', value: { kind: 'package', function: 'io.acknowledge', args: [this.expression(call.expression), { kind: 'string', value: 'next' }, error] } });
    if (more || call.questionDotToken) return null;
    if (caught?.kind === 'caught' && !caught.testable) return [next({ kind: 'local', name: this.useLocal(inner, resolveSymbol(this.checker, inner)).name })];
    if (!inner || !ts.isNewExpression(inner)) return null;
    const binding = this.hidden('e');
    return [{ kind: 'try', body: [this.throwStatement({ expression: arg })], binding, handler: [next({ kind: 'local', name: binding })], finalizer: null }];
  }

  /** The `next` parameter of the middleware `call` calls, if it is such a call. */
  nextLocalOf(call) {
    if (!ts.isCallExpression(call)) return null;
    const callee = unwrap(call.expression);
    const local = ts.isIdentifier(callee) ? this.localOf(callee) : null;
    return local?.kind === 'next' ? local : null;
  }

  /**
   * `next()` / `next(err)` (`statement`, possibly `return next(...)`): it must be the last
   * thing the middleware does, since Express runs the rest of the stack inside `next()`,
   * before any code after it. `err` is a caught error or `new X(...)` as `throw` takes it.
   */
  nextStatements(statement, call) {
    const local = this.nextLocalOf(call);
    const fail = (at, message) => {
      throw new Unsupported(at, message, MIDDLEWARE_HELP);
    };
    if (local.depth !== this.depth) fail(call, '`next()` can only be called by the middleware itself here, not by a function inside it');
    if (call.questionDotToken) fail(call, 'optional calls are not supported');
    if (!isTail(statement)) {
      fail(call, '`next()` must be the last thing the middleware does here (a statement followed by nothing or by `return;`, or `return next()`): Express runs the rest of the stack, routes included, inside `next()`, before the code after it');
    }
    const [arg, ...more] = call.arguments;
    if (more.length > 0) fail(more[0], '`next()` takes at most one argument');
    const next = (args) => ({ kind: 'expression', value: { kind: 'boot', call: { kind: 'next', error: args.length > 0 }, args } });
    if (!arg) return [next([])];
    const inner = unwrap(arg);
    const caught = ts.isIdentifier(inner) ? this.localOf(inner) : null;
    if (caught?.kind === 'caught' && !caught.testable) return [next([{ kind: 'local', name: this.useLocal(inner, resolveSymbol(this.checker, inner)).name }])];
    if (ts.isNewExpression(inner)) {
      // `next(new X(...))`: the error `throw new X(...)` makes, passed on.
      const binding = this.hidden('e');
      return [{ kind: 'try', body: [this.throwStatement({ expression: arg })], binding, handler: [next([{ kind: 'local', name: binding }])], finalizer: null }];
    }
    fail(arg, '`next(err)` takes `new X(...)` (an HttpException or a standard error, as `throw` takes it) or a caught error here: Express treats other values (`\'route\'`, `\'router\'`, a string) specially or as the error itself');
  }

  /**
   * A middleware of `app.use()`: an arrow or function written there, or a function
   * declared at the top level of a file of the application (`app.use(noindex)`). IR
   * `function` and its parameter count (4: error middleware, `(err, req, res, next)`).
   * `req` is the request object, `res` the response, `next` a call that ends it.
   */
  middlewareValue(node) {
    let fn = unwrap(node);
    if (ts.isIdentifier(fn)) {
      const symbol = resolveSymbol(this.checker, fn);
      const declaration = symbol?.valueDeclaration ?? symbol?.declarations?.[0];
      const initializer = declaration && ts.isVariableDeclaration(declaration) && declaration.initializer && unwrap(declaration.initializer);
      const topLevel = (d) => d && !d.getSourceFile().isDeclarationFile && !/[\\/]node_modules[\\/]/.test(d.getSourceFile().fileName);
      if (declaration && ts.isFunctionDeclaration(declaration) && declaration.body && ts.isSourceFile(declaration.parent) && topLevel(declaration)) {
        fn = declaration;
      } else if (initializer && (ts.isArrowFunction(initializer) || ts.isFunctionExpression(initializer)) && declaration.parent.flags & ts.NodeFlags.Const && ts.isSourceFile(declaration.parent.parent.parent) && topLevel(declaration)) {
        fn = initializer;
      } else {
        throw new Unsupported(node, `\`${fn.text}\` is not a function nest-ultrafast reads as middleware here: ${MIDDLEWARE_FORMS}`, MIDDLEWARE_HELP);
      }
    } else if (ts.isCallExpression(fn)) {
      throw new Unsupported(node, `a middleware that a call returns (\`${fn.expression.getText().slice(0, 60)}()\`) is not supported yet: nest-ultrafast reads a middleware function where it is written, and the call's code would run once at startup with its own variables`, MIDDLEWARE_HELP);
    } else if (!ts.isArrowFunction(fn) && !ts.isFunctionExpression(fn)) {
      throw new Unsupported(node, `this middleware is not supported: ${MIDDLEWARE_FORMS}`, MIDDLEWARE_HELP);
    }
    if (fn.asteriskToken) throw new Unsupported(fn, 'a generator function is no middleware Express can run', MIDDLEWARE_HELP);
    const count = fn.parameters.length;
    for (const parameter of fn.parameters) {
      if (parameter.dotDotDotToken || parameter.initializer || !ts.isIdentifier(parameter.name)) {
        throw new Unsupported(parameter, 'a middleware\'s parameters must be plain names here: Express decides by `fn.length` whether it is error middleware', MIDDLEWARE_HELP);
      }
    }
    if (count > 4) throw new Unsupported(fn.parameters[4], 'a function of more than four parameters is never called by Express (`fn.length` is neither below 4 nor 4)', MIDDLEWARE_HELP);
    // A function written in the bootstrap code runs on a copy of its variables: it may read them, not assign them.
    if (fn.getSourceFile() === node.getSourceFile() && fn.pos >= node.pos && fn.end <= node.end) {
      const outside = (symbol) => !(symbol?.declarations ?? []).some((d) => d.pos >= fn.pos && d.end <= fn.end && d.getSourceFile() === fn.getSourceFile());
      const visit = (child) => {
        let target = null;
        if (ts.isBinaryExpression(child) && ASSIGNMENT.has(child.operatorToken.kind)) target = child.left;
        else if ((ts.isPrefixUnaryExpression(child) || ts.isPostfixUnaryExpression(child)) && UPDATE.has(child.operator)) target = child.operand;
        if (target && ts.isIdentifier(unwrap(target)) && outside(resolveSymbol(this.checker, unwrap(target)))) {
          throw new Unsupported(target, `\`${unwrap(target).text}\` is a variable of the enclosing function: a middleware cannot assign it yet`, MIDDLEWARE_HELP);
        }
        ts.forEachChild(child, visit);
      };
      if (fn.body) visit(fn.body);
    }
    const kinds = count === 4 ? ['caught', 'request', 'response', 'next'] : ['request', 'response', 'next'];
    const { arrow } = this.arrow(fn, false, { stored: true, maxParams: 4, allowAsync: true, kinds, fnExtra: { middleware: true } });
    const isAsync = (ts.getModifiers(fn) ?? []).some((m) => m.kind === ts.SyntaxKind.AsyncKeyword);
    return { value: { kind: 'function', params: arrow.params, body: arrow.body, async: isAsync }, params: count };
  }

  /** The helper id of a top-level function of the application passed as a callback. */
  callbackHelper(fn) {
    if (!ts.isIdentifier(fn)) return null;
    const helper = this.helperOf(fn);
    if (!helper) return null;
    const declaration = resolveSymbol(this.checker, fn)?.declarations?.[0];
    const target = declaration && ts.isVariableDeclaration(declaration) ? unwrap(declaration.initializer) : declaration;
    if ((ts.getModifiers(target) ?? []).some((m) => m.kind === ts.SyntaxKind.AsyncKeyword)) {
      throw new Unsupported(fn, 'async callbacks are not supported yet', PROMISE_HELP);
    }
    return helper;
  }

  /**
   * A top-level function of the application passed as a callback (`list.forEach(log)`):
   * an arrow of `count` parameters that calls it with all of them, as JavaScript passes
   * every argument (a parameter with a default then gets the index, as in Node).
   */
  forwardingArrow(helper, count) {
    const params = Array.from({ length: count }, () => this.hidden('a'));
    return { kind: 'arrow', params, body: [{ kind: 'return', value: { kind: 'functionCall', function: helper, args: params.map((name) => ({ kind: 'local', name })) } }] };
  }

  arrow(node, promiseCallback = false, { stored = false, maxParams = 3, allowAsync = false, kinds = null, fnExtra = null } = {}) {
    // `export function f()` read as a function value: `export`/`default` say nothing about it.
    const modifiers = (ts.getModifiers(node) ?? []).filter((m) => m.kind !== ts.SyntaxKind.ExportKeyword && m.kind !== ts.SyntaxKind.DefaultKeyword);
    const isAsync = allowAsync && modifiers.length === 1 && modifiers[0].kind === ts.SyntaxKind.AsyncKeyword;
    if (modifiers.length > 0 && !isAsync) throw new Unsupported(node, 'async callbacks are not supported yet', PROMISE_HELP);
    if (node.parameters.length > maxParams) {
      throw new Unsupported(node.parameters[maxParams], `a callback takes at most ${['one parameter', 'two parameters', 'three parameters', 'four parameters'][maxParams - 1] ?? `${maxParams} parameters`} here`);
    }
    const saved = { fn: this.fn, depth: this.depth };
    this.fn = { async: isAsync, route: false, returnsPromise: promiseCallback, ...fnExtra };
    this.depth += 1;
    const frame = { depth: this.depth, names: new Set(), stored };
    this.captures.push(frame);
    try {
      const patterns = [];
      const params = node.parameters.map((parameter) => {
        if (parameter.dotDotDotToken) throw new Unsupported(parameter, 'rest parameters of callbacks are not supported yet');
        // `({ id }) => id`, `(x = 1) => x`: bound in the body from a hidden parameter.
        if (!ts.isIdentifier(parameter.name) || parameter.initializer) {
          const hidden = this.hidden('p');
          patterns.push([parameter, hidden]);
          return hidden;
        }
        const name = asciiName(parameter.name);
        const given = kinds?.[node.parameters.indexOf(parameter)] ?? 'value';
        this.declare(resolveSymbol(this.checker, parameter.name), name, given.kind ?? given);
        if (given.optional) this.locals.get(resolveSymbol(this.checker, parameter.name)).optional = true;
        return name;
      });
      const prologue = patterns.flatMap(([parameter, hidden]) => this.parameter(parameter, hidden));
      let body;
      if (ts.isBlock(node.body)) {
        body = [...prologue, ...this.statements(node.body.statements)];
      } else {
        this.promiseOk = promiseCallback;
        body = [...prologue, { kind: 'return', value: this.expression(node.body) }];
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

/** Packages nest-ultrafast reads or ports parts of (see `libraryOf`). */
const LIBRARY_EXCLUDED = new Set(['rxjs', 'typeorm', 'express', 'jsonwebtoken', 'passport', 'passport-jwt', 'passport-local', 'multer', 'helmet', 'cookie-parser', 'body-parser', 'class-validator', 'class-transformer', 'reflect-metadata', 'cache-manager', 'eventemitter2', 'pg']);

/** The `name` of the nearest package.json above a file, or null. */
function declaringPackage(fileName) {
  for (let dir = path.dirname(fileName); dir !== path.dirname(dir); dir = path.dirname(dir)) {
    try {
      const name = JSON.parse(requireFs().readFileSync(path.join(dir, 'package.json'), 'utf8')).name;
      if (typeof name === 'string') return name;
    } catch {
      // no package.json here
    }
  }
  return null;
}

function requireFs() {
  return createRequire(import.meta.url)('node:fs');
}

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
  const scope = [];
  const functions = [];
  let ok = true;
  // Entities, scope values and helpers can each use the others: read until nothing new
  // turns up.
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
    for (const [declaration, id] of helperIds) {
      if (done.has(declaration)) continue;
      done.add(declaration);
      progress = true;
      const helper = helperCache.has(declaration) ? helperCache.get(declaration) : compileHelper(project, declaration, id, bag);
      if (helper) functions.push(helper);
      else ok = false;
    }
    for (const [declaration, id] of scopeIds) {
      if (done.has(declaration)) continue;
      done.add(declaration);
      progress = true;
      const value = compileScopeValue(project, declaration, id, bag);
      if (value) scope.push(value);
      else ok = false;
    }
  }
  if (!checkLoadOrder(project, scope, functions, bag)) ok = false;
  compiledScope.scope = scope.map(({ id, name, source, value }) => ({ id, name, source, value }));
  compiledScope.functions = [...functions.map(({ id, name, source, params, async, body }) => ({ id, name, source, params, async, body })), ...entryFunctions];
  return ok ? entities : null;
}

/**
 * The module scope that translated code uses (M10): every module-level value it reads
 * (`scope`, in the order Node evaluates them while the files load) and every top-level
 * function it calls (`functions`). Empty lists are left out of the IR.
 */
/** Helpers compiled ahead by [`compileHelpersNow`]: declaration -> helper (null after diagnostics). */
const helperCache = new Map();

/**
 * Compiles every top-level function translated code calls so far, and those they call:
 * what the bootstrap's code reaches (`bootstrap()`, `setupApp(app)`), so that its
 * `NestFactory.create()` and `app` calls are known before the modules are read.
 */
export function compileHelpersNow(project, bag) {
  for (let progress = true; progress; ) {
    progress = false;
    for (const [declaration, id] of helperIds) {
      if (helperCache.has(declaration)) continue;
      progress = true;
      helperCache.set(declaration, compileHelper(project, declaration, id, bag));
    }
  }
}

/** The declarations of the helpers compiled so far ([`compileHelpersNow`]). */
export function compiledHelpers() {
  return [...helperCache.keys()];
}

export function moduleScope() {
  return {
    ...(compiledScope.scope.length > 0 ? { scope: compiledScope.scope } : {}),
    ...(compiledScope.functions.length > 0 ? { functions: compiledScope.functions } : {}),
  };
}

const compiledScope = { scope: [], functions: [] };

/** Module-level values read by translated code: declaration -> IR id, in first-use order. */
const scopeIds = new Map();
const usedScopeIds = new Set();
/** Top-level functions called by translated code: declaration -> IR id. */
const helperIds = new Map();
const usedHelperIds = new Set();

function scopeId(declaration) {
  return uniqueId(scopeIds, usedScopeIds, declaration, declaration.name?.text ?? 'value');
}

function helperId(declaration) {
  return uniqueId(helperIds, usedHelperIds, declaration, declaration.name?.text ?? 'function');
}

function uniqueId(ids, used, declaration, base) {
  if (!ids.has(declaration)) {
    let id = base;
    for (let n = 2; used.has(id); n++) id = `${base}_${n}`;
    used.add(id);
    ids.set(declaration, id);
  }
  return ids.get(declaration);
}

/** `const x = ...` (or `let`/`var`) directly in a file. */
function isModuleVariable(declaration) {
  return (
    ts.isVariableDeclaration(declaration) &&
    ts.isVariableDeclarationList(declaration.parent) &&
    ts.isVariableStatement(declaration.parent.parent) &&
    ts.isSourceFile(declaration.parent.parent.parent)
  );
}

/** The statement that initializes a module-level binding when its file runs. */
function bindingStatement(declaration) {
  return ts.isVariableDeclaration(declaration) ? declaration.parent.parent : declaration;
}

/**
 * A top-level function (`function f() {}` or `const f = (...) => ...`): compiled like a
 * method without `this`. `{ id, name, source, params, async, body, reads }`, or null
 * after diagnostics.
 */
function compileHelper({ program, checker }, declaration, id, bag) {
  const fn = ts.isFunctionDeclaration(declaration) || ts.isMethodDeclaration(declaration) ? declaration : unwrap(declaration.initializer);
  const name = ts.isMethodDeclaration(declaration) ? `${declaration.parent.name?.text}.${declaration.name.text}` : declaration.name.text;
  const async = isAsync(fn);
  const signature = checker.getSignatureFromDeclaration(fn);
  const returnType = signature && checker.getReturnTypeOfSignature(signature);
  const returnsPromise = async || Boolean(returnType && isPromiseType(returnType));
  const compiler = new Compiler(program, checker, null, { async, route: false, returnsPromise, returnsObservable: false });
  compiler.assigned = assignedSymbols(checker, fn.body);
  // Bootstrap code (M15): every statement's diagnostic, as the statement reader gave.
  if (bootRegistry && isBootstrapCode(checker, declaration, fn)) compiler.recovered = [];
  const params = [];
  const body = compiler.run(bag, () => {
    fn.parameters.forEach((parameter, index) => {
      if (parameter.dotDotDotToken) throw new Unsupported(parameter, 'rest parameters are not supported yet', MODULE_HELP);
      const hidden = hiddenParameter(parameter, index);
      if (hidden) {
        params.push([hidden, parameter]);
      } else {
        const local = asciiName(parameter.name);
        compiler.declare(resolveSymbol(checker, parameter.name), local);
        params.push([local, null]);
      }
    });
    const prologue = params.flatMap(([hidden, parameter]) => (parameter ? compiler.parameter(parameter, hidden) : []));
    if (ts.isBlock(fn.body)) return [...prologue, ...compiler.statements(fn.body.statements)];
    compiler.promiseOk = returnsPromise;
    return [...prologue, { kind: 'return', value: compiler.expression(fn.body) }];
  });
  if (!body) return null;
  return { id, name, source: bag.source(declaration.name), params: params.map(([local]) => local), async, body, declaration, reads: compiler.reads, readsEnv: compiler.readsEnv };
}

/**
 * A module-level value: a `const`'s initializer, or an `enum`'s object (TypeScript's
 * `E[E["A"] = 0] = "A"` for a numeric member: the name, then the reverse mapping).
 */
function compileScopeValue({ program, checker }, declaration, id, bag) {
  const name = declaration.name.text;
  const source = bag.source(declaration.name);
  if (ts.isEnumDeclaration(declaration)) {
    const properties = [];
    let ok = true;
    for (const member of declaration.members) {
      const key = ts.isIdentifier(member.name) || ts.isStringLiteral(member.name) ? member.name.text : null;
      const value = checker.getConstantValue(member);
      if (key === null || key === '__proto__' || value === undefined) {
        bag.at(member, Code.HANDLER_BODY, key === null ? 'computed enum member names are not supported' : `\`${name}.${key}\` is not a constant: computed enum members are not supported yet`, { help: MODULE_HELP });
        ok = false;
        continue;
      }
      if (typeof value === 'string') {
        properties.push({ kind: 'property', key, value: { kind: 'string', value } });
      } else {
        properties.push({ kind: 'property', key, value: { kind: 'number', value: String(value) } });
        properties.push({ kind: 'property', key: String(value), value: { kind: 'string', value: key } });
      }
    }
    return ok ? { id, name, source, value: { kind: 'object', properties }, declaration, reads: new Map() } : null;
  }
  if (ts.isPropertyDeclaration(declaration) && !declaration.initializer) {
    return { id, name: `${declaration.parent.name?.text}.${name}`, source, value: { kind: 'undefined' }, declaration, reads: new Map() };
  }
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  compiler.assigned = new Set();
  // `export const x = await f();` of an ES module: Node waits while the file loads.
  const awaited = declaration.initializer && awaitIn(declaration.initializer);
  if (awaited) {
    bag.at(awaited, Code.HANDLER_BODY, MODULE_AWAIT, { help: MODULE_CODE_HELP });
    return null;
  }
  const value = compiler.run(bag, () => compiler.expression(declaration.initializer));
  const shown = ts.isPropertyDeclaration(declaration) ? `${declaration.parent.name?.text}.${name}` : name;
  return value ? { id, name: shown, source, value, declaration, reads: compiler.reads, readsEnv: compiler.readsEnv } : null;
}

/**
 * Sorts the scope values into the order Node evaluates them (files in load order, each
 * top to bottom) and checks that each one reads only bindings that exist by then, also
 * through the functions it calls: anything else is a `ReferenceError` (or `undefined`
 * from a file still loading) in Node.
 */
function checkLoadOrder(project, scope, functions, bag) {
  const loads = project.loads;
  const fileOrder = (file) => loads?.bodyStart.get(file) ?? Number.MAX_SAFE_INTEGER;
  const key = (declaration) => [fileOrder(declaration.getSourceFile()), bindingStatement(declaration).getStart()];
  scope.sort((a, b) => {
    const [x, y] = [key(a.declaration), key(b.declaration)];
    return x[0] - y[0] || x[1] - y[1];
  });
  const helpers = new Map(functions.map((f) => [f.declaration, f]));
  const before = (read, value) => {
    const [readFile, valueFile] = [read.getSourceFile(), value.getSourceFile()];
    if (readFile === valueFile) return ts.isFunctionDeclaration(read) || bindingStatement(read).end <= (ts.isStatement(value) ? value : bindingStatement(value)).getStart();
    const done = loads?.done.get(readFile);
    const start = loads?.bodyStart.get(valueFile);
    return done !== undefined && start !== undefined && start !== null && done < start;
  };
  // @nestjs/config loads env files when `ConfigModule.forRoot()` runs, partway through
  // loading the files: what a module-level value reads from `process.env` depends on it.
  const loadsEnvFiles = project.program
    .getSourceFiles()
    .some((file) => !file.isDeclarationFile && !file.fileName.includes('/node_modules/') && file.statements.some((s) => ts.isImportDeclaration(s) && ts.isStringLiteral(s.moduleSpecifier) && s.moduleSpecifier.text === '@nestjs/config'));
  let ok = true;
  for (const value of scope) {
    let readsEnv = value.readsEnv;
    const seen = new Set();
    const todo = [...value.reads.keys()];
    while (todo.length > 0) {
      const read = todo.pop();
      if (seen.has(read)) continue;
      seen.add(read);
      if (!before(read, value.declaration)) {
        const via = value.reads.has(read) ? '' : ' (through a function it calls)';
        const at = value.reads.get(read) ?? value.declaration.name;
        bag.at(at, Code.HANDLER_BODY, `\`${value.name}\` reads \`${read.name?.text}\`${via} before it is initialized: Node runs a module's top-level code in import order, top to bottom`, { help: MODULE_HELP });
        ok = false;
      }
      const helper = helpers.get(read);
      if (helper) {
        readsEnv ||= helper.readsEnv;
        todo.push(...helper.reads.keys());
      }
    }
    // The entry file's own values are computed once every file it imports has loaded.
    if (readsEnv && loadsEnvFiles && value.declaration.getSourceFile() !== project.entryFile) {
      bag.at(value.declaration.name, Code.HANDLER_BODY, `\`${value.name}\` reads \`process.env\` while its file loads: whether @nestjs/config has loaded the env files by then depends on the order Node loads the files in, which is not reproduced yet`, { help: MODULE_HELP });
      ok = false;
    }
  }
  // Decorator arguments and module metadata run where their class is defined.
  for (const { statement, reads } of loadTimeReaders) {
    const seen = new Set();
    const todo = [...reads.keys()].map((read) => [read, read]);
    while (todo.length > 0) {
      const [read, first] = todo.pop();
      if (seen.has(read)) continue;
      seen.add(read);
      if (!before(read, statement)) {
        const via = read === first ? '' : ' (through a function it calls)';
        const at = reads.get(first);
        const reported = `${bag.relative(at.getSourceFile().fileName)}:${at.getStart()}:${read.name?.text}`;
        if (!loadTimeReported.has(reported)) {
          loadTimeReported.add(reported);
          bag.at(at, Code.HANDLER_BODY, `\`${read.name?.text}\` is read${via} by a decorator or module metadata before it is initialized: Node evaluates them where the class is defined, where a \`const\` declared below the class throws a \`ReferenceError\` and one of a file still loading (a circular import) is \`undefined\``, { help: MODULE_HELP });
        }
        ok = false;
      }
      const helper = helpers.get(read);
      if (helper) todo.push(...[...helper.reads.keys()].map((next) => [next, first]));
    }
  }
  return ok;
}


/** jsonwebtoken's error classes (`TokenExpiredError` and `NotBeforeError` extend `JsonWebTokenError`). */
const JWT_ERRORS = ['JsonWebTokenError', 'TokenExpiredError', 'NotBeforeError'];
const loadTimeReported = new Set();

function compileEntity(project, declaration, id, bag) {
  const { program, checker } = project;
  let ok = true;
  const fail = (node, message, code = Code.CLASS_MEMBER) => {
    bag.at(node, code, message, { help: ENTITY_HELP });
    ok = false;
  };
  const name = declaration.name?.text ?? 'Anonymous';
  // A package's decorator that only records metadata (`@ApiProperty()`) is checked where
  // it is (packages/index.mjs `checkInertDecorators`) and changes nothing here.
  const inert = (decorator) => isInertPackageDecorator(checker, describeDecorator(checker, decorator));
  for (const decorator of (ts.getDecorators(declaration) ?? []).filter((d) => !inert(d))) {
    fail(decorator, `\`${name}\` is created with \`new\`: class decorators on it are not supported yet`, Code.DECORATOR);
  }
  const chain = classChain(checker, declaration, (node, message) => fail(node, message));
  if (!chain) return null;
  if (chain.length > 1) return ok ? compileInheritedEntity(project, chain, id, bag) : null;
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
    // Static fields and methods belong to the module scope: read when code uses them.
    if (isStatic(member)) continue;
    if (ts.isClassStaticBlockDeclaration(member)) {
      fail(member, `static blocks of \`${name}\` are not supported yet`);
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
    for (const decorator of (ts.getDecorators(member) ?? []).filter((d) => !inert(d))) {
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

/**
 * An entity whose class extends classes of the application (M10): its construction is
 * one constructor body (fields assigned, base first); its getters are those of the whole
 * chain, a subclass's overriding its base's. Methods, setters, class decorators and the
 * class-transformer decorators stay unsupported on such a chain.
 */
function compileInheritedEntity(project, chain, id, bag) {
  const { program, checker } = project;
  const declaration = chain[chain.length - 1];
  const name = declaration.name?.text ?? 'Anonymous';
  let ok = true;
  const fail = (node, message, code = Code.CLASS_MEMBER) => {
    bag.at(node, code, message, { help: ENTITY_HELP });
    ok = false;
  };
  const getters = new Map();
  const fields = new Set();
  const inert = (decorator) => isInertPackageDecorator(checker, describeDecorator(checker, decorator));
  for (const c of chain) {
    for (const decorator of (ts.getDecorators(c) ?? []).filter((d) => !inert(d))) fail(decorator, `\`${c.name?.text}\` is extended by \`${name}\`, created with \`new\`: class decorators on it are not supported yet`, Code.DECORATOR);
    for (const member of c.members) {
      if (ts.isSemicolonClassElement(member) || ts.isIndexSignatureDeclaration(member) || ts.isConstructorDeclaration(member)) continue;
      if (isStaticMember(member)) continue;
      if (ts.isClassStaticBlockDeclaration(member)) {
        fail(member, `static blocks of \`${c.name?.text}\` are not supported yet`);
        continue;
      }
      for (const decorator of (ts.getDecorators(member) ?? []).filter((d) => !inert(d))) {
        const call = ts.isCallExpression(decorator.expression) ? decorator.expression : null;
        if (!packageExport(checker, call ? call.expression : decorator.expression, ['class-validator'])) {
          fail(decorator, `\`@${(call ? call.expression : decorator.expression).getText()}\` is not supported yet on a class created with \`new\` that extends another one`, Code.DECORATOR);
        }
      }
      const property = member.name && (ts.isIdentifier(member.name) || ts.isStringLiteral(member.name)) ? member.name.text : null;
      if (property === null) fail(member.name ?? member, 'computed and private member names are not supported yet');
      else if (ts.isPropertyDeclaration(member)) fields.add(property);
      else if (ts.isGetAccessorDeclaration(member) && member.body) getters.set(property, member);
      else if (ts.isSetAccessorDeclaration(member)) fail(member, `setters of \`${c.name?.text}\` are not supported yet`);
      else if (!ts.isGetAccessorDeclaration(member)) fail(member, `methods of \`${c.name?.text}\` are not supported yet: \`${name}\` is created with \`new\` in translated code`);
    }
  }
  for (const field of fields) {
    if (getters.has(field)) fail(getters.get(field), `\`${field}\` is both a field and a getter in the classes of \`${name}\`, which is not supported`);
  }
  const entityCompiler = (bodies) => {
    const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
    compiler.entity = true;
    compiler.assigned = new Set(bodies.flatMap((body) => [...assignedSymbols(checker, body)]));
    return compiler;
  };
  const entity = { id, name, source: bag.source(declaration), defineFields: definesFields(program), fields: [], params: [], constructor: [], getters: [], exposed: [], excluded: [], transforms: [] };
  const compiler = entityCompiler(chain.map((c) => constructorOf(c)?.body));
  const first = [...chain].reverse().find(constructorOf);
  for (const parameter of first ? constructorOf(first).parameters : []) {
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
  if (!ok) return null;
  const body = compiler.run(bag, () =>
    constructionStatements(compiler, chain, {
      defineFields: entity.defineFields,
      fieldStatement: (property, value) => ({ kind: 'expression', value: { kind: 'assign', target: { kind: 'member', object: { kind: 'this' }, property }, op: '=', value } }),
      skipField: (member) => (ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.DeclareKeyword),
    }),
  );
  if (!body) return null;
  entity.constructor = body;
  for (const [property, member] of getters) {
    const getter = entityCompiler([member.body]);
    const statements = getter.run(bag, () => getter.statements(member.body.statements));
    if (!statements) return null;
    entity.getters.push({ name: property, body: statements });
  }
  return entity;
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

/**
 * A method of `classDeclaration` with a body, by name: its own, or (given the checker)
 * the nearest one of the classes of the application it extends.
 */
export function findMethod(classDeclaration, name, checker = null) {
  for (let current = classDeclaration; current; ) {
    const found = current.members.find(
      (member) =>
        ts.isMethodDeclaration(member) &&
        member.body &&
        ts.isIdentifier(member.name) &&
        member.name.text === name &&
        !(ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword),
    );
    if (found) return found;
    const clause = current.heritageClauses?.find((c) => c.token === ts.SyntaxKind.ExtendsKeyword);
    const base = clause && unwrap(clause.types[0].expression);
    const next = checker && base && ts.isIdentifier(base) ? resolveSymbol(checker, base)?.declarations?.find(ts.isClassDeclaration) : null;
    current = next && !isFromPackage(next) ? next : null;
  }
  return undefined;
}

const SUBSET_HELP =
  "nest-ultrafast translates `const`/`let` (with destructuring), `if`/`else`, `for`/`for...of`/`while`/`do...while` loops, `switch`, `try`/`catch`/`finally`, `return`, `throw new <HttpException>()`, `throw new Error()`, literals, templates, property reads (also `?.`) and assignments, arithmetic and comparisons, `typeof`, `instanceof`, `== null`, array spreads, `this.field`, `this.method()`, `this.provider.method()`, `await`, and calls of JavaScript's standard library: string, number and `Math` functions, `Date`, `Map`/`Set` and their iteration, array methods with arrow callbacks (`map`, `filter`, `reduce`, `sort`, ...), `Object.keys`/`values`/`entries`/`fromEntries`, `JSON.parse`/`stringify`, `Promise.all`/`allSettled`/`race`/`resolve`, `console.log()`, and Node's `Buffer`, `node:path`, `process.cwd()`, `URL`/`URLSearchParams` and `createHash`/`createHmac`/`randomBytes`/`randomUUID` of `node:crypto`; regular expressions and locale-dependent (`Intl`, `toLocale*`) methods are not translated yet";
const PROMISE_HELP =
  'a promise can be awaited, returned (from an async method, a method typed to return a promise, or a route handler), or passed to `Promise.all([...])`/`Promise.resolve()`; a promise left alone may reject unhandled, which crashes Node and which nest-ultrafast does not reproduce (cron\'s `job.stop()` and `job.fireOnTick()`, whose promises never reject, may stand alone as a statement)';
const THIS_USE = '`this` can only be used as `this.field`, `this.method()` or `this.provider.method()`';
const LOGGER_HELP =
  'a `Logger` of @nestjs/common is supported as a field `logger = new Logger(context)` (the context `X.name` of a class, a literal or a `const`; the options `{ timestamp: true }` or `false`) whose `log`, `error`, `warn`, `debug`, `verbose` and `fatal` lines a method writes (`this.logger.log(...)`), and as the static `Logger.log(...)`; their arguments may be strings (template literals too), numbers, booleans, `null` or `undefined`, a caught error (`this.logger.error(message, e)`) or its stack (`this.logger.error(message, e.stack)`), not objects';
const THIS_HELP = 'M2 translates class fields, method calls on `this` and method calls on injected providers';
const STREAM_HELP =
  'around the message handlers of a gateway, nest-ultrafast supports the Observables `of(...values)`, `from(value)`, `interval(ms)`, `timer(ms)` and `EMPTY`, `next.handle()` of an interceptor, and `.pipe()` with `map`, `filter`, `take` and `tap`, returned where they are made';
const EXCEPTION_FACTORY_HELP = 'write `exceptionFactory: (errors) => new WsException(...)`, or another exception that `throw new X(...)` can throw here';
const THROW_HELP = 'throw one of the HttpException classes of @nestjs/common (`throw new NotFoundException()`), `new Error(message)` with a string message, or a caught error again (`throw e`)';
const CATCH_HELP =
  'a caught error can be thrown again (`throw e`), tested with `instanceof` (an HttpException class, `Error`, `TypeError`, ...), read with `e.message`, `e.name`, `String(e)`, `` `${e}` `` and `e.toString()` (exact for an HttpException, an error of the application and the errors of a ported package such as jsonwebtoken; a request that reads the text of another error, such as a `TypeError` of V8, answers a 500 and logs why), with `e.getStatus()` and `e.getResponse()` where it is an HttpException, and printed by `console` and `Logger` (`this.logger.error(message, e)`, `this.logger.error(message, e.stack)`), without V8\'s stack frames';
const CAUGHT_USES =
  'it can be thrown again (`throw e`), tested with `instanceof`, read with `message`, `name`, `String(e)`, `` `${e}` `` and `toString()` (and `getStatus()`, `getResponse()` where it is an HttpException), and printed by `console` and `Logger`; other uses (other properties, passing it to a function or storing it) are not supported yet';
/** JavaScript's standard error classes, which `throw new` and `instanceof` support. */
const ERROR_CLASSES = new Set(['Error', 'TypeError', 'RangeError', 'SyntaxError', 'ReferenceError', 'URIError', 'EvalError']);
const ENHANCER_HELP =
  'guards and interceptors may use `context.switchToHttp().getRequest()` (its properties), `context.getHandler()`/`context.getClass()` with `Reflector` `get`/`getAllAndOverride`/`getAllAndMerge` or `.name`';
const ENTITY_HELP =
  'a class that translated code creates with `new` has fields, a constructor (assignments, `Object.assign(this, ...)`), getters, and the class-transformer decorators `@Exclude()`, `@Expose()` and `@Transform()`';
const PARAM_FACTORY_HELP =
  'a parameter decorator made with `createParamDecorator((data, ctx) => ...)` may use `ctx.switchToHttp().getRequest()` (its properties), `data` (also as a key: `user[data]`) and the rest of the method subset; it runs once per request and gets no `this`';
const RX_HELP = '`intercept()` may return `next.handle()` or `next.handle().pipe(...)` with the RxJS operators `map` and `tap`';
const SSE_HELP =
  'an `@Sse()` handler returns an Observable of RxJS built from `interval(ms)`, `timer(ms)`, `of(...values)`, `from(value)` or `EMPTY`, optionally with `.pipe(...)` and the operators `map`, `filter`, `take` and `tap`';
/** The RxJS functions an `@Sse()` handler's Observable may start from (M20). */
const RX_SOURCES = new Set(['interval', 'timer', 'of', 'from']);
const CLASS_HELP =
  'classes may have fields, methods, getters, a constructor body (assignments, calls on injected providers), static fields (`Cls.count`) and static methods (`Cls.create()`), and extend another class of the application';
const MODULE_HELP =
  'methods may read module-level `const`s (literals, objects, arrays, values computed from other `const`s), `enum`s (also the enums of @nestjs/common such as `HttpStatus`) and call top-level functions (`function f() {}`, `const f = () => ...`) of the application, which are read like methods without `this`';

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

const PATTERN_HELP =
  'nest-ultrafast translates object patterns (`{ a, b: c, d = 1, ...rest }`, nested) and array patterns (`[a, , b = 2, ...rest]`) of arrays, strings, `Map`s, `Set`s and their iterators in `const`/`let`, `for...of` and parameters; a default applies when the value is `undefined`';

/**
 * Arrays, tuples, strings, the lib's `Map`, `Set` and their iterators (or `any`/`unknown`,
 * which can only hold such iterables here).
 */
function isIterableType(checker, type, program) {
  type = checker.getNonNullableType(type);
  const parts = type.isUnion() ? type.types : [type];
  return parts.every(
    (t) =>
      t.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown | ts.TypeFlags.StringLike | ts.TypeFlags.Never) ||
      checker.isArrayType(t) ||
      checker.isTupleType(t) ||
      isCollectionType(program, t),
  );
}

/** Whether every value of `type` is an array, a tuple or a string (whose iteration reads by index). */
function isArrayOrStringType(checker, type) {
  type = checker.getNonNullableType(type);
  const parts = type.isUnion() ? type.types : [type];
  return parts.every((t) => t.flags & (ts.TypeFlags.StringLike | ts.TypeFlags.Never) || checker.isArrayType(t) || checker.isTupleType(t));
}

/**
 * How V8 prints the source of an expression in a `TypeError` (its call printer), for
 * the forms methods write: names, `this`, property chains (`o['a']` prints as `o.a`),
 * calls (`f(...)`), parenthesized binary operators; anything else is
 * `(intermediate value)`.
 */
function v8Text(node) {
  node = unwrap(node);
  if (node.flags & ts.NodeFlags.OptionalChain) return '(intermediate value)';
  if (ts.isIdentifier(node)) return node.text;
  switch (node.kind) {
    case ts.SyntaxKind.ThisKeyword:
      return 'this';
    case ts.SyntaxKind.NullKeyword:
      return 'null';
    case ts.SyntaxKind.TrueKeyword:
      return 'true';
    case ts.SyntaxKind.FalseKeyword:
      return 'false';
  }
  if (ts.isNumericLiteral(node)) return String(Number(node.text));
  if (ts.isPropertyAccessExpression(node)) return `${v8Text(node.expression)}.${node.name.text}`;
  if (ts.isElementAccessExpression(node)) {
    const key = unwrap(node.argumentExpression);
    if (ts.isStringLiteral(key) || ts.isNoSubstitutionTemplateLiteral(key)) return `${v8Text(node.expression)}.${key.text}`;
    return `${v8Text(node.expression)}[${v8Text(key)}]`;
  }
  if (ts.isCallExpression(node)) return `${v8Text(node.expression)}(...)`;
  if (ts.isBinaryExpression(node) && BINARY.has(node.operatorToken.kind)) {
    return `(${v8Text(node.left)} ${node.operatorToken.getText()} ${v8Text(node.right)})`;
  }
  if (ts.isConditionalExpression(node)) return '(intermediate value)(intermediate value)(intermediate value)';
  return '(intermediate value)';
}

/** V8's `TypeError` when `for...of` or a spread gets a value that is not iterable. */
function iterableMessage(node) {
  node = unwrap(node);
  if (ts.isCallExpression(node) && !(node.flags & ts.NodeFlags.OptionalChain)) {
    return `${v8Text(node.expression)} is not a function or its return value is not iterable`;
  }
  return `${v8Text(node)} is not iterable`;
}

/**
 * V8's `TypeError` when `const [a] = source` gets a value that is not iterable: the
 * source's text for a name, a literal, a call or `await`; null (V8 names the value's
 * type) for a property read and anything else.
 */
function arrayPatternMessage(node) {
  node = unwrap(node);
  if (ts.isCallExpression(node) && !(node.flags & ts.NodeFlags.OptionalChain)) return iterableMessage(node);
  if (ts.isAwaitExpression(node)) return '(intermediate value) is not iterable';
  if (ts.isIdentifier(node) || ts.isNumericLiteral(node) || [ts.SyntaxKind.NullKeyword, ts.SyntaxKind.TrueKeyword, ts.SyntaxKind.FalseKeyword].includes(node.kind)) {
    return `${v8Text(node)} is not iterable`;
  }
  return null;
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

/**
 * Whether `node` is Nest's application (`INestApplication`, `NestExpressApplication`, `NestFastifyApplication`, the
 * value `NestFactory.create()` resolves to, or `INestApplicationContext`, what
 * `NestFactory.createApplicationContext()` and `app.select()` resolve to), by its
 * declared type.
 */
export function isNestApplication(checker, node) {
  const type = checker.getNonNullableType(checker.getTypeAtLocation(node));
  const symbol = type.aliasSymbol ?? type.getSymbol();
  if (!symbol || !['INestApplication', 'NestExpressApplication', 'NestFastifyApplication', 'NestApplication', 'INestApplicationContext'].includes(symbol.name)) return false;
  return (symbol.declarations ?? []).some((d) => d.getSourceFile().fileName.split('\\').join('/').includes('/node_modules/@nestjs/'));
}

/**
 * Whether `node`'s declared type is Express's application (`Express`, `Application` of
 * `@types/express`): a parameter that `app.getHttpAdapter().getInstance()` is passed to.
 */
export function isExpressApplication(checker, node) {
  const type = checker.getNonNullableType(checker.getTypeAtLocation(node));
  const symbol = type.aliasSymbol ?? type.getSymbol();
  if (!symbol || !['Express', 'Application'].includes(symbol.name)) return false;
  return (symbol.declarations ?? []).some((d) => /\/node_modules\/@types\/express(-serve-static-core)?\//.test(d.getSourceFile().fileName.split('\\').join('/')));
}

/** `require.main === module` (or `!==`) of CommonJS's ambient names: the operator, else null. */
function requireMainTest(checker, node) {
  if (!ts.isBinaryExpression(node)) return null;
  const operator = { [ts.SyntaxKind.EqualsEqualsEqualsToken]: '===', [ts.SyntaxKind.EqualsEqualsToken]: '===', [ts.SyntaxKind.ExclamationEqualsEqualsToken]: '!==', [ts.SyntaxKind.ExclamationEqualsToken]: '!==' }[node.operatorToken.kind];
  if (!operator) return null;
  const ambient = (n, name) => ts.isIdentifier(n) && n.text === name && (resolveSymbol(checker, n)?.declarations ?? []).every(isAmbient);
  const requireMain = (n) => {
    n = unwrap(n);
    return ts.isPropertyAccessExpression(n) && n.name.text === 'main' && ambient(unwrap(n.expression), 'require');
  };
  const [left, right] = [unwrap(node.left), unwrap(node.right)];
  return (requireMain(left) && ambient(right, 'module')) || (requireMain(right) && ambient(left, 'module')) ? operator : null;
}

/** `app.get(...)`: how V8's messages print a call. */
function callText(node) {
  const call = ts.isAwaitExpression(node) ? unwrap(node.expression) : node;
  return ts.isCallExpression(call) ? `${call.expression.getText()}(...)` : node.getText();
}

function firstLineOf(node) {
  const text = node.getText().split('\n')[0].trim();
  return text.length > 60 ? `${text.slice(0, 57)}...` : text;
}

/**
 * A call of startup code the binary refuses for a known reason (M15): `process.on()`,
 * Sentry and OpenTelemetry setup, undici's `setGlobalDispatcher()`, worker threads and
 * cluster, dotenv and its relatives ([`envFileLoad`]). `{ at, message }`, or null.
 */
function startupRefusal(checker, program, node) {
  const env = envFileLoad(checker, node);
  if (env) return env;
  const callee = unwrap(node.expression);
  const target = ts.isPropertyAccessExpression(callee) ? unwrap(callee.expression) : callee;
  const name = ts.isPropertyAccessExpression(callee) ? callee.name.text : ts.isIdentifier(callee) ? callee.text : null;
  if (ts.isPropertyAccessExpression(callee) && ts.isIdentifier(target) && target.text === 'process') {
    const declared = (resolveSymbol(checker, target)?.declarations ?? []).some((d) => program.isSourceFileDefaultLibrary(d.getSourceFile()) || d.getSourceFile().fileName.includes('/node_modules/@types/node/'));
    if (declared && ['on', 'once', 'addListener', 'prependListener'].includes(name)) {
      return { at: node, message: `\`process.${name}()\` is not supported: the binary has no \`process\` events (\`unhandledRejection\`, \`uncaughtException\`, \`warning\`, signals other than \`app.enableShutdownHooks()\`'s), so the handler would never run` };
    }
  }
  // A chain on an export of @nestjs/swagger: `new DocumentBuilder().setTitle(..).build()`.
  let base = callee;
  while (ts.isPropertyAccessExpression(base) || ts.isCallExpression(base) || ts.isNewExpression(base)) base = unwrap(base.expression);
  if (ts.isIdentifier(base)) {
    const baseFile = (resolveSymbol(checker, base)?.declarations ?? [])[0]?.getSourceFile().fileName.split('\\').join('/') ?? '';
    if (baseFile.includes('/node_modules/@nestjs/swagger/')) {
      return { at: node, message: `\`${base.text}\` of @nestjs/swagger is not supported here: nest-ultrafast computes what \`SwaggerModule.setup()\` serves when the application is built, from the bootstrap function's own calls after \`NestFactory.create()\`` };
    }
  }
  const symbol = ts.isIdentifier(target) || ts.isPropertyAccessExpression(target) ? resolveSymbol(checker, ts.isIdentifier(target) ? target : target.name) : null;
  const file = (symbol?.declarations ?? [])[0]?.getSourceFile().fileName.split('\\').join('/') ?? '';
  const pkg = /\/node_modules\/((?:@[^/]+\/)?[^/]+)\//.exec(file)?.[1] ?? null;
  if (!pkg) return null;
  if (pkg.startsWith('@sentry/') || pkg.startsWith('@opentelemetry/')) {
    return { at: node, message: `\`${firstLineOf(node)}\` (${pkg}) is not supported: error tracking and tracing set up hooks into Node's modules and I/O, which the binary does not have` };
  }
  if (pkg === 'undici' && name === 'setGlobalDispatcher') {
    return { at: node, message: "undici's `setGlobalDispatcher()` is not supported: it replaces Node's HTTP client, which the binary does not have" };
  }
  if (pkg === '@types/node' && /\/(worker_threads|cluster)\.d\.ts$/.test(file)) {
    return { at: node, message: 'worker threads and cluster are not supported: the binary is one process with its own threads' };
  }
  return null;
}

/**
 * The packages that load env files into `process.env` (or write it), with the exports
 * that do. Their other exports (dotenv's `parse()`) only compute a value: reached by
 * translated code they are a package's code (NU0010), unreached they change nothing.
 */
const ENV_FILE_LOADERS = new Map([
  ['dotenv', new Set(['config', 'configDotenv', 'populate', '_configVault'])],
  ['dotenv-expand', new Set(['expand'])],
  ['dotenv-flow', new Set(['config', 'load', 'unload'])],
  ['@dotenvx/dotenvx', new Set(['config', 'set'])],
]);

/** The entry points whose loading loads the env files: `dotenv/config` and the like. */
const ENV_FILE_ENTRY = /^(dotenv|dotenv-expand|dotenv-flow|@dotenvx\/dotenvx)\/config(\.js)?$/;

const ENV_FILES_SUPPORTED = 'env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application';

/** The package a declaration is in (`@types/x__y` read as `@x/y`), or null. */
function packageOfDeclaration(declaration) {
  const file = declaration?.getSourceFile().fileName.split('\\').join('/') ?? '';
  const pkg = /.*\/node_modules\/((?:@[^/]+\/)?[^/]+)\//.exec(file)?.[1] ?? null;
  if (!pkg?.startsWith('@types/')) return pkg;
  const name = pkg.slice('@types/'.length);
  return name.includes('__') ? `@${name.replace('__', '/')}` : name;
}

/**
 * Code that loads env files into `process.env` the way the binary does not (dotenv
 * and its relatives, outside `ConfigModule.forRoot()`): `{ at, message }`, or null.
 * `node` is an import, a call, or a reference to a loader or to such a package's module
 * object.
 */
function envFileLoad(checker, node) {
  const refuse = (at, shown, pkg, what = 'it loads env files into `process.env`') => ({ at, message: `${shown} is not supported yet: ${what}, and the binary does not run ${pkg}; ${ENV_FILES_SUPPORTED}` });
  // `import 'dotenv/config'`, `export * from 'dotenv/config'`, `import x = require('dotenv/config')`.
  const specifier = ts.isImportDeclaration(node) || ts.isExportDeclaration(node)
    ? node.moduleSpecifier
    : ts.isImportEqualsDeclaration(node) && ts.isExternalModuleReference(node.moduleReference)
      ? node.moduleReference.expression
      : null;
  if (specifier && ts.isStringLiteral(specifier) && ENV_FILE_ENTRY.test(specifier.text) && !node.isTypeOnly && !node.importClause?.isTypeOnly) {
    return refuse(node, `\`import '${specifier.text}'\``, specifier.text.split('/config')[0], 'it loads env files into `process.env` when its file loads');
  }
  if (ts.isCallExpression(node)) {
    const callee = unwrap(node.expression);
    const argument = stringLiteral(node.arguments[0]);
    const required = callee.kind === ts.SyntaxKind.ImportKeyword ? 'import' : ts.isIdentifier(callee) && callee.text === 'require' ? 'require' : null;
    if (required && argument !== null) {
      if (ENV_FILE_ENTRY.test(argument)) return refuse(node, `\`${required}('${argument}')\``, argument.split('/config')[0]);
      // `require('dotenv')` is untyped (`any`): what is done with it cannot be followed.
      const pkg = [...ENV_FILE_LOADERS.keys()].find((name) => argument === name || argument.startsWith(`${name}/`));
      if (pkg && required === 'require') return refuse(node, `\`require('${argument}')\``, pkg, 'what it returns is untyped, so nest-ultrafast cannot tell whether it loads env files into `process.env`');
    }
    const loader = envFileLoader(checker, callee);
    if (loader) return refuse(node, loader.shown(`${firstLineOf(callee)}()`, '()'), loader.pkg, loader.what);
    return null;
  }
  if (ts.isPropertyAccessExpression(node) || ts.isIdentifier(node)) {
    const loader = envFileLoader(checker, node);
    if (loader) return refuse(node, loader.shown(firstLineOf(node), ''), loader.pkg, loader.what);
    // `dotenv` itself (a namespace or default import) other than as `dotenv.member`.
    if (ts.isIdentifier(node) && !(ts.isPropertyAccessExpression(node.parent) && node.parent.expression === node)) {
      const symbol = resolveSymbol(checker, node);
      const declaration = symbol?.declarations?.[0];
      const pkg = declaration && ts.isSourceFile(declaration) ? packageOfDeclaration(declaration) : null;
      if (pkg && ENV_FILE_LOADERS.has(pkg)) return refuse(node, `\`${node.text}\` (the module ${pkg}) as a value`, pkg, 'nest-ultrafast cannot tell whether it loads env files into `process.env` through it');
    }
  }
  return null;
}

/** A reference (`dotenv.config`, `config`, `loadEnv`) to a loader of [`ENV_FILE_LOADERS`], or null. */
function envFileLoader(checker, node) {
  if (!ts.isIdentifier(node) && !ts.isPropertyAccessExpression(node)) return null;
  const symbol = resolveSymbol(checker, node);
  const pkg = packageOfDeclaration(symbol?.declarations?.[0]);
  const name = symbol?.name;
  if (!pkg || !ENV_FILE_LOADERS.get(pkg)?.has(name)) return null;
  const local = ts.isIdentifier(node) ? node.text : node.name.text;
  const what = name === 'populate' || name === 'expand' || name === 'set' ? 'it writes values into `process.env`' : name === 'unload' ? 'it deletes values from `process.env`' : 'it loads env files into `process.env`';
  return { pkg, what, shown: (text, call) => (local === name ? `\`${text}\`` : `\`${text}\` (\`${name}${call}\` of ${pkg})`) };
}

/** The files a package loads in Node at run time (TypeORM's migrations glob), per program. */
const packageLoads = new WeakMap();

/** Records that a package loads `file` when the application runs in Node ([`checkEnvFileLoads`]). */
export function loadedByPackage(program, file) {
  if (!packageLoads.has(program)) packageLoads.set(program, new Set());
  packageLoads.get(program).add(file);
}

/**
 * Every load of env files in the application's code that Node runs (the files it loads
 * through the entry file's imports, and those a package loads, TypeORM's migrations
 * glob), with dotenv or its relatives, at the top level of a file or inside functions
 * and classes: NU0006, located (the binary does not run them, so `process.env` would
 * differ). Runs after the code is compiled: a call the compiler refused already
 * ([`startupRefusal`]) is reported once.
 */
export function checkEnvFileLoads(project, bag) {
  const { checker } = project;
  const key = (code, file, line, column, message) => `${code} ${file}:${line}:${column} ${message}`;
  const reported = new Set(bag.items.map((d) => key(d.code, d.file, d.line, d.column, d.message)));
  for (const file of filesNodeLoads(project)) {
    const visit = (node) => {
      // Types, and the names an import or export binds (their uses are what run).
      if (ts.isTypeNode(node) || ts.isImportClause(node) || ts.isImportSpecifier(node) || ts.isExportSpecifier(node) || ts.isNamespaceImport(node)) return;
      if (ts.isImportEqualsDeclaration(node) && !ts.isExternalModuleReference(node.moduleReference)) return;
      const refused = envFileLoad(checker, node);
      if (refused) {
        const { file: at, line, column } = bag.source(refused.at);
        const id = key(Code.BOOTSTRAP, at, line, column, refused.message);
        if (!reported.has(id)) {
          reported.add(id);
          bag.at(refused.at, Code.BOOTSTRAP, refused.message);
        }
        // A call's callee and an import's specifier are part of what was reported.
        if (ts.isCallExpression(node)) node.arguments.forEach(visit);
        return;
      }
      if (ts.isImportEqualsDeclaration(node)) return;
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
}

/**
 * The application's files that Node runs: those the entry file's imports reach (the load
 * order of `loadorder.mjs`; every file when it is unknown) and those a package loads
 * ([`loadedByPackage`]).
 */
export function filesNodeLoads(project) {
  const { program } = project;
  const loads = project.loads ?? null;
  return program.getSourceFiles().filter((file) => {
    if (file.isDeclarationFile || program.isSourceFileFromExternalLibrary(file) || file.fileName.split(path.sep).join('/').includes('/node_modules/')) return false;
    return !loads || loads.bodyStart.has(file) || Boolean(packageLoads.get(program)?.has(file));
  });
}

const MODULE_CODE_TAIL = 'Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet';
const MODULE_CODE_HELP =
  'the binary runs the entry file\'s top-level code, and of the other files only the module-level values that translated code reads (`const`s, `enum`s, static fields, in Node\'s order); move code that must run at startup into the entry file, a provider\'s constructor or `onModuleInit()`';
const MODULE_CODE_TAIL_USING =
  'at the top level of a file is not supported yet: Node calls its value\'s `[Symbol.dispose]()` when the file has loaded, and the binary does not run the module-level statements of files other than the entry file yet';
const PACKAGE_DECORATOR_TAIL = 'and the binary does not run that code then: of a package\'s decorators it computes only the arguments it translates, when the application starts';
const UNKNOWN_DECORATOR_TAIL = 'and the binary cannot tell where this decorator comes from (the application or a package), so it does not run it';
const STATIC_BLOCK_TAIL = 'Node runs it when the class is defined, and the binary does not run static blocks yet';
const ENTRY_CONST = (name) =>
  `\`${name}\` is a \`const\` the entry file computes with or after a top-level \`await\`: only the entry file's own statements can read it here, not a function, a class or another file (pass it as an argument)`;
const MODULE_AWAIT = '`await` in the initializer of a module-level value is not supported yet: Node waits for it while the file loads (top-level `await` of an ES module), and the binary computes module-level values without waiting';
const CLASS_PART_TAIL = (what) => `Node computes it when the class is defined, which ${what}, and the binary does not run it`;
const DECORATOR_TAIL =
  'and the binary does not run the code of the application\'s decorators: it reads the metadata of Nest\'s decorators and of those made with `SetMetadata()`, `applyDecorators()`, `createParamDecorator()` or `Reflector.createDecorator()`';
// decorators/core/apply-decorators.js: from this @nestjs/common release on, the decorator
// `applyDecorators()` returns hands on what the class, method and accessor decorators it
// applies return, as TypeScript does; before, it drops it.
const APPLY_DECORATORS_RESULTS = '12.6.1';
// What Node does with the value an application's decorator returns (TypeScript's `__decorate`).
const DECORATOR_RESULT = (node, owner, { what, applied }) => {
  const from = applied ? `${what ? ', ' : ''}from a decorator that \`applyDecorators()\` applies, which returns their results from @nestjs/common ${APPLY_DECORATORS_RESULTS} on` : '';
  const value = what || from ? ` (${what ?? ''}${from})` : '';
  if (ts.isClassLike(node)) return `Node replaces the class \`${owner}\` with the value this decorator can return${value}`;
  const kind = ts.isMethodDeclaration(node) ? 'method' : ts.isAccessor(node) ? 'accessor' : 'property';
  return `Node defines the ${kind} \`${firstLineOf(node.name)}\` of \`${owner}\` with the property descriptor this decorator can return${value}`;
};

/**
 * The top-level code of the files Node runs other than the entry file (whose top level
 * runs as code, [`compileEntry`]) that the binary would neither run nor refuse: NU0004,
 * located. Node runs every top-level statement of a file when the file loads; the binary
 * evaluates only the module-level values that translated code reads ([`compileEntities`],
 * in Node's order). Refused:
 *
 * - a statement other than an import or export of bindings, a type, a `declare`, a
 *   function, class or `enum` declaration, a variable statement, an `export default` of a
 *   value without effects (and an expression statement without one: `'use strict'`, `x`);
 * - with `compiled` (after [`compileEntities`]): a module-level variable translated code
 *   does not read whose initializer, or a default or computed key of whose binding
 *   pattern, has an effect ([`moduleEffect`]), or waits (`await`);
 * - of every class the files define while they load, the entry file's too
 *   ([`classesDefinedOnLoad`]): a `static {}` block with an effect, (with `compiled`) a
 *   static field translated code does not read whose initializer has an effect, and its
 *   decorators, `extends` expression and computed names with an effect, and the
 *   application's class and member decorators that can return a value Node puts in place
 *   of what they decorate ([`decoratorResult`]); and the members of an `enum` with an effect.
 *   Node runs all of these when the class or enum is defined;
 * - a top-level `using` declaration (Node disposes of its value when the file has loaded).
 *
 * "An effect" is DEFAULT-DENY ([`LoadTime`]): such code passes only when every node of it
 * is in an explicit pure grammar, with callees and decorators resolved by their symbols. A
 * package's call is left alone (a Known difference: one nothing reads changes nothing that
 * is visible, in the packages measured).
 *
 * A statement or declaration that holds a diagnostic already (dotenv's NU0006, a
 * package's NU0010) is not reported again.
 */
export function checkModuleStatements(project, bag, { compiled = false } = {}) {
  const { checker, program } = project;
  if (!project.loads) return;
  const reported = new Map();
  for (const d of bag.items) {
    if (!reported.has(d.file)) reported.set(d.file, []);
    reported.get(d.file).push([d.line, d.column]);
  }
  // Whether a diagnostic is inside `node` already.
  const holds = (node) => {
    const file = node.getSourceFile();
    const at = reported.get(bag.relative(file.fileName)) ?? [];
    const start = file.getLineAndCharacterOfPosition(node.getStart(file));
    const end = file.getLineAndCharacterOfPosition(node.getEnd());
    const cmp = ([l1, c1], [l2, c2]) => l1 - l2 || c1 - c2;
    return at.some((p) => cmp(p, [start.line + 1, start.character + 1]) >= 0 && cmp(p, [end.line + 1, end.character + 1]) <= 0);
  };
  const report = (node, at, message, help = MODULE_CODE_HELP) => {
    if (holds(node)) return;
    bag.at(at, Code.HANDLER_BODY, message, { help });
  };
  // With diagnostics already, code that reads a value may be what was refused: a value
  // the application's code names is reported once that code compiles.
  const incomplete = bag.hasErrors();
  const unread = [];
  const unreadVariable = (declaration) => {
    // A `const` of a dynamic module the modules import is read by the module graph
    // (collect.mjs `dynamicModule`), which the binary computes.
    if (!compiled || !declaration.initializer || scopeIds.has(declaration) || project.dynamicModuleConsts?.has(declaration)) return;
    const awaited = awaitIn(declaration.initializer) || awaitIn(declaration.name);
    if (awaited) return report(declaration, awaited, MODULE_AWAIT);
    const name = ts.isIdentifier(declaration.name) ? `\`${declaration.name.text}\`` : `\`${firstLineOf(declaration.name)}\``;
    const effect = moduleEffect(checker, program, declaration.initializer);
    // A binding pattern's defaults (and computed keys) run while the value is destructured.
    const pattern = !effect && new LoadTime(checker, program).bindingDefaults(declaration.name);
    if (pattern) {
      const at = pattern.at ?? declaration;
      const element = ts.findAncestor(at, ts.isBindingElement);
      const part = element?.initializer && at.pos >= element.initializer.pos && at.end <= element.initializer.end ? `running the default \`${firstLineOf(element.initializer)}\` of its pattern when that member is \`undefined\`` : `computing the key \`${firstLineOf(element?.propertyName ?? declaration.name)}\` of its pattern`;
      unread.push([declaration, () => report(declaration, at, `${name} is not supported yet: Node destructures it when its file loads, ${part}, which ${pattern.what}, and the binary computes only the module-level values that translated code reads, which ${name} is not`)]);
    }
    if (!effect) return;
    unread.push([declaration, () => report(declaration, effect.at, `${name} is not supported yet: Node computes it when its file loads, which ${effect.what}, and the binary computes only the module-level values that translated code reads, which ${name} is not`)]);
  };
  const visitStatements = (statements) => {
    for (const statement of statements) {
      if (ts.isVariableStatement(statement)) {
        // `using`: Node calls the value's `[Symbol.dispose]()` when the file has loaded.
        if (isUsing(statement.declarationList)) report(statement, statement, `the \`using\` declaration of \`${firstLineOf(statement.declarationList.declarations[0]?.name ?? statement)}\` ${MODULE_CODE_TAIL_USING}`);
        else if (!isAmbient(statement)) statement.declarationList.declarations.forEach(unreadVariable);
        continue;
      }
      if (ts.isModuleDeclaration(statement)) {
        // A `namespace` runs its statements where it is written; `namespace A.B { }` nests
        // `B` as the body of `A` (any depth), and only a `declare namespace` runs nothing.
        let body = statement.body;
        while (body && ts.isModuleDeclaration(body)) body = body.body;
        if (!isAmbient(statement) && body && ts.isModuleBlock(body)) visitStatements(body.statements);
        continue;
      }
      if (ts.isEnumDeclaration(statement)) {
        // Node computes every member when the enum is defined; the binary only constant ones.
        if (isAmbient(statement) || statement.modifiers?.some((m) => m.kind === ts.SyntaxKind.ConstKeyword)) continue;
        for (const member of statement.members) {
          const effect = member.initializer && definitionEffect(checker, program, member.initializer);
          if (effect) report(member, effect.at, `\`${statement.name.text}.${firstLineOf(member.name)}\` is not supported yet: Node computes this enum member when its file loads, which ${effect.what}, and the binary computes only the members of an enum that are constants`);
        }
        continue;
      }
      if (ts.isExportAssignment(statement)) {
        const awaited = awaitIn(statement.expression);
        const effect = !awaited && moduleEffect(checker, program, statement.expression);
        if (awaited) report(statement, awaited, MODULE_AWAIT);
        else if (effect) report(statement, effect.at, `\`${statement.isExportEquals ? 'export =' : 'export default'}\` of a value whose computation ${effect.what} is not supported yet: ${MODULE_CODE_TAIL}`);
        continue;
      }
      // CommonJS's export (`module.exports = { a, b }` in a `.cjs` file): like `export =`.
      const exported = commonJsExport(checker, statement);
      if (exported) {
        const awaited = awaitIn(exported.value);
        const effect = !awaited && moduleEffect(checker, program, exported.value);
        if (awaited) report(statement, awaited, MODULE_AWAIT);
        else if (effect) report(statement, effect.at, `\`${exported.target}\` of a value whose computation ${effect.what} is not supported yet: ${MODULE_CODE_TAIL}`);
        continue;
      }
      const kind = moduleStatementKind(statement);
      if (kind) report(statement, statement, `${kind} at the top level of a file is not supported yet: ${MODULE_CODE_TAIL}`);
    }
  };
  // A class's static field initializers and `static {}` blocks run when the class is
  // defined (the entry file's classes too): a static field translated code reads is
  // computed like a module-level value; the others, and the blocks, the binary leaves out.
  const visitStatics = (cls) => {
    // Node's name of the class: `export default class {}` is `default`.
    const isDefault = (ts.canHaveModifiers(cls) ? ts.getModifiers(cls) ?? [] : []).some((m) => m.kind === ts.SyntaxKind.DefaultKeyword);
    const owner = cls.name?.text ?? ((ts.isVariableDeclaration(cls.parent) || ts.isPropertyDeclaration(cls.parent) || ts.isPropertyAssignment(cls.parent)) && ts.isIdentifier(cls.parent.name) ? cls.parent.name.text : isDefault ? 'default' : '(anonymous class)');
    for (const member of cls.members) {
      if (ts.isClassStaticBlockDeclaration(member)) {
        if (staticBlockEffect(checker, program, member)) report(member, member, `the static block of \`${owner}\` is not supported yet: ${STATIC_BLOCK_TAIL}`);
        continue;
      }
      if (!compiled || !ts.isPropertyDeclaration(member) || !isStaticMember(member) || !member.initializer || scopeIds.has(member)) continue;
      const effect = moduleEffect(checker, program, member.initializer);
      if (!effect) continue;
      const name = `\`${owner}.${firstLineOf(member.name)}\``;
      unread.push([member, () => report(member, effect.at, `${name} is not supported yet: Node computes this static field when the class is defined, which ${effect.what}, and the binary computes only the static fields that translated code reads, which ${name} is not`)]);
    }
    visitDefinition(cls, owner);
  };
  // What else runs when a class is defined: its `extends` expression, computed member
  // names and decorators (of the class, its members and their parameters).
  const visitDefinition = (cls, owner) => {
    for (const clause of cls.heritageClauses ?? []) {
      if (clause.token !== ts.SyntaxKind.ExtendsKeyword) continue;
      for (const type of clause.types) {
        const effect = definitionEffect(checker, program, type.expression);
        if (effect) report(type, effect.at, `the \`extends\` clause of \`${owner}\` is not supported yet: ${CLASS_PART_TAIL(effect.what)}`);
      }
    }
    for (const member of cls.members) {
      if (!member.name || !ts.isComputedPropertyName(member.name)) continue;
      const effect = definitionEffect(checker, program, member.name.expression);
      if (effect) report(member.name, effect.at, `the computed name \`${firstLineOf(member.name)}\` of \`${owner}\` is not supported yet: ${CLASS_PART_TAIL(effect.what)}`);
    }
    const decorated = [cls, ...cls.members, ...cls.members.flatMap((member) => (ts.isFunctionLike(member) ? [...member.parameters] : []))];
    for (const node of decorated) {
      for (const decorator of ts.canHaveDecorators(node) ? ts.getDecorators(node) ?? [] : []) {
        const effect = decoratorEffect(checker, program, decorator);
        const text = ts.isCallExpression(unwrap(decorator.expression)) ? `@${firstLineOf(unwrap(decorator.expression).expression)}()` : `@${firstLineOf(decorator.expression)}`;
        if (!effect) {
          // TypeScript's `__param` drops what a parameter decorator returns.
          // `applyDecorators()` hands on the results of a class's and a method's or accessor's.
          const result = !ts.isParameter(node) && decoratorResult(checker, program, decorator, { applied: !ts.isPropertyDeclaration(node) });
          if (result && !(result.fn && holds(result.fn))) report(decorator, decorator, `\`${text}\` is not supported yet: ${DECORATOR_RESULT(node, owner, result)}, and the binary does not run the application's decorators`);
          continue;
        }
        if (effect.fn && holds(effect.fn)) continue;
        if (effect.app) report(decorator, decorator, `\`${text}\` is not supported yet: Node calls this decorator when \`${owner}\` is defined, which ${effect.what}, ${DECORATOR_TAIL}`);
        else if (effect.ofPackage) report(decorator, decorator, `\`${text}\` is not supported yet: Node computes and applies this decorator of a package when \`${owner}\` is defined, which ${effect.what}, ${PACKAGE_DECORATOR_TAIL}`);
        else report(decorator, decorator, `\`@${firstLineOf(decorator.expression)}\` is not supported yet: Node computes and applies this decorator when \`${owner}\` is defined, which ${effect.what}, ${UNKNOWN_DECORATOR_TAIL}`);
      }
    }
  };
  for (const file of filesNodeLoads(project)) {
    if (/\.json$/i.test(file.fileName)) continue;
    if (file !== project.entryFile) visitStatements(file.statements);
    classesDefinedOnLoad(file).forEach(visitStatics);
  }
  const named = incomplete && unread.length > 0 ? namedElsewhere(project, unread.map(([declaration]) => declaration)) : new Set();
  for (const [declaration, refuse] of unread) if (!named.has(declaration)) refuse();
}

/**
 * Which of the module-level `declarations` the code of the files Node loads names
 * outside their own declaration (imports and exports of the name aside).
 */
function namedElsewhere(project, declarations) {
  const { checker } = project;
  const wanted = new Set(declarations);
  const names = new Set();
  const collect = (name) => (ts.isIdentifier(name) ? names.add(name.text) : name.elements?.forEach((e) => !ts.isOmittedExpression(e) && collect(e.name)));
  declarations.forEach((d) => collect(d.name));
  const named = new Set();
  for (const file of filesNodeLoads(project)) {
    const visit = (node) => {
      if (ts.isIdentifier(node) && names.has(node.text)) {
        const parent = node.parent;
        if (ts.isImportSpecifier(parent) || ts.isExportSpecifier(parent) || ts.isImportClause(parent) || ts.isNamespaceImport(parent)) return;
        const symbol = ts.isShorthandPropertyAssignment(parent) && parent.name === node ? checker.getShorthandAssignmentValueSymbol(parent) : checker.getSymbolAtLocation(node);
        let declaration = (symbol && symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol)?.declarations?.[0];
        while (declaration && ts.isBindingElement(declaration)) declaration = ts.findAncestor(declaration, ts.isVariableDeclaration);
        if (declaration && wanted.has(declaration) && !(declaration.getSourceFile() === file && node.pos >= declaration.pos && node.end <= declaration.end)) named.add(declaration);
        return;
      }
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
  return named;
}

/**
 * `module.exports = value`, `module.exports.x = value` or `exports.x = value` of CommonJS's
 * ambient `module` and `exports`: `{ target, value }`, else null.
 */
function commonJsExport(checker, statement) {
  if (!ts.isExpressionStatement(statement)) return null;
  const expression = unwrap(statement.expression);
  if (!ts.isBinaryExpression(expression) || expression.operatorToken.kind !== ts.SyntaxKind.EqualsToken) return null;
  // In a `.js` file TypeScript binds these names to the file's own CommonJS symbols.
  const declares = (d) => ts.isVariableDeclaration(d) || ts.isParameter(d) || ts.isFunctionDeclaration(d) || ts.isClassDeclaration(d) || ts.isBindingElement(d) || ts.isImportClause(d) || ts.isImportSpecifier(d) || ts.isNamespaceImport(d) || ts.isImportEqualsDeclaration(d);
  const ambient = (node, name) => ts.isIdentifier(node) && node.text === name && !(resolveSymbol(checker, node)?.declarations ?? []).some((d) => declares(d) && !isAmbient(d));
  const left = unwrap(expression.left);
  if (!ts.isPropertyAccessExpression(left)) return null;
  const base = unwrap(left.expression);
  const moduleExports = (node) => ts.isPropertyAccessExpression(node) && node.name.text === 'exports' && ambient(unwrap(node.expression), 'module');
  if (moduleExports(left) || moduleExports(base) || ambient(base, 'exports')) return { target: firstLineOf(left), value: expression.right };
  return null;
}

/**
 * What a top-level statement is (`the call \`f()\``), when the binary would have to run it
 * and does not; null for one it does not need to run (declarations, imports and exports
 * of bindings, types, an expression without effects).
 */
function moduleStatementKind(statement) {
  if (
    ts.isImportDeclaration(statement) ||
    ts.isImportEqualsDeclaration(statement) ||
    ts.isExportDeclaration(statement) ||
    ts.isInterfaceDeclaration(statement) ||
    ts.isTypeAliasDeclaration(statement) ||
    ts.isFunctionDeclaration(statement) ||
    ts.isClassDeclaration(statement) ||
    ts.isEnumDeclaration(statement) ||
    ts.isEmptyStatement(statement) ||
    ts.isMissingDeclaration?.(statement) ||
    isAmbient(statement)
  ) {
    return null;
  }
  if (ts.isExpressionStatement(statement)) {
    const expression = unwrap(statement.expression);
    const inert = (node) => ts.isIdentifier(node) || ts.isLiteralExpression(node) || node.kind === ts.SyntaxKind.TrueKeyword || node.kind === ts.SyntaxKind.FalseKeyword || node.kind === ts.SyntaxKind.NullKeyword;
    if (inert(expression) || (ts.isVoidExpression(expression) && inert(unwrap(expression.expression)))) return null;
    if (ts.isCallExpression(expression)) {
      const callee = unwrap(expression.expression);
      if (ts.isArrowFunction(callee) || ts.isFunctionExpression(callee)) return 'the call of a function where it is written (`(() => ...)()`)';
      return `the call \`${firstLineOf(callee)}()\``;
    }
    if (ts.isAwaitExpression(expression)) return `the \`await\` of \`${firstLineOf(expression.expression)}\``;
    if (ts.isBinaryExpression(expression) && isAssignmentOperator(expression.operatorToken.kind)) return `the assignment to \`${firstLineOf(expression.left)}\``;
    if ((ts.isPrefixUnaryExpression(expression) || ts.isPostfixUnaryExpression(expression)) && UPDATE.has(expression.operator)) return `the update of \`${firstLineOf(expression.operand)}\``;
    if (ts.isDeleteExpression(expression)) return `the \`delete\` of \`${firstLineOf(expression.expression)}\``;
    if (ts.isNewExpression(expression)) return `\`new ${firstLineOf(expression.expression)}()\``;
    return `the expression statement \`${firstLineOf(statement)}\``;
  }
  const names = new Map([
    [ts.SyntaxKind.IfStatement, 'the `if` statement'],
    [ts.SyntaxKind.ForStatement, 'the `for` loop'],
    [ts.SyntaxKind.ForOfStatement, 'the `for...of` loop'],
    [ts.SyntaxKind.ForInStatement, 'the `for...in` loop'],
    [ts.SyntaxKind.WhileStatement, 'the `while` loop'],
    [ts.SyntaxKind.DoStatement, 'the `do...while` loop'],
    [ts.SyntaxKind.TryStatement, 'the `try` statement'],
    [ts.SyntaxKind.ThrowStatement, 'the `throw` statement'],
    [ts.SyntaxKind.SwitchStatement, 'the `switch` statement'],
    [ts.SyntaxKind.Block, 'the block'],
    [ts.SyntaxKind.LabeledStatement, 'the labeled statement'],
  ]);
  return names.get(statement.kind) ?? `the statement \`${firstLineOf(statement)}\``;
}

/** `process` methods that only read the process's state. */
const PROCESS_READS = new Set(['cwd', 'uptime', 'hrtime', 'memoryUsage', 'cpuUsage', 'resourceUsage', 'getuid', 'geteuid', 'getgid', 'getegid', 'getgroups', 'availableMemory', 'constrainedMemory']);

/** How deep load-time code follows the application's functions (deeper: the call is an effect). */
const FOLLOW_DEPTH = 4;

/** Array methods whose callback gets an element as its first parameter (`reduce`: second). */
const ELEMENT_PARAMETER = new Map([
  ...['every', 'filter', 'find', 'findIndex', 'findLast', 'findLastIndex', 'flatMap', 'forEach', 'map', 'some'].map((name) => [`Array.prototype.${name}`, [0]]),
  ['Array.prototype.reduce', [1]],
  ['Array.prototype.reduceRight', [1]],
  ['Array.prototype.sort', [0, 1]],
  ['Array.prototype.toSorted', [0, 1]],
]);

/** The `what` of code the pure grammar does not hold ([`LoadTime`]). */
const UNKNOWN = (text) => `evaluates \`${text}\` (the binary cannot tell that this has no effect)`;
const UNKNOWN_CALL = (text) => `calls \`${text}()\` (the binary cannot tell that this has no effect)`;

/** Built-ins that keep a function they are given without calling it (`util.promisify(fn)`). */
const KEEPS_FUNCTIONS = new Set(['util.promisify']);

/** `String` methods that may move the `lastIndex` of the regular expression they are given. */
const LAST_INDEX_METHODS = new Set(['String.prototype.replace', 'String.prototype.replaceAll', 'String.prototype.match']);

/** The flags of `fs.readFileSync()` that only read (`'r'`, and the synchronous `'rs'`/`'sr'`). */
const READ_FLAGS = new Set(['r', 'rs', 'sr']);

/** Array methods that do not change the array (nor call anything but the callbacks they get). */
const READ_METHODS = new Set(['at', 'concat', 'entries', 'every', 'filter', 'find', 'findIndex', 'findLast', 'findLastIndex', 'flat', 'flatMap', 'forEach', 'includes', 'indexOf', 'join', 'keys', 'lastIndexOf', 'map', 'reduce', 'reduceRight', 'slice', 'some', 'toReversed', 'toSorted', 'toSpliced', 'values', 'with']);

/** Whether `node` is assigned, updated or deleted where it is (a destructuring assignment's target too). */
function isWritten(node) {
  let target = node;
  for (;;) {
    while (target.parent && (ts.isParenthesizedExpression(target.parent) || ts.isNonNullExpression(target.parent))) target = target.parent;
    const parent = target.parent;
    if (!parent) return false;
    if (ts.isBinaryExpression(parent) && isAssignmentOperator(parent.operatorToken.kind)) return parent.left === target;
    if (ts.isDeleteExpression(parent) || ((ts.isPrefixUnaryExpression(parent) || ts.isPostfixUnaryExpression(parent)) && (parent.operator === ts.SyntaxKind.PlusPlusToken || parent.operator === ts.SyntaxKind.MinusMinusToken))) return true;
    if ((ts.isForOfStatement(parent) || ts.isForInStatement(parent)) && parent.initializer === target) return true;
    // Up through a pattern that may be a destructuring assignment's left side.
    if (ts.isArrayLiteralExpression(parent) || ts.isObjectLiteralExpression(parent) || ts.isSpreadElement(parent) || ts.isSpreadAssignment(parent) || (ts.isPropertyAssignment(parent) && parent.initializer === target) || ts.isShorthandPropertyAssignment(parent)) {
      target = parent;
      continue;
    }
    return false;
  }
}

/** Whether `declaration` is declared inside a function (or a `static {}` block), not at a module's top level. */
function isInFunction(declaration) {
  return Boolean(ts.findAncestor(declaration.parent, (n) => ts.isFunctionLike(n) || ts.isClassStaticBlockDeclaration(n)));
}

/** A package's module specifier (`lodash`, `@nestjs/common`), not a relative or absolute path. */
function isBareSpecifier(specifier) {
  return !/^[./]/.test(specifier) && !/^[a-z]:[\\/]/i.test(specifier);
}

/** [`classesDefinedOnLoad`] of each file, by file. */
const definedOnLoadCache = new WeakMap();

/** Whether `kind` is an assignment operator (`=`, `+=`, `*=`, `|=`, `||=`, `??=`, ...). */
function isAssignmentOperator(kind) {
  return kind >= ts.SyntaxKind.FirstAssignment && kind <= ts.SyntaxKind.LastAssignment;
}

const LOGICAL_ASSIGNMENT = new Set([ts.SyntaxKind.BarBarEqualsToken, ts.SyntaxKind.AmpersandAmpersandEqualsToken, ts.SyntaxKind.QuestionQuestionEqualsToken]);

/** Whether a variable statement declares with `using` or `await using`. */
function isUsing(declarationList) {
  const flags = declarationList.flags & ts.NodeFlags.BlockScoped;
  return flags === ts.NodeFlags.Using || flags === ts.NodeFlags.AwaitUsing;
}

/**
 * Code Node runs while a file loads or a class is defined and the binary does not run (an
 * unread module-level value or static field, a `static {}` block, a decorator, an
 * `extends` expression, a computed name, an enum member): DEFAULT-DENY. It has no effect
 * only when every node of it is in this pure grammar; anything else is an effect (`{ at,
 * what }`, `what` completing "which ..."), named when there is a specific reason and
 * otherwise "evaluates `x` (the binary cannot tell that this has no effect)":
 *
 * - literals, templates of pure parts, reads of bindings and properties (a getter is a
 *   Known difference), object and array literals of pure parts (spreading runs an
 *   iterator: a Known difference), `typeof`, `void`, unary, binary (not assignment) and
 *   conditional operators of pure operands (implicit conversions: a Known difference);
 * - functions and classes that are only defined (their bodies run when called; what runs
 *   of a class when it is defined is checked where the class is, [`classesDefinedOnLoad`],
 *   or here for a class that followed code defines);
 * - a call or `new` whose callee, resolved by its symbol through aliases, destructuring,
 *   object literals, element access, conditionals and the arguments a followed function
 *   was given, is a built-in pure at load time (builtins.mjs `isLoadTimePure`; one that
 *   changes its receiver or argument only on a value the computation just made; the
 *   functions it calls with the computation's callbacks are load-time code), a package's
 *   function (a Known difference: a package's code is not followed), or, with `follow`,
 *   a function or class of the application whose code is pure by this grammar (to a depth
 *   of [`FOLLOW_DEPTH`]); without `follow` (module-level values and static fields: the
 *   binary computes only those that translated code reads) every such call is an effect;
 * - in followed code: the statements that only run such expressions (declarations,
 *   `if`, loops, `switch`, `try`, `return`, blocks), an assignment to the function's own
 *   variables or to a value it just made (`this` in a constructor it follows).
 *
 * "A value it just made" ([`LoadTime.fresh`]) is a literal, a fresh built-in's result
 * (`Object(x)` only of nothing, a primitive or a fresh `x`), a `const` or a `let`/`var`/
 * parameter never assigned again that holds one, or a member of a local `const` literal
 * that holds one; a write through any other member (`o.s.a = 1` with `o = { s: shared }`)
 * changes what that member holds. A built-in given a function it does not call before it
 * returns, or options that write, is an effect ([`LoadTime.builtin`]).
 *
 * Effects: every assignment operator, `++`/`--` and `delete` of anything else, `await`,
 * `yield`, `using`, `throw`, `import()`, `console.*`, Nest's `Logger`, `process.*` but its
 * reads, a call of a value the binary cannot resolve, and every other form. Decorators
 * ([`LoadTime.decorator`]) are applied: the value a decorator expression gives is called,
 * through `applyDecorators()` too.
 */
class LoadTime {
  constructor(checker, program, { follow = false } = {}) {
    this.checker = checker;
    this.program = program;
    this.follow = follow;
    // Entered functions: { fn, bindings: Map<parameter, { nodes, rest, each }>, thisFresh }.
    this.frames = [];
    this.followed = new Map();
    this.depth = 0;
  }

  /** Whether `declaration` is the application's code (not a package's, a `.d.ts` or `declare`). */
  fromApp(declaration) {
    return Boolean(declaration) && !isFromPackage(declaration) && !declaration.getSourceFile().isDeclarationFile && !isAmbient(declaration);
  }

  /**
   * Whether `declaration` is a package's: in `node_modules` or a `.d.ts` (a workspace
   * library's build), but not the language's or Node's (`@types/node`).
   */
  fromPackage(declaration) {
    return Boolean(declaration) && (isFromPackage(declaration) || declaration.getSourceFile().isDeclarationFile) && !isBuiltinDeclaration(this.program, declaration);
  }

  /**
   * Whether `identifier` names a package's value: declared by a package, imported from a
   * package TypeScript has no types for (`import { x } from 'untyped'`), or a `const` holding
   * `require('package')`.
   */
  isPackageValue(identifier) {
    if (!identifier || !ts.isIdentifier(identifier)) return false;
    if (this.fromPackage(this.declarationOf(identifier))) return true;
    const local = this.checker.getSymbolAtLocation(identifier)?.declarations?.[0];
    const imported = local && ts.findAncestor(local, (n) => ts.isImportDeclaration(n) || ts.isImportEqualsDeclaration(n) || ts.isSourceFile(n));
    const specifier = imported && ts.isImportDeclaration(imported) ? imported.moduleSpecifier : imported && ts.isImportEqualsDeclaration(imported) && ts.isExternalModuleReference(imported.moduleReference) ? imported.moduleReference.expression : null;
    if (specifier && ts.isStringLiteralLike(specifier) && !this.declarationOf(identifier)) return isBareSpecifier(specifier.text);
    const declaration = this.declarationOf(identifier);
    if (declaration && ts.isVariableDeclaration(declaration) && declaration.initializer && declaration.parent.flags & ts.NodeFlags.Const && this.fromApp(declaration)) {
      const value = unwrap(declaration.initializer);
      return this.isRequire(value) && isBareSpecifier(value.arguments[0].text);
    }
    return false;
  }

  /** `require('x')` of CommonJS's global `require`, with a string literal. */
  isRequire(node) {
    if (!ts.isCallExpression(node) || node.arguments.length !== 1 || !ts.isStringLiteralLike(node.arguments[0])) return false;
    const callee = unwrap(node.expression);
    return ts.isIdentifier(callee) && callee.text === 'require' && this.isGlobal(callee, 'require');
  }

  /** The declaration an identifier refers to, through imports and re-exports. */
  declarationOf(identifier) {
    const parent = identifier.parent;
    let symbol = parent && ts.isShorthandPropertyAssignment(parent) && parent.name === identifier ? this.checker.getShorthandAssignmentValueSymbol(parent) : this.checker.getSymbolAtLocation(identifier);
    if (symbol && symbol.flags & ts.SymbolFlags.Alias) symbol = this.checker.getAliasedSymbol(symbol);
    return symbol?.valueDeclaration ?? symbol?.declarations?.[0] ?? null;
  }

  /** Whether `declaration` belongs to a function this code entered (its variables and parameters). */
  isLocal(declaration) {
    return Boolean(declaration) && this.frames.some(({ fn }) => declaration.getSourceFile() === fn.getSourceFile() && declaration.pos >= fn.pos && declaration.end <= fn.end);
  }

  /** What a parameter of an entered function was given, or null. */
  bound(parameter) {
    for (let i = this.frames.length - 1; i >= 0; i--) {
      const found = this.frames[i].bindings?.get(parameter);
      if (found) return found;
    }
    return null;
  }

  /** Whether `this` is an object the computation just made (a constructor it follows). */
  thisIsFresh() {
    for (let i = this.frames.length - 1; i >= 0; i--) {
      if (!ts.isArrowFunction(this.frames[i].fn)) return Boolean(this.frames[i].thisFresh);
    }
    return false;
  }

  /** Whether `node` is a value the computation just made (so changing it changes nothing else). */
  fresh(node, depth = 0) {
    node = unwrap(node);
    if (depth > 8) return false;
    // An object literal with a setter or a prototype runs code when a property is assigned.
    if (ts.isObjectLiteralExpression(node)) return !node.properties.some((p) => ts.isSetAccessorDeclaration(p) || (p.name && !ts.isComputedPropertyName(p.name) && p.name.text === '__proto__'));
    if (ts.isArrayLiteralExpression(node) || ts.isRegularExpressionLiteral(node) || ts.isTemplateExpression(node) || ts.isStringLiteralLike(node)) return true;
    if (node.kind === ts.SyntaxKind.ThisKeyword) return this.thisIsFresh();
    if (ts.isNewExpression(node) || ts.isCallExpression(node)) {
      const builtin = loadTimeBuiltin(this.checker, this.program, node);
      if (!builtin) return false;
      const args = [...(node.arguments ?? [])];
      if (ts.isCallExpression(node) && LOAD_TIME_MUTATES.get(builtin.id) === 'argument') return args.length > 0 && this.fresh(args[0], depth + 1);
      if (!(ts.isNewExpression(node) ? isLoadTimePure(builtin.id) : LOAD_TIME_FRESH.has(builtin.id))) return false;
      // `Object(x)` and `new Object(x)` return `x` itself when it is an object.
      if (builtin.id === 'Object' || builtin.id === 'new Object') return args.length === 0 || this.isPrimitive(args[0]) || this.fresh(args[0], depth + 1);
      // A typed array or a buffer made over an `ArrayBuffer` shares its memory.
      if (/^new (Big)?(Int|Uint|Float)(8|16|32|64)(Clamped)?Array$/.test(builtin.id) || builtin.id === 'Buffer.from') return args.length === 0 || this.copies(args[0]);
      return true;
    }
    // `o.k` of a local `const o = { k: <fresh> }` (or `[<fresh>]`) whose function does not
    // assign, hand on or change that member otherwise.
    if (ts.isPropertyAccessExpression(node) || (ts.isElementAccessExpression(node) && (ts.isStringLiteralLike(node.argumentExpression) || ts.isNumericLiteral(node.argumentExpression)))) {
      const object = unwrap(node.expression);
      const declaration = ts.isIdentifier(object) ? this.declarationOf(object) : null;
      if (!declaration || !ts.isVariableDeclaration(declaration) || !this.isLocal(declaration) || !(declaration.parent.flags & ts.NodeFlags.Const) || !ts.isIdentifier(declaration.name) || !declaration.initializer) return false;
      const literal = unwrap(declaration.initializer);
      if (!(ts.isObjectLiteralExpression(literal) || ts.isArrayLiteralExpression(literal)) || !this.fresh(literal) || this.changesOf(declaration).other) return false;
      const key = ts.isPropertyAccessExpression(node) ? node.name.text : node.argumentExpression.text;
      const member = ts.isArrayLiteralExpression(literal) ? (literal.elements.slice(0, Number(key) + 1).some(ts.isSpreadElement) ? null : literal.elements[Number(key)]) : literal.properties.findLast((p) => p.name && !ts.isComputedPropertyName(p.name) && p.name.text === key);
      if (!member || (ts.isArrayLiteralExpression(literal) && !Number.isInteger(Number(key)))) return false;
      if (ts.isArrayLiteralExpression(literal)) return !ts.isOmittedExpression(member) && this.fresh(member, depth + 1);
      // A later spread may replace the member.
      if (literal.properties.slice(literal.properties.indexOf(member) + 1).some(ts.isSpreadAssignment)) return false;
      return ts.isPropertyAssignment(member) && this.fresh(member.initializer, depth + 1);
    }
    if (ts.isIdentifier(node)) {
      const declaration = this.declarationOf(node);
      if (!this.isLocal(declaration)) return false;
      // A `let` or `var` (or a parameter) holds what it was given only if nothing assigns it again.
      if (ts.isVariableDeclaration(declaration)) return Boolean(declaration.initializer) && ts.isIdentifier(declaration.name) && !this.reassigned(declaration) && this.fresh(declaration.initializer, depth + 1);
      if (ts.isParameter(declaration)) {
        if (this.reassigned(declaration)) return false;
        const bound = this.bound(declaration);
        if (bound?.fresh) return true;
        return Boolean(bound && !bound.rest && !bound.each && bound.nodes.length === 1 && this.fresh(bound.nodes[0], depth + 1));
      }
    }
    return false;
  }

  /** Whether `node`'s type is only primitives (no object `Object(x)` could return as it is). */
  isPrimitive(node) {
    const type = this.checker.getTypeAtLocation(node);
    const parts = type.isUnion() ? type.types : [type];
    const primitive = ts.TypeFlags.StringLike | ts.TypeFlags.NumberLike | ts.TypeFlags.BooleanLike | ts.TypeFlags.BigIntLike | ts.TypeFlags.ESSymbolLike | ts.TypeFlags.Null | ts.TypeFlags.Undefined | ts.TypeFlags.Void;
    return parts.every((part) => part.flags & primitive);
  }

  /**
   * Whether a typed array or `Buffer.from()` made from `node` copies it: a length, a string,
   * an array or another typed array, not an `ArrayBuffer` (whose memory it would share) nor
   * a value whose type does not say.
   */
  copies(node) {
    const type = this.checker.getTypeAtLocation(node);
    const parts = type.isUnion() ? type.types : [type];
    const primitive = ts.TypeFlags.StringLike | ts.TypeFlags.NumberLike;
    return parts.every((part) => {
      if (part.flags & primitive) return true;
      if (this.checker.isArrayType(part) || this.checker.isTupleType(part)) return true;
      const name = part.getSymbol()?.name ?? '';
      return /^(Big)?(Int|Uint|Float)(8|16|32|64)(Clamped)?Array$|^Buffer$/.test(name);
    });
  }

  /** Whether a local `let`/`var` or a parameter is assigned anywhere besides its declaration. */
  reassigned(declaration) {
    if (ts.isVariableDeclaration(declaration) && declaration.parent.flags & ts.NodeFlags.Const) return false;
    if (!ts.isIdentifier(declaration.name)) return true;
    this.reassignedCache ??= new Map();
    if (this.reassignedCache.has(declaration)) return this.reassignedCache.get(declaration);
    const symbol = this.checker.getSymbolAtLocation(declaration.name);
    let scope = declaration.parent;
    while (scope && !ts.isFunctionLike(scope) && !ts.isSourceFile(scope) && !ts.isClassStaticBlockDeclaration(scope)) scope = scope.parent;
    if (ts.isParameter(declaration)) scope = declaration.parent;
    let found = !symbol || !scope;
    const visit = (node) => {
      if (found) return;
      if (ts.isIdentifier(node) && node !== declaration.name && (ts.isShorthandPropertyAssignment(node.parent) && node.parent.name === node ? this.checker.getShorthandAssignmentValueSymbol(node.parent) : this.checker.getSymbolAtLocation(node)) === symbol && isWritten(node)) {
        found = true;
        return;
      }
      ts.forEachChild(node, visit);
    };
    if (scope) visit(scope);
    this.reassignedCache.set(declaration, found);
    return found;
  }

  /** Whether changing `target` (`x`, `x.y`, `x[0]`, a destructuring pattern) changes only what the computation owns. */
  stays(target) {
    target = unwrap(target);
    if (ts.isIdentifier(target)) return this.isLocal(this.declarationOf(target));
    if (ts.isArrayLiteralExpression(target)) return target.elements.every((e) => ts.isOmittedExpression(e) || this.stays(ts.isSpreadElement(e) ? e.expression : e));
    if (ts.isObjectLiteralExpression(target)) {
      return target.properties.every((p) =>
        ts.isShorthandPropertyAssignment(p) ? this.stays(p.name) : ts.isPropertyAssignment(p) ? this.stays(p.initializer) : ts.isSpreadAssignment(p) ? this.stays(p.expression) : false,
      );
    }
    if (ts.isBinaryExpression(target) && target.operatorToken.kind === ts.SyntaxKind.EqualsToken) return this.stays(target.left);
    // `o.a = ..` and `o.s.a = ..` change the object their path reads last (`o`, `o.s`): only
    // a value the computation made stays its own (a member of it may hold a shared value).
    if (ts.isPropertyAccessExpression(target) || ts.isElementAccessExpression(target)) return this.fresh(target.expression);
    return false;
  }

  /** The classes [`classesDefinedOnLoad`] finds in `file` (checked where they are). */
  definedOnLoad(cls) {
    const file = cls.getSourceFile();
    if (!definedOnLoadCache.has(file)) definedOnLoadCache.set(file, new Set(classesDefinedOnLoad(file)));
    return definedOnLoadCache.get(file).has(cls);
  }

  /** The first effect of evaluating `expression`, or null. */
  expr(expression) {
    const node = unwrap(expression);
    switch (node.kind) {
      case ts.SyntaxKind.NumericLiteral:
      case ts.SyntaxKind.BigIntLiteral:
      case ts.SyntaxKind.StringLiteral:
      case ts.SyntaxKind.NoSubstitutionTemplateLiteral:
      case ts.SyntaxKind.RegularExpressionLiteral:
      case ts.SyntaxKind.TrueKeyword:
      case ts.SyntaxKind.FalseKeyword:
      case ts.SyntaxKind.NullKeyword:
      case ts.SyntaxKind.ThisKeyword:
      case ts.SyntaxKind.SuperKeyword:
      case ts.SyntaxKind.Identifier:
      case ts.SyntaxKind.PrivateIdentifier:
      case ts.SyntaxKind.OmittedExpression:
      case ts.SyntaxKind.MetaProperty:
        return null;
      default:
        break;
    }
    if (ts.isTemplateExpression(node)) return this.first(node.templateSpans.map((span) => span.expression));
    if (ts.isPropertyAccessExpression(node)) return this.expr(node.expression);
    if (ts.isElementAccessExpression(node)) return this.expr(node.expression) || this.expr(node.argumentExpression);
    if (ts.isExpressionWithTypeArguments(node)) return this.expr(node.expression);
    if (ts.isObjectLiteralExpression(node)) {
      for (const property of node.properties) {
        const effect =
          (property.name && ts.isComputedPropertyName(property.name) ? this.expr(property.name.expression) : null) ||
          (ts.isPropertyAssignment(property) ? this.expr(property.initializer) : ts.isSpreadAssignment(property) ? this.expr(property.expression) : null);
        if (effect) return effect;
      }
      return null;
    }
    if (ts.isArrayLiteralExpression(node)) return this.first(node.elements);
    if (ts.isSpreadElement(node)) return this.expr(node.expression);
    if (ts.isArrowFunction(node) || ts.isFunctionExpression(node)) return null;
    if (ts.isClassExpression(node)) return this.definedOnLoad(node) ? null : this.classDefinition(node);
    if (ts.isTypeOfExpression(node) || ts.isVoidExpression(node)) return this.expr(node.expression);
    if (ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) {
      if ((node.operator === ts.SyntaxKind.PlusPlusToken || node.operator === ts.SyntaxKind.MinusMinusToken) && !this.stays(node.operand)) return { at: node, what: `updates \`${firstLineOf(node.operand)}\`` };
      return this.expr(node.operand);
    }
    if (ts.isDeleteExpression(node)) {
      if (!this.stays(node.expression)) return { at: node, what: `deletes \`${firstLineOf(node.expression)}\`` };
      return this.expr(node.expression);
    }
    if (ts.isAwaitExpression(node)) return { at: node, what: `waits for \`${firstLineOf(node.expression)}\` (\`await\`)` };
    if (ts.isYieldExpression(node)) return { at: node, what: `yields (\`${firstLineOf(node)}\`)` };
    if (ts.isBinaryExpression(node)) {
      const operator = node.operatorToken.kind;
      if (isAssignmentOperator(operator)) {
        if (!this.stays(node.left)) {
          const left = firstLineOf(node.left);
          return { at: node, what: LOGICAL_ASSIGNMENT.has(operator) ? `can assign \`${left}\` (\`${ts.tokenToString(operator)}\`)` : `assigns \`${left}\`` };
        }
        return this.pattern(node.left) || this.expr(node.right);
      }
      return this.expr(node.left) || this.expr(node.right);
    }
    if (ts.isConditionalExpression(node)) return this.expr(node.condition) || this.expr(node.whenTrue) || this.expr(node.whenFalse);
    if (ts.isCallExpression(node) || ts.isNewExpression(node) || ts.isTaggedTemplateExpression(node)) return this.call(node);
    return { at: node, what: UNKNOWN(firstLineOf(node)) };
  }

  /** The first effect of `nodes`, in order. */
  first(nodes) {
    for (const node of nodes) {
      const effect = this.expr(node);
      if (effect) return effect;
    }
    return null;
  }

  /** What an assignment's pattern evaluates besides its targets (element keys, defaults). */
  pattern(target) {
    target = unwrap(target);
    if (ts.isElementAccessExpression(target)) return this.expr(target.expression) || this.expr(target.argumentExpression);
    if (ts.isPropertyAccessExpression(target)) return this.expr(target.expression);
    if (ts.isArrayLiteralExpression(target)) {
      for (const element of target.elements) {
        const effect = ts.isOmittedExpression(element) ? null : this.pattern(ts.isSpreadElement(element) ? element.expression : element);
        if (effect) return effect;
      }
      return null;
    }
    if (ts.isObjectLiteralExpression(target)) {
      for (const property of target.properties) {
        const effect =
          (property.name && ts.isComputedPropertyName(property.name) ? this.expr(property.name.expression) : null) ||
          (ts.isPropertyAssignment(property) ? this.pattern(property.initializer) : ts.isShorthandPropertyAssignment(property) && property.objectAssignmentInitializer ? this.expr(property.objectAssignmentInitializer) : ts.isSpreadAssignment(property) ? this.pattern(property.expression) : null);
        if (effect) return effect;
      }
      return null;
    }
    if (ts.isBinaryExpression(target) && target.operatorToken.kind === ts.SyntaxKind.EqualsToken) return this.pattern(target.left) || this.expr(target.right);
    return null;
  }

  /** The first effect of a call, `new` or tagged template. */
  call(node) {
    const tagged = ts.isTaggedTemplateExpression(node);
    if (!tagged && node.expression.kind === ts.SyntaxKind.ImportKeyword) return { at: node, what: 'calls `import()` (it loads a module and runs its code)' };
    const callee = unwrap(tagged ? node.tag : node.expression);
    const args = tagged ? (ts.isTemplateExpression(node.template) ? node.template.templateSpans.map((span) => span.expression) : []) : [...(node.arguments ?? [])];
    const isNew = ts.isNewExpression(node);
    if (ts.isArrowFunction(callee) || ts.isFunctionExpression(callee)) {
      if (!this.follow) return { at: node, what: 'calls a function where it is written' };
      const inner = this.first(args) || this.callFunction(callee, 0, args, 'the function written here');
      return inner && { at: inner.at && !inner.followed ? inner.at : node, what: inner.what };
    }
    if (isNew && callee.kind === ts.SyntaxKind.ThisKeyword) return { at: node, what: 'creates `this` (an instance of the class)' };
    if (!isNew && callee.kind === ts.SyntaxKind.SuperKeyword) {
      const effect = this.first(args) || this.superCall(args);
      return effect && { at: effect.followed ? node : effect.at ?? node, what: effect.what };
    }
    // What the callee itself computes (`a.b` of `a.b()`, `make()` of `make()()`).
    const own = this.expr(callee);
    if (own) return own;
    const written = firstLineOf(callee);
    const how = isNew ? 'new' : tagged ? 'tag' : 'call';
    for (const item of this.values(callee)) {
      const effect = this.invoke(item, 0, args, node, written, how);
      if (effect) return { at: effect.followed || !effect.at ? node : effect.at, what: effect.what };
    }
    return this.first(args);
  }

  /**
   * What `expression` evaluates to, followed through `const`s, destructuring, the
   * properties of object literals, conditionals and the arguments a followed function was
   * given: `{ node, declaration, text, receiver }` items (`node` an expression or a
   * function or class declaration; `receiver` the object of a method).
   */
  values(expression, depth = 0) {
    const node = unwrap(expression);
    const text = firstLineOf(node);
    if (depth > 12) return [{ node, text }];
    if (ts.isConditionalExpression(node)) return [...this.values(node.whenTrue, depth + 1), ...this.values(node.whenFalse, depth + 1)];
    if (ts.isBinaryExpression(node)) {
      const operator = node.operatorToken.kind;
      if (operator === ts.SyntaxKind.CommaToken) return this.values(node.right, depth + 1);
      if ([ts.SyntaxKind.BarBarToken, ts.SyntaxKind.AmpersandAmpersandToken, ts.SyntaxKind.QuestionQuestionToken].includes(operator)) return [...this.values(node.left, depth + 1), ...this.values(node.right, depth + 1)];
    }
    if (ts.isIdentifier(node)) {
      const declaration = this.declarationOf(node);
      if (declaration && ts.isParameter(declaration)) {
        const bound = this.bound(declaration);
        if (bound && !bound.rest) return bound.nodes.flatMap((n) => this.values(n, depth + 1));
        return [{ node, declaration, text }];
      }
      if (declaration && ts.isVariableDeclaration(declaration) && this.fromApp(declaration) && ts.isIdentifier(declaration.name) && declaration.initializer && declaration.parent.flags & ts.NodeFlags.Const) {
        // A function's own object or array literal may have changed since (a module-level
        // one changes at load time only by code that is refused itself).
        const literal = unwrap(declaration.initializer);
        const changed = (ts.isObjectLiteralExpression(literal) || ts.isArrayLiteralExpression(literal)) && isInFunction(declaration) && (({ pushed, other }) => other || pushed.length > 0)(this.changesOf(declaration));
        if (!changed) return this.values(declaration.initializer, depth + 1);
      }
      if (declaration && ts.isBindingElement(declaration) && this.fromApp(declaration)) {
        const members = this.bindingValues(declaration, depth + 1);
        if (members) return members;
      }
      if (declaration && (ts.isFunctionDeclaration(declaration) || ts.isClassDeclaration(declaration) || ts.isMethodDeclaration(declaration))) return [{ node: declaration, declaration, text }];
      return [{ node, declaration, text }];
    }
    const key = ts.isPropertyAccessExpression(node) ? node.name.text : ts.isElementAccessExpression(node) && (ts.isStringLiteralLike(node.argumentExpression) || ts.isNumericLiteral(node.argumentExpression)) ? node.argumentExpression.text : null;
    if (key !== null) {
      const objects = this.values(node.expression, depth + 1);
      if (objects.every((o) => o.node && (ts.isObjectLiteralExpression(o.node) || ts.isArrayLiteralExpression(o.node)))) {
        const members = objects.map((o) => this.memberValues(o.node, key, depth + 1));
        if (members.every(Boolean)) return members.flat();
      }
      const name = ts.isPropertyAccessExpression(node) ? node.name : node.argumentExpression;
      let symbol = this.checker.getSymbolAtLocation(name);
      if (symbol && symbol.flags & ts.SymbolFlags.Alias) symbol = this.checker.getAliasedSymbol(symbol);
      const declaration = symbol?.valueDeclaration ?? symbol?.declarations?.[0] ?? null;
      // A class's method (an object literal's members are known only through the literal above).
      if (declaration && this.fromApp(declaration)) {
        if ((ts.isMethodDeclaration(declaration) && ts.isClassLike(declaration.parent)) || ts.isFunctionDeclaration(declaration)) return [{ node: declaration, declaration, text, receiver: node.expression }];
        if (ts.isPropertyDeclaration(declaration) && declaration.initializer && isStaticMember(declaration) && ts.isFunctionLike(unwrap(declaration.initializer))) return [{ node: unwrap(declaration.initializer), declaration, text, receiver: node.expression }];
      }
      return [{ node, declaration, text, receiver: node.expression }];
    }
    return [{ node, text }];
  }

  /** The values of property `key` of an object or array literal, or null when it has no such member that is known. */
  memberValues(literal, key, depth) {
    if (ts.isArrayLiteralExpression(literal)) {
      const index = Number(key);
      if (!Number.isInteger(index) || literal.elements.slice(0, index + 1).some(ts.isSpreadElement)) return null;
      const element = literal.elements[index];
      return element && !ts.isOmittedExpression(element) ? this.values(element, depth) : null;
    }
    let found = null;
    for (const property of literal.properties) {
      if (ts.isSpreadAssignment(property)) {
        found = null;
        continue;
      }
      const name = property.name && (ts.isIdentifier(property.name) || ts.isStringLiteralLike(property.name) || ts.isNumericLiteral(property.name)) ? property.name.text : null;
      if (name !== key) continue;
      if (ts.isPropertyAssignment(property)) found = () => this.values(property.initializer, depth);
      else if (ts.isShorthandPropertyAssignment(property)) found = () => this.values(property.name, depth);
      else if (ts.isMethodDeclaration(property)) found = () => [{ node: property, declaration: property, text: key }];
      else found = null;
    }
    return found ? found() : null;
  }

  /** What a binding of `const { a, b: { c } } = value` holds, or null when unknown. */
  bindingValues(element, depth) {
    const pattern = element.parent;
    if (!ts.isObjectBindingPattern(pattern) || element.dotDotDotToken) return null;
    const keyNode = element.propertyName ?? element.name;
    const key = ts.isIdentifier(keyNode) || ts.isStringLiteralLike(keyNode) || ts.isNumericLiteral(keyNode) ? keyNode.text : null;
    if (key === null) return null;
    let objects;
    const holder = pattern.parent;
    if (ts.isVariableDeclaration(holder) && holder.initializer && holder.parent.flags & ts.NodeFlags.Const) objects = this.values(holder.initializer, depth);
    else if (ts.isBindingElement(holder)) objects = this.bindingValues(holder, depth);
    else return null;
    if (!objects) return null;
    const text = firstLineOf(element.name);
    return objects.flatMap((object) => {
      if (object.node && (ts.isObjectLiteralExpression(object.node) || ts.isArrayLiteralExpression(object.node))) return this.memberValues(object.node, key, depth) ?? [{ node: element.name, declaration: element, text }];
      // A member of another value (`const { assign } = Object`): its declaration by type.
      const type = object.node ? this.checker.getTypeAtLocation(object.node) : null;
      const property = type ? this.checker.getPropertyOfType(type, key) : null;
      const declaration = property?.valueDeclaration ?? property?.declarations?.[0] ?? null;
      if (declaration && this.fromApp(declaration) && (ts.isMethodDeclaration(declaration) || (ts.isPropertyDeclaration(declaration) && isStaticMember(declaration) && declaration.initializer && ts.isFunctionLike(unwrap(declaration.initializer))))) {
        return [{ node: ts.isMethodDeclaration(declaration) ? declaration : unwrap(declaration.initializer), declaration, text: `${object.text}.${key}`, receiver: object.node }];
      }
      return [{ node: null, declaration, text: `${object.text}.${key}`, receiver: object.node, root: object }];
    });
  }

  /** The identifier a value item's property chain starts at (`console` of `console.log`), or null. */
  rootOf(item) {
    if (item.root) return this.rootOf(item.root);
    let base = item.node;
    if (!base) return null;
    while (ts.isPropertyAccessExpression(base) || ts.isElementAccessExpression(base) || ts.isCallExpression(base)) base = unwrap(base.expression);
    return ts.isIdentifier(base) ? base : null;
  }

  /** Whether `identifier` is the global `name` (`console`, `process`), not a binding of the application. */
  isGlobal(identifier, name) {
    return Boolean(identifier) && identifier.text === name && (resolveSymbol(this.checker, identifier)?.declarations ?? []).every((d) => d.getSourceFile().isDeclarationFile);
  }

  /**
   * The first effect of calling the value `item` (one of [`values`]) and then, `results`
   * times, what that call returns (a decorator factory's decorator): `{ at, what,
   * followed }` or null. `args` are the first call's arguments, `call` its node when it is
   * a call of the source, `written` the callee as written, `how` `call`, `new` or `tag`.
   */
  invoke(item, results, args, call, written, how = 'call') {
    const node = item.node;
    const created = how === 'new';
    const ofApp = how === 'tag' ? ' of the application (the tag of a template)' : ' of the application';
    // A function or class of the application.
    if (node && (ts.isFunctionDeclaration(node) || ts.isMethodDeclaration(node) || ts.isArrowFunction(node) || ts.isFunctionExpression(node)) && this.fromApp(node)) {
      if (!node.body) return { what: `calls \`${written}()\`${ofApp}` };
      if (!this.follow) return { what: created ? `creates \`${written}\`${ofApp}` : `calls \`${written}()\`${ofApp}` };
      return this.callFunction(node, results, args, written);
    }
    if (node && ts.isClassLike(node) && this.fromApp(node)) {
      if (!created) return { what: UNKNOWN_CALL(written) };
      if (!this.follow) return { what: `creates \`${written}\` of the application` };
      return this.construct(node, args, written) || (results > 0 ? { what: UNKNOWN_CALL(written) } : null);
    }
    // The value a call returned (`make()(target)`, `const d = make(); d()`).
    if (node && ts.isCallExpression(node) && node !== call) return this.invokeMade(node, results + 1, written);
    const root = this.rootOf(item);
    const signature = call && results === 0 ? this.checker.getResolvedSignature(call)?.getDeclaration() : null;
    if (this.isGlobal(root, 'console')) return { what: `calls \`${item.text}()\`` };
    if (this.isGlobal(root, 'process') && !(signature && this.program.isSourceFileDefaultLibrary(signature.getSourceFile()))) {
      let first = item.node;
      while (first && ts.isPropertyAccessExpression(unwrap(first.expression))) first = unwrap(first.expression);
      if (first && ts.isPropertyAccessExpression(first) && PROCESS_READS.has(first.name.text) && results === 0) return null;
      return { what: `calls \`${item.text}()\`` };
    }
    if (item.receiver && !created) {
      const receiver = unwrap(item.receiver);
      const type = this.checker.getTypeAtLocation(receiver);
      const loggerType = type && type.getSymbol()?.name === 'Logger' && (type.getSymbol()?.declarations ?? []).some((d) => d.getSourceFile().fileName.split('\\').join('/').includes('/node_modules/@nestjs/common/'));
      if (isNestLogger(this.checker, receiver) || loggerType) return { what: `calls \`${item.text}()\` of Nest's \`Logger\`` };
    }
    // A function the code was given that nothing above resolved.
    if (item.declaration && ts.isParameter(item.declaration)) {
      const type = this.checker.getTypeAtLocation(item.declaration.name);
      const typeDeclarations = [type?.aliasSymbol, type?.getSymbol()].flatMap((s) => s?.declarations ?? []);
      if (results === 0 && typeDeclarations.length > 0 && typeDeclarations.some((d) => this.fromPackage(d))) return null;
      return { what: UNKNOWN_CALL(written) };
    }
    // `require('x')`: a package's code (a Known difference) or a JSON file; else it runs a file.
    if (node && ts.isIdentifier(node) && node.text === 'require' && call && !created && this.isGlobal(node, 'require')) {
      const specifier = args[0] && ts.isStringLiteralLike(args[0]) ? args[0].text : null;
      if (specifier && (/\.json$/i.test(specifier) || isBareSpecifier(specifier))) return null;
      return { what: 'calls `require()` (it loads a module and runs its code)' };
    }
    // A built-in of JavaScript or Node.
    const builtin = signature && results === 0 ? loadTimeBuiltin(this.checker, this.program, call) : null;
    const byValue = !builtin && results === 0 && item.declaration && isBuiltinDeclaration(this.program, item.declaration) ? loadTimeBuiltinOf(this.program, item.declaration) : null;
    if (builtin || byValue) return this.builtin((builtin ?? byValue).id, item, args, call, created);
    // A package's function, class or the value of one (a Known difference: not followed).
    if (this.fromPackage(item.declaration) || (signature && this.fromPackage(signature) && !(item.declaration && this.fromApp(item.declaration))) || this.isPackageValue(root)) {
      return null;
    }
    if (item.declaration && this.fromApp(item.declaration)) return { what: created ? `creates \`${written}\` of the application` : `calls \`${written}()\`${ofApp}` };
    return { what: created ? `creates \`${written}\` (the binary cannot tell that this has no effect)` : UNKNOWN_CALL(written) };
  }

  /** The first effect of calling, `results` times over, what the call `made` returned. */
  invokeMade(made, results, written) {
    const maker = unwrap(made.expression);
    if (results > 6) return { what: UNKNOWN_CALL(written) };
    if (ts.isArrowFunction(maker) || ts.isFunctionExpression(maker)) return this.follow ? this.callFunction(maker, results, [...made.arguments], written) : { what: `calls \`${written}()\` of the application` };
    for (const item of this.values(maker)) {
      const node = item.node;
      if (node && (ts.isFunctionDeclaration(node) || ts.isMethodDeclaration(node) || ts.isArrowFunction(node) || ts.isFunctionExpression(node)) && this.fromApp(node)) {
        if (!node.body || !this.follow) return { what: `calls \`${written}()\` of the application` };
        const effect = this.callFunction(node, results, [...made.arguments], written);
        if (effect) return effect;
        continue;
      }
      if (node && ts.isCallExpression(node)) {
        const effect = this.invokeMade(node, results + 1, written);
        if (effect) return effect;
        continue;
      }
      const declaration = item.declaration;
      const signature = this.checker.getResolvedSignature(made)?.getDeclaration();
      const root = this.rootOf(item) ?? (ts.isIdentifier(maker) ? maker : null);
      const ofPackage = this.fromPackage(declaration) || (signature && this.fromPackage(signature)) || this.isPackageValue(root) || (this.isRequire(made) && isBareSpecifier(made.arguments[0].text));
      if (!ofPackage) return { what: UNKNOWN_CALL(written) };
      // `applyDecorators(a, b)` returns a decorator that applies `a` and `b`.
      if (this.follow && results === 1 && this.applyDecoratorsOf(item)) {
        for (const argument of made.arguments) {
          // `applyDecorators(...(cond ? [A()] : []), B())`: the decorators of a spread array.
          const applied = ts.isSpreadElement(argument) ? this.elementsOf(argument.expression) : [argument];
          if (!applied) return { what: UNKNOWN(firstLineOf(argument)) };
          for (const decorator of applied) {
            const effect = this.apply(decorator, 0);
            if (effect) return effect;
          }
        }
      }
    }
    return null;
  }

  /** The first effect of calling the value of `expression` (and `results` times what that returns). */
  apply(expression, results) {
    const written = firstLineOf(unwrap(expression));
    for (const item of this.values(expression)) {
      const effect = this.invoke(item, results, [], null, written);
      if (effect) return effect;
    }
    return null;
  }

  /** The first effect of a built-in called with `args` (`call`: the call of the source, if any). */
  builtin(id, item, args, call, created) {
    const mutates = LOAD_TIME_MUTATES.get(id);
    const changed = mutates === 'receiver' ? (item.receiver ?? null) : mutates === 'argument' ? (args[0] ?? null) : undefined;
    if (!(changed === undefined ? isLoadTimePure(id) : changed !== null && this.fresh(changed))) return { what: created ? `creates \`${item.text}\`` : `calls \`${item.text}()\`` };
    if (!call) return null;
    const problem = id === 'fs.readFileSync' ? this.readProblem(item, args) : id === 'structuredClone' ? this.transferProblem(item, args) : LAST_INDEX_METHODS.has(id) ? this.lastIndexProblem(item, args) : null;
    if (problem) return problem;
    const calls = LOAD_TIME_CALLS.has(id);
    const takesFunction = this.functionParameters(call);
    // The functions it calls before it returns are load-time code.
    const elements = calls && ELEMENT_PARAMETER.has(id) && item.receiver ? this.elementsOf(item.receiver) : calls && id === 'Array.from' && args[0] ? this.elementsOf(args[0]) : null;
    for (const [index, argument] of args.entries()) {
      // A spread may put a function where the built-in takes one: which, the binary cannot tell.
      if (ts.isSpreadElement(argument)) {
        if (takesFunction(index, true) && !KEEPS_FUNCTIONS.has(id)) return { at: argument, what: `passes \`${firstLineOf(argument)}\` to \`${item.text}()\` (the binary cannot tell which function it calls)` };
        break;
      }
      if (!takesFunction(index) || KEEPS_FUNCTIONS.has(id)) continue;
      const fn = unwrap(argument);
      // A built-in that calls a function it was given after it returns (`randomBytes(n, cb)`).
      if (!calls) {
        if (this.mayBeFunction(argument)) return { at: argument, what: `passes a function to \`${item.text}()\`, which Node may call` };
        continue;
      }
      if (ts.isArrowFunction(fn) || ts.isFunctionExpression(fn)) {
        const bindings = new Map();
        for (const index of ELEMENT_PARAMETER.get(id) ?? (id === 'Array.from' ? [0] : [])) {
          const parameter = fn.parameters[index];
          if (parameter && !parameter.dotDotDotToken) bindings.set(parameter, elements ? { nodes: elements, each: true } : { nodes: [], each: true, unknown: true });
        }
        // The accumulator of `reduce((acc, x) => .., {})`.
        if (/^Array\.prototype\.reduce(Right)?$/.test(id) && fn.parameters[0] && args.length > 1 && this.fresh(args[1])) bindings.set(fn.parameters[0], { nodes: [], fresh: true });
        for (const [parameter, binding] of bindings) if (binding.unknown) bindings.delete(parameter);
        const effect = this.enter(fn, bindings);
        if (effect) return effect;
        continue;
      }
      // A value that may be a function (typed `any` or `unknown` too): resolved and followed.
      if (!this.mayBeFunction(argument)) continue;
      // A function passed by its name: called now, with the elements.
      const through = ` (through \`${firstLineOf(unwrap(call.expression))}()\`)`;
      for (const value of this.values(argument)) {
        const effect = this.invoke(value, 0, [], null, firstLineOf(fn));
        if (effect) return { at: argument, what: effect.followed ? effect.what : `${effect.what}${through}` };
      }
    }
    return null;
  }

  /**
   * Which arguments of a built-in's call go to a parameter its declaration types as a
   * function (`callbackfn`, `replacer`, `callback`): `(index, spread) => boolean`, read from
   * the declared signature (not the one TypeScript instantiated for the call, which makes a
   * generic `T` of `includes(x)` look like a callback when `x` is a function).
   */
  functionParameters(call) {
    const declaration = this.checker.getResolvedSignature(call)?.getDeclaration();
    const parameters = declaration?.parameters ? [...declaration.parameters] : [];
    const isFunction = (type) => {
      if (!type) return false;
      const parts = type.isUnion() || type.isIntersection() ? type.types : [type];
      return parts.some((part) => part.getCallSignatures().length > 0 || ['Function', 'CallableFunction'].includes(part.getSymbol()?.name));
    };
    const takes = parameters.map((parameter) => {
      let type = this.checker.getTypeAtLocation(parameter.name);
      if (parameter.dotDotDotToken) type = this.checker.getIndexTypeOfType(type, ts.IndexKind.Number) ?? type;
      return isFunction(type);
    });
    const rest = parameters.length > 0 && Boolean(parameters.at(-1).dotDotDotToken);
    return (index, spread = false) => (spread ? takes.slice(index).some(Boolean) || (rest && takes.at(-1)) : index < takes.length ? takes[index] : rest && takes.at(-1));
  }

  /** Whether `node` may hold a function: its type is not only primitives (`any` and `unknown` may). */
  mayBeFunction(node) {
    return !this.isPrimitive(node) || this.checker.getTypeAtLocation(node).flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown);
  }

  /**
   * Why `structuredClone(value, options)` may change something, or null: `{ transfer }`
   * detaches the buffers it lists, which may be shared.
   */
  transferProblem(item, args) {
    const options = args[1] && unwrap(args[1]);
    if (!options || this.isPrimitive(options)) return null;
    const known = ts.isObjectLiteralExpression(options) && options.properties.every((p) => (ts.isPropertyAssignment(p) || ts.isShorthandPropertyAssignment(p)) && p.name && !ts.isComputedPropertyName(p.name) && p.name.text !== 'transfer');
    return known ? null : { at: options, what: `calls \`${item.text}()\` with options that may transfer (detach) a buffer` };
  }

  /**
   * Why a `String` method given a regular expression may change it, or null: `replace()`,
   * `replaceAll()` and `match()` move the `lastIndex` of a sticky expression they are
   * given. A literal (or a `const` of one) without the `y` flag, or one the computation
   * made, keeps it.
   */
  lastIndexProblem(item, args) {
    const pattern = args[0] && unwrap(args[0]);
    if (!pattern || this.isPrimitive(pattern) || this.fresh(pattern)) return null;
    const literals = this.values(pattern);
    if (literals.every((v) => v.node && ts.isRegularExpressionLiteral(v.node) && !/y/.test(v.node.text.slice(v.node.text.lastIndexOf('/') + 1)))) return null;
    return { at: pattern, what: `calls \`${item.text}()\` with a regular expression whose \`lastIndex\` it may move` };
  }

  /**
   * Why `fs.readFileSync(path, options)` may change something, or null: it reads a file
   * descriptor (moving its position) or opens the file with a flag that can write
   * (`{ flag: 'w+' }` truncates it, `'a+'` creates it); only the read flags have no effect.
   */
  readProblem(item, args) {
    const [path, options] = args.map(unwrap);
    const type = path && this.checker.getTypeAtLocation(path);
    const parts = type ? (type.isUnion() ? type.types : [type]) : [];
    if (parts.some((part) => part.flags & (ts.TypeFlags.NumberLike | ts.TypeFlags.Any | ts.TypeFlags.Unknown))) return { at: path, what: `calls \`${item.text}()\` with what may be a file descriptor, whose position it moves` };
    if (!options || this.isPrimitive(options)) return null;
    const unreadable = { at: options, what: `calls \`${item.text}()\` with options the binary cannot read (only the read flags \`'r'\`, \`'rs'\` and \`'sr'\` have no effect)` };
    if (!ts.isObjectLiteralExpression(options)) return unreadable;
    for (const property of options.properties) {
      const name = property.name && (ts.isIdentifier(property.name) || ts.isStringLiteralLike(property.name)) ? property.name.text : null;
      if (!name || !(ts.isPropertyAssignment(property) || ts.isShorthandPropertyAssignment(property))) return unreadable;
      if (name !== 'flag') continue;
      const flag = ts.isPropertyAssignment(property) ? unwrap(property.initializer) : null;
      if (!flag || !ts.isStringLiteralLike(flag)) return unreadable;
      if (!READ_FLAGS.has(flag.text)) return { at: property, what: `calls \`${item.text}()\` with the flag \`'${flag.text}'\`, which can write the file` };
    }
    return null;
  }

  /**
   * The elements of an array a computation iterates, or null when they are not known: an
   * array literal (written here, or a `const`'s that the function declaring it changes only
   * with `push()`/`unshift()`, whose arguments are elements too), a rest parameter's
   * arguments, what a function of the application returns, either side of a conditional.
   */
  elementsOf(expression, depth = 0) {
    const node = unwrap(expression);
    if (depth > 8) return null;
    if (ts.isArrayLiteralExpression(node)) {
      const elements = [];
      for (const element of node.elements) {
        if (ts.isOmittedExpression(element)) continue;
        if (ts.isSpreadElement(element)) {
          const inner = this.elementsOf(element.expression, depth + 1);
          if (!inner) return null;
          elements.push(...inner);
        } else elements.push(element);
      }
      return elements;
    }
    if (ts.isConditionalExpression(node)) {
      const [a, b] = [this.elementsOf(node.whenTrue, depth + 1), this.elementsOf(node.whenFalse, depth + 1)];
      return a && b ? [...a, ...b] : null;
    }
    if (ts.isIdentifier(node)) {
      const declaration = this.declarationOf(node);
      if (declaration && ts.isParameter(declaration)) return this.bound(declaration)?.rest ? this.bound(declaration).nodes : null;
      if (!declaration || !ts.isVariableDeclaration(declaration) || !ts.isIdentifier(declaration.name) || !declaration.initializer || !(declaration.parent.flags & ts.NodeFlags.Const) || !this.fromApp(declaration)) return null;
      const elements = this.elementsOf(declaration.initializer, depth + 1);
      if (!elements || !isInFunction(declaration)) return elements;
      const changes = this.changesOf(declaration);
      return changes.other ? null : [...elements, ...changes.pushed];
    }
    if (ts.isCallExpression(node)) {
      const fns = this.values(node.expression);
      if (fns.length !== 1 || !fns[0].node || !(ts.isFunctionDeclaration(fns[0].node) || ts.isArrowFunction(fns[0].node) || ts.isFunctionExpression(fns[0].node)) || !this.fromApp(fns[0].node) || !fns[0].node.body) return null;
      const elements = [];
      for (const returned of returnedValues(fns[0].node)) {
        const inner = this.elementsOf(returned, depth + 1);
        if (!inner) return null;
        elements.push(...inner);
      }
      return elements;
    }
    return null;
  }

  /**
   * How the code of the function declaring the `const` changes the literal it holds:
   * `{ pushed, other }` (`pushed`: what `push()`/`unshift()` add; `other`: any other use
   * that may change it or hand it on: a member assignment, another method, an argument).
   */
  changesOf(declaration) {
    const symbol = this.checker.getSymbolAtLocation(declaration.name);
    let scope = declaration.parent;
    while (scope && !ts.isFunctionLike(scope) && !ts.isSourceFile(scope) && !ts.isClassStaticBlockDeclaration(scope)) scope = scope.parent;
    const pushed = [];
    let other = false;
    const visit = (node) => {
      if (other) return;
      if (ts.isIdentifier(node) && node !== declaration.name && this.checker.getSymbolAtLocation(node) === symbol) {
        let use = node;
        while (use.parent && (ts.isParenthesizedExpression(use.parent) || ts.isAsExpression(use.parent) || ts.isNonNullExpression(use.parent) || ts.isSatisfiesExpression(use.parent))) use = use.parent;
        const parent = use.parent;
        if ((ts.isPropertyAccessExpression(parent) || ts.isElementAccessExpression(parent)) && parent.expression === use) {
          const name = ts.isPropertyAccessExpression(parent) ? parent.name.text : null;
          const outer = parent.parent;
          if (ts.isCallExpression(outer) && outer.expression === parent) {
            if ((name === 'push' || name === 'unshift') && !outer.arguments.some(ts.isSpreadElement)) pushed.push(...outer.arguments);
            else if (!name || !READ_METHODS.has(name)) other = true;
          } else if (isWritten(parent)) other = true;
        } else if (!(ts.isSpreadElement(parent) || ts.isSpreadAssignment(parent) || ts.isReturnStatement(parent) || (ts.isArrowFunction(parent) && parent.body === use) || ts.isTemplateSpan(parent) || (ts.isForOfStatement(parent) && parent.expression === use))) {
          other = true;
        }
        return;
      }
      ts.forEachChild(node, visit);
    };
    if (scope) visit(scope);
    return { pushed, other };
  }

  /** The first effect of a callback a built-in calls now (its own variables are its own). */
  enter(fn, bindings) {
    this.frames.push({ fn, bindings });
    try {
      return this.parameters(fn) || (ts.isBlock(fn.body) ? this.statements(fn.body.statements) : this.expr(fn.body));
    } finally {
      this.frames.pop();
    }
  }

  /** What `args` give the parameters of `fn`. */
  bind(fn, args) {
    const bindings = new Map();
    for (const [index, parameter] of fn.parameters.entries()) {
      if (args.slice(0, index + 1).some(ts.isSpreadElement)) break;
      if (parameter.dotDotDotToken) {
        if (!args.slice(index).some(ts.isSpreadElement)) bindings.set(parameter, { nodes: args.slice(index), rest: true });
        break;
      }
      if (index < args.length) bindings.set(parameter, { nodes: [args[index]] });
    }
    return bindings;
  }

  /**
   * The first effect of calling the application's function `fn` with `args` and then,
   * `results` times, what it returns: `{ what, followed: true }` or null.
   */
  callFunction(fn, results, args, written) {
    const key = `${results}:${args.map((a) => `${a.getSourceFile().fileName}:${a.pos}`).join(',')}`;
    const seen = this.followed.get(fn) ?? new Set();
    if (seen.has(key)) return null;
    if (this.depth >= FOLLOW_DEPTH) return { what: `calls \`${written}()\` of the application`, followed: true };
    seen.add(key);
    this.followed.set(fn, seen);
    this.depth++;
    this.frames.push({ fn, bindings: this.bind(fn, args) });
    try {
      let effect = this.parameters(fn) || (ts.isBlock(fn.body) ? this.statements(fn.body.statements) : this.expr(fn.body));
      if (!effect && results > 0) {
        for (const returned of returnedValues(fn)) {
          effect = this.apply(returned, results - 1);
          if (effect) break;
        }
      }
      return effect && { what: effect.what, followed: true };
    } finally {
      this.frames.pop();
      this.depth--;
    }
  }

  /** The first effect of `new cls(args)` (instance fields, constructor, base classes), followed. */
  construct(cls, args, written) {
    const key = `new:${args.map((a) => `${a.getSourceFile().fileName}:${a.pos}`).join(',')}`;
    const seen = this.followed.get(cls) ?? new Set();
    if (seen.has(key)) return null;
    if (this.depth >= FOLLOW_DEPTH) return { what: `creates \`${written}\` of the application`, followed: true };
    seen.add(key);
    this.followed.set(cls, seen);
    this.depth++;
    const constructor = cls.members.find((m) => ts.isConstructorDeclaration(m) && m.body);
    this.frames.push({ fn: constructor ?? cls, bindings: constructor ? this.bind(constructor, args) : new Map(), thisFresh: true, cls, args });
    try {
      let effect = null;
      if (!constructor) effect = this.superCall(args);
      for (const member of cls.members) {
        if (effect) break;
        if (ts.isPropertyDeclaration(member) && !isStaticMember(member) && member.initializer) effect = this.expr(member.initializer);
      }
      if (!effect && constructor) effect = this.parameters(constructor) || this.statements(constructor.body.statements);
      return effect && { what: effect.what, followed: true };
    } finally {
      this.frames.pop();
      this.depth--;
    }
  }

  /** The first effect of `super(args)` in a constructor this code follows: the base class's. */
  superCall(args) {
    let frame = null;
    for (let i = this.frames.length - 1; i >= 0 && !frame; i--) if (this.frames[i].cls) frame = this.frames[i];
    const base = frame?.cls.heritageClauses?.find((c) => c.token === ts.SyntaxKind.ExtendsKeyword)?.types[0]?.expression;
    if (!base) return null;
    for (const item of this.values(base)) {
      if (item.node && ts.isClassLike(item.node) && this.fromApp(item.node)) {
        const effect = this.construct(item.node, args, firstLineOf(base));
        if (effect) return effect;
        continue;
      }
      // A built-in base (`extends Map`) constructs like `new Map()`; a package's is a Known difference.
      const declaration = item.declaration ?? (item.node && ts.isClassLike(item.node) ? item.node : null);
      if (isBuiltinDeclaration(this.program, declaration)) {
        const name = declaration.name && ts.isIdentifier(declaration.name) ? declaration.name.text : null;
        if (!name || !isLoadTimePure(`new ${name}`)) return { what: `creates \`${firstLineOf(base)}\` (the base class)` };
        continue;
      }
      if (!this.fromPackage(declaration) && !this.isPackageValue(this.rootOf(item))) return { what: UNKNOWN_CALL(`super`) };
    }
    return null;
  }

  /** The first effect of a function's parameter defaults. */
  parameters(fn) {
    for (const parameter of fn.parameters ?? []) {
      const effect = (parameter.initializer ? this.expr(parameter.initializer) : null) || this.bindingDefaults(parameter.name);
      if (effect) return effect;
    }
    return null;
  }

  /** The first effect of a binding pattern's defaults and computed keys. */
  bindingDefaults(name) {
    if (ts.isIdentifier(name)) return null;
    for (const element of name.elements) {
      if (ts.isOmittedExpression(element)) continue;
      const effect =
        (element.propertyName && ts.isComputedPropertyName(element.propertyName) ? this.expr(element.propertyName.expression) : null) ||
        (element.initializer ? this.expr(element.initializer) : null) ||
        this.bindingDefaults(element.name);
      if (effect) return effect;
    }
    return null;
  }

  /** The first effect of running `statements` (of a function this code entered or a `static {}` block). */
  statements(statements) {
    for (const statement of statements) {
      const effect = this.statement(statement);
      if (effect) return effect;
    }
    return null;
  }

  /** The first effect of one statement. */
  statement(node) {
    if (ts.isVariableStatement(node)) {
      if (isAmbient(node)) return null;
      return this.declarations(node.declarationList);
    }
    if (ts.isExpressionStatement(node)) return this.expr(node.expression);
    if (ts.isReturnStatement(node)) return node.expression ? this.expr(node.expression) : null;
    if (ts.isIfStatement(node)) return this.expr(node.expression) || this.statement(node.thenStatement) || (node.elseStatement ? this.statement(node.elseStatement) : null);
    if (ts.isBlock(node)) return this.statements(node.statements);
    if (ts.isForStatement(node)) {
      const init = node.initializer ? (ts.isVariableDeclarationList(node.initializer) ? this.declarations(node.initializer) : this.expr(node.initializer)) : null;
      return init || (node.condition ? this.expr(node.condition) : null) || (node.incrementor ? this.expr(node.incrementor) : null) || this.statement(node.statement);
    }
    if (ts.isForOfStatement(node) || ts.isForInStatement(node)) {
      if (ts.isForOfStatement(node) && node.awaitModifier) return { at: node, what: 'waits in a `for await...of` loop' };
      const init = ts.isVariableDeclarationList(node.initializer) ? this.declarations(node.initializer, false) : !this.stays(node.initializer) ? { at: node.initializer, what: `assigns \`${firstLineOf(node.initializer)}\`` } : null;
      return init || this.expr(node.expression) || this.statement(node.statement);
    }
    if (ts.isWhileStatement(node) || ts.isDoStatement(node)) return this.expr(node.expression) || this.statement(node.statement);
    if (ts.isSwitchStatement(node)) {
      const head = this.expr(node.expression);
      if (head) return head;
      for (const clause of node.caseBlock.clauses) {
        const effect = (ts.isCaseClause(clause) ? this.expr(clause.expression) : null) || this.statements(clause.statements);
        if (effect) return effect;
      }
      return null;
    }
    if (ts.isTryStatement(node)) return this.statement(node.tryBlock) || (node.catchClause ? (node.catchClause.variableDeclaration ? this.bindingDefaults(node.catchClause.variableDeclaration.name) : null) || this.statement(node.catchClause.block) : null) || (node.finallyBlock ? this.statement(node.finallyBlock) : null);
    if (ts.isLabeledStatement(node)) return this.statement(node.statement);
    if (ts.isBreakStatement(node) || ts.isContinueStatement(node) || ts.isEmptyStatement(node) || ts.isDebuggerStatement(node)) return null;
    if (ts.isFunctionDeclaration(node) || ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node) || isAmbient(node)) return null;
    if (ts.isClassDeclaration(node)) return this.definedOnLoad(node) ? null : this.classDefinition(node);
    if (ts.isEnumDeclaration(node)) return this.first(node.members.filter((m) => m.initializer).map((m) => m.initializer));
    // A throw stops the file's load in Node (a Known difference: the binary starts).
    if (ts.isThrowStatement(node)) return node.expression ? this.expr(node.expression) : null;
    return { at: node, what: UNKNOWN(firstLineOf(node)) };
  }

  /** The first effect of a variable declaration list (`using`: Node disposes of the value when the block ends). */
  declarations(list, initialized = true) {
    if (isUsing(list)) {
      const declaration = list.declarations[0];
      return { at: declaration ?? list, what: `declares \`${declaration ? firstLineOf(declaration.name) : ''}\` with \`using\`, whose \`[Symbol.dispose]()\` Node calls when the block ends` };
    }
    for (const declaration of list.declarations) {
      const effect = this.bindingDefaults(declaration.name) || (initialized && declaration.initializer ? this.expr(declaration.initializer) : null);
      if (effect) return effect;
    }
    return null;
  }

  /** The first effect of defining `cls` (a class code this follows defines): its decorators, `extends`, computed names, static fields and blocks. */
  classDefinition(cls) {
    for (const clause of cls.heritageClauses ?? []) {
      if (clause.token !== ts.SyntaxKind.ExtendsKeyword) continue;
      const effect = this.first(clause.types.map((t) => t.expression));
      if (effect) return effect;
    }
    for (const node of [cls, ...cls.members, ...cls.members.flatMap((member) => (ts.isFunctionLike(member) ? [...member.parameters] : []))]) {
      for (const decorator of ts.canHaveDecorators(node) ? ts.getDecorators(node) ?? [] : []) {
        const effect = this.decorator(decorator);
        if (effect) return { at: decorator, what: effect.what };
      }
    }
    for (const member of cls.members) {
      const effect =
        (member.name && ts.isComputedPropertyName(member.name) ? this.expr(member.name.expression) : null) ||
        (ts.isPropertyDeclaration(member) && isStaticMember(member) && member.initializer ? this.expr(member.initializer) : null) ||
        (ts.isClassStaticBlockDeclaration(member) ? this.block(member) : null);
      if (effect) return effect;
    }
    return null;
  }

  /** The first effect of a `static {}` block. */
  block(member) {
    this.frames.push({ fn: member, bindings: new Map() });
    try {
      return this.statements(member.body.statements);
    } finally {
      this.frames.pop();
    }
  }

  /**
   * The first effect of applying `decorator` when its class is defined: Node evaluates
   * its expression (a factory's call, its arguments) and calls the value it gives.
   */
  decorator(decorator) {
    const expression = unwrap(decorator.expression);
    const effect = this.expr(expression) || this.apply(expression, 0);
    return effect && { at: effect.at ?? decorator, what: effect.what };
  }

  /**
   * What the application's function Node calls as `decorator` (the value its expression
   * gives, through the application's factories) can return that is not `undefined`:
   * TypeScript's `__decorate` puts a decorator's result in place of the class, or uses it as
   * the member's property descriptor. `{ fn, what }` (`what`: the returned expression as
   * written, `a promise` of an `async` function, `a generator` of a generator function, null
   * when the factories go deeper than the binary follows; `applied`: it is a decorator that
   * `applyDecorators()` applies), or null. A package's decorator is a package's code; the
   * results of the decorators `applyDecorators()` applies count with `applied` (a class, a
   * method or an accessor; it drops a property's and a parameter's).
   */
  decoratorResult(decorator, { applied }) {
    for (const item of this.results(decorator.expression, 0, 0)) {
      if (item.applied && !applied) continue;
      if (item.deep) return { fn: null, what: null, applied: Boolean(item.applied) };
      const fn = item.node;
      if (!fn || !(ts.isFunctionDeclaration(fn) || ts.isMethodDeclaration(fn) || ts.isArrowFunction(fn) || ts.isFunctionExpression(fn)) || !fn.body || !this.fromApp(fn)) continue;
      const flags = ts.getFunctionFlags(fn);
      const through = Boolean(item.applied);
      if (flags & ts.FunctionFlags.Async) return { fn, what: 'a promise', applied: through };
      if (flags & ts.FunctionFlags.Generator) return { fn, what: 'a generator', applied: through };
      const returned = returnedValues(fn).find((value) => !this.isIgnoredResult(value));
      if (returned) return { fn, what: `\`${firstLineOf(returned)}\``, applied: through };
    }
    return null;
  }

  /**
   * The values `expression` gives once called `calls` times ([`values`] items), through the
   * application's functions and the values they return; the result of a call of anything
   * else (a package's or a built-in's function) is the call itself.
   */
  results(expression, calls, depth) {
    if (depth > 8) return [{ deep: true }];
    const found = [];
    for (const item of this.values(expression)) {
      const node = item.node;
      if (node && ts.isCallExpression(node)) found.push(...this.callResults(node, calls, depth + 1));
      else if (calls > 0 && node && (ts.isFunctionDeclaration(node) || ts.isMethodDeclaration(node) || ts.isArrowFunction(node) || ts.isFunctionExpression(node)) && node.body && this.fromApp(node)) found.push(...this.returnsOf(node, new Map(), calls - 1, depth + 1));
      else found.push(item);
    }
    return found;
  }

  /** The values the call `call` gives, then called `calls` more times. */
  callResults(call, calls, depth) {
    if (depth > 8) return [{ deep: true }];
    const callee = unwrap(call.expression);
    const items = ts.isArrowFunction(callee) || ts.isFunctionExpression(callee) ? [{ node: callee }] : this.values(callee);
    const found = [];
    let applies = false;
    for (const item of items) {
      const node = item.node;
      // `applyDecorators(a, b)` returns what `a` and `b` return (@nestjs/common 12.6.1 on).
      if (calls === 0 && this.appliesResults(item)) {
        if (applies) continue;
        applies = true;
        for (const argument of call.arguments) {
          for (const applied of ts.isSpreadElement(argument) ? (this.elementsOf(argument.expression) ?? []) : [argument]) {
            found.push(...this.results(applied, 0, depth + 1).map((result) => ({ ...result, applied: true })));
          }
        }
      } else if (node && (ts.isFunctionDeclaration(node) || ts.isMethodDeclaration(node) || ts.isArrowFunction(node) || ts.isFunctionExpression(node)) && node.body && this.fromApp(node)) found.push(...this.returnsOf(node, this.bind(node, [...call.arguments]), calls, depth + 1));
      else if (node && ts.isCallExpression(node) && node !== call) found.push(...this.callResults(node, calls + 1, depth + 1));
      else found.push({ node: call, text: firstLineOf(call) });
    }
    return found;
  }

  /**
   * Whether the value `item` (one of [`values`]) is `applyDecorators` of an installed
   * @nestjs/common that returns what the decorators it applies return (from
   * `APPLY_DECORATORS_RESULTS` on; before, it drops it).
   */
  appliesResults(item) {
    const declaration = this.applyDecoratorsOf(item);
    if (!declaration) return false;
    return !installedBefore(packageDirOf(declaration.getSourceFile().fileName, '@nestjs/common'), APPLY_DECORATORS_RESULTS);
  }

  /**
   * The declaration of @nestjs/common's `applyDecorators` when the value `item` (one of
   * [`values`]) is that function, or null. [`values`] follows the application's `const`s,
   * destructuring and conditionals (`const compose = applyDecorators`, `const {
   * applyDecorators: compose } = common`), and imports and re-exports resolve to the package.
   */
  applyDecoratorsOf(item) {
    const declaration = item.declaration;
    if (!declaration || !this.fromPackage(declaration)) return null;
    // A member of a namespace's type may be the package's re-export (`export { .. } from`).
    let symbol = declaration.name ? this.checker.getSymbolAtLocation(declaration.name) : null;
    if (symbol && symbol.flags & ts.SymbolFlags.Alias) symbol = this.checker.getAliasedSymbol(symbol);
    const target = symbol?.declarations?.[0];
    if (!target || symbol.name !== 'applyDecorators') return null;
    return target.getSourceFile().fileName.split('\\').join('/').includes('/node_modules/@nestjs/common/') ? target : null;
  }

  /** The values the application's function `fn` returns (its parameters bound), then called `calls` times. */
  returnsOf(fn, bindings, calls, depth) {
    this.frames.push({ fn, bindings });
    try {
      return returnedValues(fn).flatMap((value) => this.results(value, calls, depth));
    } finally {
      this.frames.pop();
    }
  }

  /**
   * Whether `node`, returned by a decorator, is a value TypeScript's `__decorate` ignores:
   * `undefined` or `null` (it hands the decorators to reflect-metadata's `Reflect.decorate`,
   * which Nest loads and which skips both; without it, `__decorate` skips them too). That
   * is `null`, `undefined`, a `void` expression, an expression whose type is only `undefined`
   * and `null` (not `void`: a function typed to return `void` may return anything), a call of
   * a function a package or the platform declares (`declare function`) to return `void` or
   * `undefined`, or a call of the application's functions whose every `return` is such a
   * value (or that have none).
   */
  isIgnoredResult(node, depth = 0) {
    node = unwrap(node);
    if (ts.isVoidExpression(node) || node.kind === ts.SyntaxKind.NullKeyword || (ts.isIdentifier(node) && this.isGlobal(node, 'undefined'))) return true;
    const type = this.checker.getTypeAtLocation(node);
    if ((type.isUnion() ? type.types : [type]).every((part) => part.flags & (ts.TypeFlags.Undefined | ts.TypeFlags.Null))) return true;
    if (!ts.isCallExpression(node)) return false;
    const signature = this.checker.getResolvedSignature(node);
    const declaration = signature?.getDeclaration();
    // Only a function's own declaration: a call through a function TYPE (`PropertyDecorator`)
    // or an interface's method may run the application's code.
    if (declaration && ts.isFunctionDeclaration(declaration) && declaration.getSourceFile().isDeclarationFile && (this.fromPackage(declaration) || isBuiltinDeclaration(this.program, declaration))) {
      const returned = this.checker.getReturnTypeOfSignature(signature);
      return Boolean(returned.flags & (ts.TypeFlags.Void | ts.TypeFlags.Undefined)) && !returned.isUnion();
    }
    // The application's functions the call can call: followed (their parameters bound).
    if (depth >= FOLLOW_DEPTH) return false;
    const callee = unwrap(node.expression);
    const items = ts.isArrowFunction(callee) || ts.isFunctionExpression(callee) ? [{ node: callee }] : this.values(callee);
    return (
      items.length > 0 &&
      items.every(({ node: fn }) => {
        if (!fn || !(ts.isFunctionDeclaration(fn) || ts.isMethodDeclaration(fn) || ts.isArrowFunction(fn) || ts.isFunctionExpression(fn)) || !fn.body || !this.fromApp(fn)) return false;
        if (ts.getFunctionFlags(fn) & (ts.FunctionFlags.Async | ts.FunctionFlags.Generator)) return false;
        this.frames.push({ fn, bindings: this.bind(fn, [...node.arguments]) });
        try {
          return returnedValues(fn).every((value) => this.isIgnoredResult(value, depth + 1));
        } finally {
          this.frames.pop();
        }
      })
    );
  }

  /**
   * Whether a decorator expression is a package's decorator (for its message): its callee,
   * or the value it is, resolves to a package's function or value and nothing else.
   */
  packageDecorator(expression) {
    expression = unwrap(expression);
    const call = ts.isCallExpression(expression) ? expression : null;
    const callee = unwrap(call ? call.expression : expression);
    const signature = call ? this.checker.getResolvedSignature(call)?.getDeclaration() : null;
    const items = this.values(callee);
    return items.length > 0 && items.every((item) => this.fromPackage(item.declaration) || (signature && this.fromPackage(signature)) || this.isPackageValue(this.rootOf(item)));
  }

  /** The application's function a decorator expression calls, if any (for its message). */
  appDecorator(expression) {
    expression = unwrap(expression);
    const callee = unwrap(ts.isCallExpression(expression) ? expression.expression : expression);
    for (const item of this.values(callee)) {
      let node = item.node;
      while (node && ts.isCallExpression(node)) node = this.values(node.expression)[0]?.node ?? null;
      if (node && (ts.isFunctionDeclaration(node) || ts.isMethodDeclaration(node) || ts.isArrowFunction(node) || ts.isFunctionExpression(node)) && this.fromApp(node)) return node;
      if (item.declaration && this.fromApp(item.declaration) && !ts.isParameter(item.declaration)) return item.declaration;
    }
    return null;
  }
}

/** The values `fn` returns (an arrow's body; `return x` outside the functions it makes). */
function returnedValues(fn) {
  if (!ts.isBlock(fn.body)) return [fn.body];
  const returned = [];
  const visit = (node) => {
    if (ts.isFunctionLike(node) || ts.isClassLike(node)) return;
    if (ts.isReturnStatement(node) && node.expression) returned.push(node.expression);
    ts.forEachChild(node, visit);
  };
  fn.body.statements.forEach(visit);
  return returned;
}

/**
 * The first effect of computing a module-level value or a static field's initializer
 * when its file loads ([`LoadTime`] without following: a call of the application's code
 * is an effect, since the binary computes only the values translated code reads), or null.
 */
function moduleEffect(checker, program, expression) {
  return new LoadTime(checker, program).expr(expression);
}

/**
 * The first effect of computing `expression` while a class or `enum` is defined (an
 * `extends` expression, a computed name, an enum member): [`LoadTime`], following the
 * application's functions it calls.
 */
function definitionEffect(checker, program, expression) {
  return new LoadTime(checker, program, { follow: true }).expr(expression);
}

/** The first effect of a `static {}` block's statements, or null. */
function staticBlockEffect(checker, program, member) {
  return new LoadTime(checker, program).block(member);
}

/**
 * The first effect of applying `decorator` when its class is defined (its expression,
 * arguments included, and the function it gives, followed through the application's
 * code and `applyDecorators()`): `{ what, fn }` (`fn`: the application's decorator
 * function, null for a package's decorator), or null. A package's decorator function is a
 * Known difference like a package's call.
 */
function decoratorEffect(checker, program, decorator) {
  const loadTime = new LoadTime(checker, program, { follow: true });
  const effect = loadTime.decorator(decorator);
  if (!effect) return null;
  const fn = loadTime.appDecorator(decorator.expression);
  return { what: effect.what, fn: fn && ts.isVariableDeclaration(fn.parent) ? fn.parent : fn, app: Boolean(fn), ofPackage: !fn && loadTime.packageDecorator(decorator.expression) };
}

/**
 * What the application's function Node calls as a class or member `decorator` can return
 * in place of what it decorates ([`LoadTime.decoratorResult`]): `{ fn, what, applied }`, or null.
 */
function decoratorResult(checker, program, decorator, options) {
  return new LoadTime(checker, program, { follow: true }).decoratorResult(decorator, options);
}

/**
 * The classes Node defines while `file` loads: its class declarations and the class
 * expressions of its top-level code, outside functions (but one called where it is
 * written), and those of the parts of a class that run when it is defined (its
 * decorators, `extends`, computed member names, static field initializers and `static {}`
 * blocks; not its methods, constructor or instance fields).
 */
function classesDefinedOnLoad(file) {
  const found = [];
  const visit = (node) => {
    if (ts.isTypeNode(node) || (ts.isStatement(node) && isAmbient(node))) return;
    if (ts.isClassLike(node)) {
      found.push(node);
      (ts.canHaveDecorators(node) ? ts.getDecorators(node) ?? [] : []).forEach(visit);
      node.heritageClauses?.forEach(visit);
      for (const member of node.members) {
        (ts.canHaveDecorators(member) ? ts.getDecorators(member) ?? [] : []).forEach(visit);
        if (member.name && ts.isComputedPropertyName(member.name)) visit(member.name);
        if (ts.isPropertyDeclaration(member) && isStaticMember(member) && member.initializer) visit(member.initializer);
        if (ts.isClassStaticBlockDeclaration(member)) member.body.statements.forEach(visit);
      }
      return;
    }
    if (ts.isFunctionLike(node) && !((ts.isArrowFunction(node) || ts.isFunctionExpression(node)) && isCalledInPlace(node))) {
      if (node.name && ts.isComputedPropertyName(node.name)) visit(node.name);
      return;
    }
    ts.forEachChild(node, visit);
  };
  file.statements.forEach(visit);
  return found;
}

/** The first `await` of `expression` outside the functions it makes, or null. */
export function awaitIn(expression) {
  let found = null;
  const visit = (node) => {
    if (found || ts.isFunctionLike(node) || ts.isClassLike(node)) return;
    if (ts.isAwaitExpression(node)) found = node;
    else ts.forEachChild(node, visit);
  };
  visit(expression);
  return found;
}

/** A function expression or arrow that is called where it is written (`(() => ...)()`). */
function isCalledInPlace(fn) {
  let node = fn;
  while (node.parent && (ts.isParenthesizedExpression(node.parent) || ts.isAsExpression(node.parent) || ts.isNonNullExpression(node.parent))) node = node.parent;
  return ts.isCallExpression(node.parent) && node.parent.expression === node;
}

/**
 * A function of the bootstrap's code: declared in the entry file, or taking or returning
 * Nest's application, or creating it.
 */
function isBootstrapCode(checker, declaration, fn) {
  if (bootRegistry?.entryFile === declaration.getSourceFile()) return true;
  if (fn.parameters.some((p) => isNestApplication(checker, p.name) || isExpressApplication(checker, p.name))) return true;
  const signature = checker.getSignatureFromDeclaration(fn);
  let type = signature && checker.getReturnTypeOfSignature(signature);
  if (type && ['Promise', 'PromiseLike'].includes(type.getSymbol()?.name)) type = type.typeArguments?.[0] ?? (type.target ? checker.getTypeArguments(type)[0] : type);
  const symbol = type && (type.aliasSymbol ?? type.getSymbol());
  return Boolean(symbol && ['INestApplication', 'NestExpressApplication', 'INestApplicationContext'].includes(symbol.name));
}
