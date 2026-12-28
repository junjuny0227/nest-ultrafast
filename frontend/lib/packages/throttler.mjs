// @nestjs/throttler 6.6.0 to 6.8.x (M17): `ThrottlerModule.forRoot(options)` and
// `ThrottlerModule.forRootAsync({ imports, inject, useFactory })`, `ThrottlerGuard` (as
// `APP_GUARD`, in `@UseGuards()`, and as the base of an application class), `@Throttle()`
// and `@SkipThrottle()` on controllers and route handlers, `ThrottlerException`
// (`throw new ThrottlerException(message)`, `instanceof`), and `seconds()` to `weeks()`,
// with the in-memory `ThrottlerStorageService`.
//
// The module's options are the application's own value, as in `JwtModule`: `forRoot()`'s
// argument becomes the module's `THROTTLER:MODULE_OPTIONS` provider as a `useValue`,
// `forRootAsync()`'s factory a `useFactory` with its `inject` list. The guard reads them
// on every request (crates/nest-ultrafast-runtime/src/packages/throttler), as its
// `canActivate` does.
//
// `ThrottlerGuard` is written here as code of the application's class (`classBases`
// below), the way the package's own methods call each other on `this`: `canActivate`
// asks `this.shouldSkip()`, then for each throttler `this.getTracker()`,
// `this.generateKey()` (when the class has one), the storage's `increment()`, and on a
// block `this.throwThrottlingException()`, whose default throws `new
// ThrottlerException(await this.getErrorMessage())`. A class that extends `ThrottlerGuard`
// overrides any of them, and `super.canActivate(context)` (or `super.getTracker(req)`)
// runs the package's. Nest injects the options, the storage and `Reflector` into the
// inherited constructor, so the class gets those dependencies.
//
// Versions (M17 scope 1.3): 6.6.0 is the first release whose peers accept Nest 12. The
// runtime reproduces the installed release where 6.7.0 and 6.8.0 changed the tracker and
// the block order (../versions.mjs `MODELLED_IN.throttlerTracker`,
// `throttlerBlockOrder`), and refuses what answers differently below 6.7.1
// (`FIXED_IN.throttlerNumbers`: `limit`, `ttl` and `blockDuration` that are not positive
// numbers). Not reproduced, each refused where it is written: storages other than the
// in-memory one (Redis, application classes), `@InjectThrottlerStorage()` and
// `@InjectThrottlerOptions()`, function values in the options or in `@Throttle()`
// (`skipIf`, `getTracker`, `generateKey`, `errorMessage` functions, `Resolvable` values),
// `ignoreUserAgents` (regular expressions), an empty throttler list, `useClass` and
// `useExisting`, and overriding the guard's members other than the ones above. What the
// build cannot see (options a factory computes) the runtime refuses when a request meets
// it (FIXED_IN `throttlerEmptyList`, `throttlerAsyncSkipIf` and
// `throttlerUserAgentLastIndex` then never apply: those forms are refused at every
// release).

import path from 'node:path';

import ts from 'typescript';

import { compileExpression } from '../handler.mjs';
import { resolveSymbol } from '../symbols.mjs';
import { FIXED_IN, readVersion, resolvePackageDir } from '../versions.mjs';
import { Problem, followConst, literal, objectEntries, unwrap } from './values.mjs';

const SPECIFIER = '@nestjs/throttler';
/** The token of the module's options (throttler.constants.js `THROTTLER_OPTIONS`). */
const OPTIONS_TOKEN = { kind: 'string', value: 'THROTTLER:MODULE_OPTIONS' };
/** The metadata key prefixes of throttler.constants.js, in `setThrottlerMetadata`'s order. */
const KEYS = { ttl: 'THROTTLER:TTL', limit: 'THROTTLER:LIMIT', blockDuration: 'THROTTLER:BLOCK_DURATION' };
const SKIP = 'THROTTLER:SKIP';
const HIDDEN = '#throttler:ThrottlerGuard.';

const HELP =
  'nest-ultrafast reads `ThrottlerModule.forRoot(options)` and `ThrottlerModule.forRootAsync({ imports, inject, useFactory })` with throttlers of `name`, `ttl`, `limit`, `blockDuration` and `setHeaders` (and the object form\'s `throttlers`, `setHeaders`, `errorMessage` as a string and `ipv6SubnetPrefix`), the in-memory storage, `ThrottlerGuard` (by itself or extended, overriding `canActivate`, `getTracker`, `generateKey`, `shouldSkip`, `throwThrottlingException` or `getErrorMessage`), `@Throttle()` and `@SkipThrottle()` with constant values, and `ThrottlerException`';

/** Options the runtime does not reproduce, with why, wherever they are written. */
const REFUSED = {
  storage: '`storage` replaces ThrottlerModule\'s in-memory `ThrottlerStorageService`: nest-ultrafast reproduces the in-memory storage only (a Redis storage keeps its counts in a server it does not reach)',
  getTracker: '`getTracker` in the options is not supported yet: override `getTracker(req)` in a class that extends `ThrottlerGuard`',
  generateKey: '`generateKey` in the options is not supported yet: override `generateKey(context, suffix, name)` in a class that extends `ThrottlerGuard`',
  skipIf: '`skipIf` is not supported yet: it is a function the guard calls with the `ExecutionContext`; override `shouldSkip()` in a class that extends `ThrottlerGuard`',
  ignoreUserAgents: '`ignoreUserAgents` is not supported yet: nest-ultrafast does not run regular expressions',
};

/** Members of `ThrottlerGuard` an application class must not replace here. */
const GUARD_MEMBERS = {
  handleRequest: 'the guard\'s `canActivate` here is the package\'s own, which calls `getTracker`, `generateKey`, the storage and `throwThrottlingException`',
  getRequestResponse: 'the guard reads the request and the response of `context.switchToHttp()`',
  setResponseHeader: 'the guard sets its headers with `res.header()`',
  onModuleInit: 'the guard reads its throttlers from the options on each request',
  resolveValue: 'function values are not supported',
  toNumber: 'the guard converts the values as the installed release does',
  options: 'Nest injects the module\'s options into it',
  storageService: 'Nest injects the storage into it',
  reflector: 'Nest injects `Reflector` into it',
  headerPrefix: 'the guard names its headers `X-RateLimit-*`',
  errorMessage: 'override `getErrorMessage()` instead',
  ipv6SubnetPrefix: 'set `ipv6SubnetPrefix` in the module\'s options instead',
  throttlers: 'the guard reads its throttlers from the module\'s options',
  commonOptions: 'the guard reads its options from the module\'s options',
};

export default {
  specifier: SPECIFIER,
  versions: ['>=6.6.0 <7.0.0'],
  help: HELP,
  modules: {
    ThrottlerModule: { forRoot: readForRoot, forRootAsync: readForRootAsync },
  },
  decorators: {
    Throttle: { metadata: readThrottle },
    SkipThrottle: { metadata: readSkipThrottle },
  },
  // `class AppThrottlerGuard extends ThrottlerGuard`, and `ThrottlerGuard` itself in
  // `@UseGuards()` or as `APP_GUARD` (collect.mjs).
  classBases: { ThrottlerGuard: readGuard },
  errors: { ThrottlerException: [] },
  // `throw new ThrottlerException(message?)`: the package function that makes it.
  throwables: { ThrottlerException: { function: 'throttler.exception', arguments: 1 } },
  functions: {
    seconds: 'throttler.seconds',
    minutes: 'throttler.minutes',
    hours: 'throttler.hours',
    days: 'throttler.days',
    weeks: 'throttler.weeks',
  },
  // `const LIMITS = { ttl: seconds(60), limit: 3 }` at the top level of a file.
  topLevel: ['seconds', 'minutes', 'hours', 'days', 'weeks'],
  injectors: {
    InjectThrottlerStorage: refuseInjector('`@InjectThrottlerStorage()` is not supported: nest-ultrafast\'s storage is ThrottlerModule\'s in-memory one, which only `ThrottlerGuard` uses here'),
    InjectThrottlerOptions: refuseInjector('`@InjectThrottlerOptions()` is not supported yet: the options reach `ThrottlerGuard` only'),
  },
};

function refuseInjector(message) {
  return (context, args, node) => {
    context.report(node, message);
    return null;
  };
}

/** The installed release as `major * 10000 + minor * 100 + patch` (the runtime's flags). */
function releaseAt(node) {
  const dir = resolvePackageDir(path.dirname(node.getSourceFile().fileName), SPECIFIER);
  const version = dir ? readVersion(dir) : null;
  const match = /^(\d+)\.(\d+)\.(\d+)$/.exec(version ?? '');
  return { version, release: match ? Number(match[1]) * 10000 + Number(match[2]) * 100 + Number(match[3]) : 0 };
}

/** Whether the application imports @nestjs/config, which loads env files partway through loading the files. */
function loadsEnvFiles(project) {
  return project.program
    .getSourceFiles()
    .some((file) => !file.isDeclarationFile && !file.fileName.includes('/node_modules/') && file.statements.some((s) => ts.isImportDeclaration(s) && ts.isStringLiteral(s.moduleSpecifier) && s.moduleSpecifier.text === '@nestjs/config'));
}

/** Whether a declaration is the package's own. */
function isOurs(declaration) {
  return Boolean(declaration?.getSourceFile().fileName.split(path.sep).join('/').includes('/node_modules/@nestjs/throttler/'));
}

/** Whether `call` is one of the package's `seconds()` to `weeks()`. */
function isTimeHelper(checker, call) {
  const symbol = resolveSymbol(checker, unwrap(call.expression));
  return Boolean(symbol && ['seconds', 'minutes', 'hours', 'days', 'weeks'].includes(symbol.name) && isOurs(symbol.declarations?.[0]));
}

/** The names of the throttlers that are written as literals, by project. */
const CONFIGURED = new WeakMap();

/**
 * The refused options written in an options object or a throttler (`REFUSED`, an
 * `errorMessage` function), following `const`s; also an empty throttler list.
 */
function checkOptions(project, report, node, where) {
  if (!CONFIGURED.has(project)) CONFIGURED.set(project, new Set());
  const configured = CONFIGURED.get(project);
  const throttlerList = (list) => {
    const array = followConst(project.checker, list);
    if (!ts.isArrayLiteralExpression(array)) return;
    if (array.elements.length === 0) {
      report(list, `an empty throttler list ${where} is not supported: \`ThrottlerGuard\` limits no request then (and from 6.7.1 warns \`No throttlers are configured\`)`);
      return;
    }
    for (const element of array.elements) {
      if (!ts.isSpreadElement(element)) checkObject(element, false);
    }
  };
  const checkObject = (object, top) => {
    const entries = objectEntries(project, object);
    if (entries instanceof Problem) return;
    if (!top) {
      const named = entries.find(({ key }) => key === 'name');
      const name = named ? literal(project, named.node, { fold: true }) : undefined;
      if (name === undefined || typeof name === 'string') configured.add(name ?? 'default');
    }
    for (const { key, keyNode, node: value } of entries) {
      if (Object.hasOwn(REFUSED, key)) {
        report(keyNode, REFUSED[key]);
      } else if (key === 'errorMessage' && top) {
        const inner = unwrap(followConst(project.checker, value));
        if (ts.isArrowFunction(inner) || ts.isFunctionExpression(inner)) report(keyNode, '`errorMessage` as a function is not supported yet: set a string, or override `getErrorMessage()` in a class that extends `ThrottlerGuard`');
      } else if (key === 'throttlers' && top) {
        throttlerList(value);
      }
    }
  };
  const inner = followConst(project.checker, node);
  if (ts.isArrayLiteralExpression(inner)) throttlerList(node);
  else if (ts.isObjectLiteralExpression(inner)) checkObject(node, true);
}

/** `ThrottlerModule.forRoot(options)`: `{ provide: THROTTLER_OPTIONS, useValue: options }`. */
function readForRoot(context, call) {
  const { project } = context;
  let problems = 0;
  const report = (node, message) => {
    problems++;
    context.report(node, message);
  };
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`ThrottlerModule.forRoot()` takes one options object or array');
  if (!arg) {
    report(call, '`ThrottlerModule.forRoot()` without options configures no throttler: `ThrottlerGuard` limits no request then (and from 6.7.1 warns `No throttlers are configured`), which is not supported');
    return null;
  }
  checkOptions(project, report, arg, 'in `ThrottlerModule.forRoot()`');
  // The value is evaluated where the module's class is defined, before
  // `ConfigModule.forRoot()` has loaded the env files when that runs later.
  if (loadsEnvFiles(project)) {
    const visit = (node) => {
      if (ts.isPropertyAccessExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === 'process' && node.name.text === 'env') {
        report(node, '`ThrottlerModule.forRoot()` reads `process.env` where the module is defined: whether @nestjs/config has loaded the env files by then depends on the order Node loads the files in, which is not reproduced yet; read it in `ThrottlerModule.forRootAsync({ inject: [ConfigService], useFactory })`');
        return;
      }
      if ((ts.isCallExpression(node) && !isTimeHelper(project.checker, node)) || ts.isNewExpression(node)) {
        report(node, '`ThrottlerModule.forRoot()` calls a function where the module is defined: with @nestjs/config, what it reads from `process.env` depends on the order Node loads the files in; use `ThrottlerModule.forRootAsync()`');
        return;
      }
      ts.forEachChild(node, visit);
    };
    visit(arg);
  }
  if (problems > 0) return null;
  const value = compileExpression(project, arg, context.bag, [], arg);
  if (!value) return null;
  context.provide({ kind: 'useValue', token: OPTIONS_TOKEN, value, source: context.bag.source(arg) });
  return {};
}

/** `ThrottlerModule.forRootAsync({ imports, inject, useFactory })` */
function readForRootAsync(context, call) {
  const { project } = context;
  let problems = 0;
  const report = (node, message) => {
    problems++;
    context.report(node, message);
  };
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`ThrottlerModule.forRootAsync()` takes one options object');
  if (!arg) {
    report(call, '`ThrottlerModule.forRootAsync()` needs an options object');
    return null;
  }
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`ThrottlerModule.forRootAsync()\` ${entries.message}`);
    return null;
  }
  let useFactory = null;
  let inject;
  for (const { key, keyNode, node } of entries) {
    if (key === 'useFactory') {
      useFactory = node;
    } else if (key === 'inject') {
      inject = node;
    } else if (key === 'imports') {
      const list = unwrap(node);
      if (!ts.isArrayLiteralExpression(list)) report(node, '`imports` must be an array literal here');
      else context.imports([...list.elements]);
    } else if (key === 'useClass' || key === 'useExisting') {
      report(keyNode, `\`${key}\` is not supported yet: nest-ultrafast reads \`useFactory\` (with \`inject\`)`);
    } else {
      report(keyNode, `\`${key}\` is not an option of \`ThrottlerModule.forRootAsync()\` that nest-ultrafast supports`);
    }
  }
  if (!useFactory) {
    report(arg, '`ThrottlerModule.forRootAsync()` is supported with `useFactory` here');
    return null;
  }
  // What the factory returns, where it is written as literals.
  const fn = unwrap(followConst(project.checker, useFactory));
  if (ts.isArrowFunction(fn) || ts.isFunctionExpression(fn)) {
    const returned = [];
    if (!ts.isBlock(fn.body)) {
      returned.push(fn.body);
    } else {
      const visit = (n) => {
        if (ts.isReturnStatement(n) && n.expression) returned.push(n.expression);
        if (!ts.isFunctionLike(n)) ts.forEachChild(n, visit);
      };
      fn.body.statements.forEach(visit);
    }
    for (const node of returned) checkOptions(project, report, node, 'in what `useFactory` returns');
  }
  if (problems > 0) return null;
  const provider = context.factoryProvider(OPTIONS_TOKEN, useFactory, inject);
  if (!provider) return null;
  context.provide(provider);
  return {};
}

/** The constant value of a decorator's argument, or null after reporting why not. */
function constant(context, node, what) {
  const value = literal(context.project, node, { fold: true });
  if (value instanceof Problem) {
    context.report(value.node, `${what}: ${value.message}`);
    return null;
  }
  return value;
}

const isPlainObject = (value) => value !== null && typeof value === 'object' && !Array.isArray(value);

/**
 * `@Throttle({ name: { limit, ttl, blockDuration } })`: for each name, `THROTTLER:TTL`,
 * `THROTTLER:LIMIT` and `THROTTLER:BLOCK_DURATION` + name on the class or handler
 * (`undefined` for an option it does not set, as `Reflect.defineMetadata` writes it).
 */
function readThrottle(context, args, node) {
  const [arg, ...rest] = args;
  for (const extra of rest) context.report(extra, '`@Throttle()` takes one object of throttler names');
  if (!arg) {
    context.report(node, '`@Throttle()` needs an object of throttler names (`{ default: { limit, ttl } }`)');
    return null;
  }
  // Functions the guard would call (`getTracker`, `generateKey`), located at their key.
  const names = objectEntries(context.project, arg);
  if (!(names instanceof Problem)) {
    let functions = 0;
    for (const { node: options } of names) {
      const entries = objectEntries(context.project, options);
      if (entries instanceof Problem) continue;
      for (const { key, keyNode } of entries) {
        if (key === 'getTracker' || key === 'generateKey') {
          functions++;
          context.report(keyNode, `\`${key}\` in \`@Throttle()\` is not supported yet: override \`${key}()\` in a class that extends \`ThrottlerGuard\``);
        }
      }
    }
    if (functions > 0) return null;
  }
  const value = constant(context, arg, 'the options of `@Throttle()`');
  if (value === null) return null;
  if (!isPlainObject(value)) {
    context.report(arg, '`@Throttle()` takes an object of throttler names (`{ default: { limit, ttl } }`) here');
    return null;
  }
  const { version, release } = releaseAt(node);
  const older = release < 60701 ? version : null;
  const entries = [];
  for (const [name, options] of Object.entries(value)) {
    if (!isPlainObject(options)) {
      context.report(arg, `\`${name}\` of \`@Throttle()\` must be an object (\`{ limit, ttl }\`) here`);
      return null;
    }
    for (const key of Object.keys(options)) {
      if (key === 'getTracker' || key === 'generateKey') {
        context.report(arg, `\`${key}\` in \`@Throttle()\` is not supported yet: override \`${key}()\` in a class that extends \`ThrottlerGuard\``);
        return null;
      }
      if (!Object.hasOwn(KEYS, key)) {
        context.report(arg, `\`${key}\` is not an option of \`@Throttle()\` (it reads \`limit\`, \`ttl\` and \`blockDuration\`)`);
        return null;
      }
      const v = options[key];
      if (v !== undefined && typeof v !== 'number' && typeof v !== 'string') {
        context.report(arg, `\`${key}\` of \`${name}\` in \`@Throttle()\` must be a number here`);
        return null;
      }
      if (older && v !== undefined && !(typeof v === 'number' && v > 0)) {
        const fixed = FIXED_IN.throttlerNumbers;
        context.report(arg, `\`${key}\` of \`${name}\` in \`@Throttle()\` is ${JSON.stringify(v)}: ${fixed.specifier} ${older}, before ${fixed.version}, falls back to the module's value for \`0\` and uses a string as it is, while ${fixed.version} and later count \`0\` and convert strings, which nest-ultrafast reproduces: use a positive number, or update ${fixed.specifier} to ${fixed.version} or later`);
        return null;
      }
    }
    for (const [key, prefix] of Object.entries(KEYS)) entries.push({ key: prefix + name, value: options[key] });
  }
  return entries;
}

/**
 * Whether `ThrottlerGuard` leaves a method with this metadata, of a class with that, out:
 * it asks for each of the module's throttlers.
 */
function skipsThrottle(project, method, type) {
  const skip = new Map();
  for (const { key, value } of [...type, ...method]) {
    if (key.value?.startsWith?.(SKIP) && value.kind === 'bool') skip.set(key.value, value.value);
  }
  const names = [...(CONFIGURED.get(project) ?? [])];
  return [...skip.values()].includes(true) && names.every((name) => skip.get(SKIP + name));
}

/** `@SkipThrottle(skip = { default: true })`: `THROTTLER:SKIP` + each name. */
function readSkipThrottle(context, args) {
  const [arg, ...rest] = args;
  for (const extra of rest) context.report(extra, '`@SkipThrottle()` takes one object of throttler names');
  const value = arg ? constant(context, arg, 'the argument of `@SkipThrottle()`') : undefined;
  if (value === null) return null;
  const skip = value === undefined ? { default: true } : value;
  if (!isPlainObject(skip)) {
    context.report(arg, '`@SkipThrottle()` takes an object of throttler names (`{ default: true }`) here');
    return null;
  }
  const entries = [];
  for (const [name, flag] of Object.entries(skip)) {
    if (flag !== undefined && typeof flag !== 'boolean') {
      context.report(arg, `\`${name}\` of \`@SkipThrottle()\` must be \`true\` or \`false\` here`);
      return null;
    }
    entries.push({ key: SKIP + name, value: flag });
  }
  return entries;
}

/**
 * The throttler names any `@Throttle()` or `@SkipThrottle()` of the application names:
 * the metadata keys `canActivate` reads for the route (any other name reads `undefined`).
 */
const NAMES = new WeakMap();
function throttlerNames(project) {
  if (NAMES.has(project)) return NAMES.get(project);
  const names = new Set();
  for (const file of project.program.getSourceFiles()) {
    if (file.isDeclarationFile || file.fileName.split(path.sep).join('/').includes('/node_modules/')) continue;
    const visit = (node) => {
      if (ts.isDecorator(node) && ts.isCallExpression(node.expression)) {
        const symbol = resolveSymbol(project.checker, unwrap(node.expression.expression));
        if (symbol && isOurs(symbol.declarations?.[0]) && (symbol.name === 'Throttle' || symbol.name === 'SkipThrottle')) {
          const [arg] = node.expression.arguments;
          const value = arg ? literal(project, arg, { fold: true }) : undefined;
          if (value === undefined && symbol.name === 'SkipThrottle') names.add('default');
          else if (isPlainObject(value)) for (const name of Object.keys(value)) names.add(name);
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
  const sorted = [...names].sort();
  NAMES.set(project, sorted);
  return sorted;
}

const local = (name) => ({ kind: 'local', name });
const field = (name) => ({ kind: 'field', name });
const member = (object, property) => ({ kind: 'member', object, property });
const pkg = (fn, args) => ({ kind: 'package', function: `throttler.${fn}`, args });
const awaited = (value) => ({ kind: 'await', value });
const undef = { kind: 'undefined' };
const yes = { kind: 'bool', value: true };

/**
 * `ThrottlerGuard`: the base of a guard class, or the guard itself in `@UseGuards()` and
 * `APP_GUARD` (collect.mjs makes a class of it then).
 */
function readGuard(context, node) {
  const { project } = context;
  const { version, release } = releaseAt(node);
  if (!version) {
    context.report(node, `${SPECIFIER} is not installed where Node would load it from`);
    return null;
  }
  const releaseArg = { kind: 'number', value: String(release) };
  const self = (ownerId, method, args) => ({ kind: 'methodCall', receiver: { kind: 'this' }, class: ownerId, method, args });
  /** `{ [key + name]: reflector.getAllAndOverride(key + name, [handler, class]) }` for every name the application uses. */
  const metadata = (contextName) => ({
    kind: 'object',
    properties: throttlerNames(project).flatMap((name) =>
      [...Object.values(KEYS), SKIP].map((prefix) => ({
        kind: 'property',
        key: prefix + name,
        value: { kind: 'reflect', method: 'getAllAndOverride', key: { kind: 'string', value: prefix + name }, context: contextName, targets: ['handler', 'class'] },
      })),
    ),
  });
  const canActivateArgs = (contextName) => [
    { kind: 'contextRequest', context: contextName },
    { kind: 'contextName', context: contextName, target: 'class' },
    { kind: 'contextName', context: contextName, target: 'handler' },
    metadata(contextName),
  ];
  return {
    kind: 'guard',
    key: 'ThrottlerGuard',
    className: 'ThrottlerGuard',
    text: 'ThrottlerGuard',
    members: new Set(Object.keys(GUARD_MEMBERS)),
    memberReasons: GUARD_MEMBERS,
    requires: [],
    aroundMessages: {
      why: 'counts by `req.ip`, which a socket does not have, so all clients together get one limit in Nest, and what is over it is answered with `Internal server error`',
      // Called when the modules are read.
      skip() {
        const names = [...(CONFIGURED.get(project) ?? [])];
        const all = names.map((name) => `${/^[A-Za-z_$][\w$]*$/.test(name) ? name : JSON.stringify(name)}: true`);
        return names.every((name) => name === 'default') ? '`@SkipThrottle()`' : `\`@SkipThrottle({ ${all.join(', ')} })\``;
      },
      skippedBy: (method, type) => skipsThrottle(project, method, type),
    },
    // What the guard's code passes the methods a class may override: the
    // `ExecutionContext` is not passed on (`undefined`; a body that reads it is
    // refused), `req` is the request object.
    paramKinds: {
      getTracker: ['request', 'unused'],
      generateKey: ['unused', 'value', 'value'],
      shouldSkip: ['unused'],
      throwThrottlingException: ['unused', 'value'],
      getErrorMessage: ['unused', 'value'],
    },
    /** `constructor(@InjectThrottlerOptions() options, @InjectThrottlerStorage() storageService, reflector: Reflector)` */
    deps: (source) => [
      { name: 'options', token: OPTIONS_TOKEN, optional: false, kind: 'parameterProperty', usage: { kind: 'value' }, source },
      { name: 'storageService', token: { kind: 'package', specifier: SPECIFIER, name: 'ThrottlerStorage' }, optional: false, kind: 'parameterProperty', usage: { kind: 'object', class: null }, source },
      { name: 'reflector', token: { kind: 'builtin', name: 'Reflector' }, optional: false, kind: 'parameterProperty', usage: { kind: 'object', class: null }, source },
    ],
    superStatements(compiler, args, at) {
      if (ts.isCallExpression(at)) {
        compiler.fail(at, 'a constructor in a class that extends `ThrottlerGuard` is not supported yet: Nest injects the module\'s options, the storage and `Reflector` into the inherited constructor; leave the constructor out');
      }
      return [];
    },
    superMethod(name) {
      return ['canActivate', 'getTracker', 'generateKey', 'shouldSkip', 'throwThrottlingException', 'getErrorMessage'].includes(name) ? HIDDEN + name : null;
    },
    superArgs(compiler, name, args) {
      if (name === 'canActivate') {
        const [arg] = args;
        const found = arg && ts.isIdentifier(arg) ? compiler.localOf(arg) : null;
        if (args.length !== 1 || found?.kind !== 'context') compiler.fail(arg ?? args, '`super.canActivate()` takes the guard\'s `context` here');
        return canActivateArgs(found.name);
      }
      if (name === 'generateKey') {
        compiler.fail(args[0] ?? args, '`super.generateKey()` is not supported yet: the default key reads `context.getClass()` and `context.getHandler()`, and the `ExecutionContext` is not passed on to `generateKey()` here');
      }
      return args.map((arg) => {
        const found = ts.isIdentifier(arg) ? compiler.localOf(arg) : null;
        if (found?.kind === 'context') return undef;
        // `super.getTracker(req)`: the request object, passed on as it is.
        if (found?.kind === 'request') return local(found.name);
        return compiler.expression(arg);
      });
    },
    /** The package's methods (under hidden names for `super.x()`), and the ones the class does not have itself (`defined`). */
    methods(ownerId, defined) {
      const t = local('#t');
      const hit = local('#hit');
      const canActivate = {
        name: `${HIDDEN}canActivate`,
        params: ['#req', '#class', '#handler', '#meta'],
        async: true,
        body: [
          { kind: 'if', test: awaited(self(ownerId, 'shouldSkip', [undef])), then: [{ kind: 'return', value: yes }], otherwise: [] },
          {
            kind: 'forOf',
            name: '#throttler',
            iterable: pkg('list', [field('options')]),
            message: null,
            body: [
              { kind: 'const', name: '#t', value: pkg('resolve', [field('options'), local('#throttler'), local('#meta'), releaseArg]) },
              { kind: 'if', test: member(t, 'skip'), then: [{ kind: 'continue' }], otherwise: [] },
              { kind: 'const', name: '#tracker', value: awaited(self(ownerId, 'getTracker', [local('#req'), undef])) },
              {
                kind: 'const',
                name: '#key',
                value: defined.has('generateKey')
                  ? self(ownerId, 'generateKey', [undef, local('#tracker'), member(t, 'name')])
                  : pkg('key', [local('#class'), local('#handler'), member(t, 'name'), local('#tracker')]),
              },
              {
                kind: 'const',
                name: '#hit',
                value: awaited({
                  kind: 'methodCall',
                  receiver: { kind: 'dependency', name: 'storageService' },
                  class: null,
                  method: 'increment',
                  args: [local('#key'), member(t, 'ttl'), member(t, 'limit'), member(t, 'blockDuration'), member(t, 'name')],
                }),
              },
              {
                kind: 'if',
                test: member(hit, 'isBlocked'),
                then: [
                  { kind: 'expression', value: pkg('retryAfter', [local('#req'), t, hit]) },
                  { kind: 'expression', value: awaited(self(ownerId, 'throwThrottlingException', [undef, pkg('detail', [t, local('#key'), local('#tracker'), hit])])) },
                ],
                otherwise: [],
              },
              { kind: 'expression', value: pkg('headers', [local('#req'), t, hit]) },
            ],
          },
          { kind: 'return', value: yes },
        ],
      };
      const shouldSkip = (name) => ({ name, params: ['_context'], async: true, body: [{ kind: 'return', value: { kind: 'bool', value: false } }] });
      const getTracker = (name) => ({ name, params: ['req', '_context'], async: true, body: [{ kind: 'return', value: pkg('tracker', [field('options'), local('req'), releaseArg]) }] });
      const getErrorMessage = (name) => ({ name, params: ['_context', '_detail'], async: true, body: [{ kind: 'return', value: pkg('errorMessage', [field('options')]) }] });
      const throwThrottlingException = (name) => ({
        name,
        params: ['_context', 'detail'],
        async: true,
        body: [{ kind: 'rethrow', value: pkg('exception', [awaited(self(ownerId, 'getErrorMessage', [undef, local('detail')]))]) }],
      });
      const out = [
        canActivate,
        shouldSkip(`${HIDDEN}shouldSkip`),
        getTracker(`${HIDDEN}getTracker`),
        getErrorMessage(`${HIDDEN}getErrorMessage`),
        throwThrottlingException(`${HIDDEN}throwThrottlingException`),
      ];
      if (!defined.has('canActivate')) {
        out.push({
          name: 'canActivate',
          params: ['context'],
          paramKinds: ['context'],
          async: false,
          body: [{ kind: 'return', value: self(ownerId, `${HIDDEN}canActivate`, canActivateArgs('context')) }],
        });
      }
      if (!defined.has('shouldSkip')) out.push(shouldSkip('shouldSkip'));
      if (!defined.has('getTracker')) out.push(getTracker('getTracker'));
      if (!defined.has('getErrorMessage')) out.push(getErrorMessage('getErrorMessage'));
      if (!defined.has('throwThrottlingException')) out.push(throwThrottlingException('throwThrottlingException'));
      return out;
    },
  };
}
