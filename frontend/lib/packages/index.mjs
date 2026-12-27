// Supported packages: one module per package, by import specifier.
//
// The core frontend asks this registry about a symbol that a package declares. A
// package module says which of its exports it handles and how it reads them:
//
//   export default {
//     specifier: '@nestjs/serve-static',   // the import specifier
//     versions: ['>=12.1.1 <13.0.0'],     // installed versions the runtime reproduces
//     runtime: [['express', '>=5.3.0 <6.0.0'], ['serve-static', '>=2.2.1 <3.0.0'], ...],
//                                         // what it runs, resolved as Node loads it
//                                         // from the entry before (or from the
//                                         // package a third element names), and the
//                                         // versions of it the runtime reproduces
//     modules: { ServeStaticModule: { forRoot(context, call) { ... } } },
//   };
//
// A module method's reader checks the call's arguments (`values.mjs` evaluates
// literals) and returns the `options` JSON the translator's package module reads
// (crates/nest-ultrafast-translate/src/packages/), or null after reporting
// diagnostics. Packages that the registry does not list keep the core's diagnostics
// ("dynamic modules of packages are not supported yet").
//
// Besides `modules`, a package module may list the other kinds of export it handles
// (docs/architecture.md#packages):
//
//     injectables: { EventEmitter2: { methods: ['emit', 'emitAsync'] } },
//                  // exports that are injection tokens (a constructor parameter's
//                  // type, `@Inject(X)`), with the methods translated code may call
//                  // on a dependency of that type
//     enhancers: { CacheInterceptor: 'interceptor' },
//                  // enhancer classes, named by class in `@UseInterceptors()` or an
//                  // `APP_INTERCEPTOR` provider
//     enhancerFactories: { FileInterceptor: read },
//                  // functions that make an interceptor class per call
//                  // (`@UseInterceptors(FileInterceptor('file'))`, Nest's `mixin()`):
//                  // `read(context, call)` returns `{ name, options }` of the IR's
//                  // package enhancer (`name` unique per call), or null after reporting
//     decorators: { OnEvent: { method: read }, CacheTTL: { metadata: read } },
//                  // decorators on application classes: `method` ones are recorded on
//                  // the method (`{ specifier, name, options }`), `metadata` ones are
//                  // `SetMetadata` helpers whose reader returns `{ key, value }`
//     factories: { createObserveModule: { read, returns: { ObserveModule: 'module',
//                  ObserveInstrument: 'instrument' } } },
//                  // functions called once at the top level of a file, as
//                  // `export const { A, B } = f(options)`, whose result's properties are
//                  // modules (`A.forRoot()` reads `modules.A`) or the `instrument` of
//                  // `NestFactory.create()`; `read` checks the call's options
//     staticModules: ['ConfigModule'],
//                  // module classes the application may import as they are
//                  // (`imports: [ConfigModule]`): the IR's `package` record has the
//                  // method `''`
//     topLevel: ['registerAs'],
//                  // functions the application may call at the top level of a file
//                  // (`export default registerAs(...)`); the readers that use what
//                  // they return check the call
//     bases: { AuthGuard: read },
//                  // functions of the package whose result an application class
//                  // extends (`class JwtAuthGuard extends AuthGuard('jwt')`, read by
//                  // `readPackageBase()`): `read(context, call)` returns what the class
//                  // gets from it (its `super(...)` statements, the methods it inherits,
//                  // what `super.method()` calls) as IR the class's own code joins
//     classBases: { PrismaClient: read },
//                  // classes of the package an application class extends as they are
//                  // (`class PrismaService extends PrismaClient`), read like `bases`
//                  // with the class name instead of a call
//     declares(fileName) => dir | null,
//                  // declaration files outside the package's directory that are its
//                  // own (the generated `.prisma/client` of `@prisma/client`)
//     memberCall(context, call, callee) => { ir } | { problem, node } | undefined,
//     taggedTemplate(context, node) => { ir } | { problem, node } | undefined,
//                  // tagged templates the package recognizes by their tag (Prisma's
//                  // `<client>.$queryRaw\`...\`` and `Prisma.sql\`...\``)
//                  // method calls the package recognizes by their receiver's type
//                  // (Prisma's `<client>.<model>.findMany(args)`): `context` has the
//                  // checker and `expression(node)` to compile an argument
//     throwables: { ThrottlerException: { function: 'throttler.exception', arguments: 1 } },
//                  // error classes the application may throw (`throw new X(...)`, at most
//                  // `arguments` arguments): the IR rethrows what the package function
//                  // `function` makes of the arguments
//     errors: { PrismaClientKnownRequestError: ['code', 'meta', 'clientVersion'] },
//                  // error classes the package throws: `e instanceof X` (also through a
//                  // namespace, `Prisma.X`) is supported, and a caught error narrowed to
//                  // one may be read by the listed own properties (runtime: the thrown
//                  // value's reproduced fields)
//     injectors: { InjectDataSource: read },
//                  // parameter decorators that name an injection token
//                  // (`@InjectDataSource()` = `@Inject(DataSource)`): `read(context,
//                  // args, node)` returns the IR token, or null after a diagnostic
//     tokenSpecifier: '@nestjs/typeorm',
//                  // the package whose support provides this package's injectables
//                  // (typeorm's `DataSource` comes from @nestjs/typeorm's module); its
//                  // calls at the top level of a file Node never loads are not read
//     functions: { In: 'typeorm.In' },
//                  // functions the application's code may call: an IR `package` call
//                  // of that name (runtime `packages::call`)
//     objects: { SelectQueryBuilder: { function: 'typeorm.qb', methods: ['where'],
//                  argument, arguments, properties } },
//                  // classes of the package whose instances the application's code
//                  // holds (typeorm's query builders): a method call on a value of that
//                  // type is an IR `package` call of `function` with the object, the
//                  // method's name and the arguments (`argument(project, node)` may read
//                  // one as the package's own value); other methods are refused. With
//                  // `arguments` (`{ method: n }`, 0 for the others), a call with more
//                  // is refused; with `properties`, reading one of them (a getter:
//                  // cron's `job.isActive`) is the same call without arguments, and
//                  // reading any other property of the object is refused
//     newables: { CronJob: read },
//                  // classes the application creates with `new X(...)`: `read(context,
//                  // node)` returns the IR (`context.expression(n)`,
//                  // `context.functionValue(n, options)` compile an argument,
//                  // `context.fail(n, message)` refuses one, `context.dir` is the
//                  // installed package)
//     statics: { CronJob: { from: read } },
//                  // static methods the application calls (`CronJob.from(...)`), read
//                  // like `newables`
//     value: (project, node) => IR | undefined,
//                  // expressions the package reads as values of its own (typeorm's
//                  // entity classes in `entities: [...]`)
//     schema(context, node) => tree | null,
//                  // a schema `const`'s initializer, read as the static tree of the IR's
//                  // `schemas` (zod, valibot: ../standard-schema.mjs); `context` has
//                  // `fail(node, message)`, `follow(identifier, specifier)` for a schema
//                  // `const` it names and `transform(fn, help)` to compile a function
//     topLevelCall(name, call) => message | null,
//                  // a call of the package at the top level of a file: refused with the
//                  // message, or left as it is
//     check(project, bag, loaded) => void,
//                  // a check over the application's files (`loaded(file)`: whether Node
//                  // loads it), run once per build: @nestjs/schedule refuses the
//                  // application's own imports of `cron` there
//     inert: { ApiTags: { on: ['class', 'method'], read } },
//                  // decorators that only record metadata nothing reads while the
//                  // application runs (@nestjs/swagger's): left out of the build, wherever
//                  // they are; `on` lists where they may be (`class`, `method`,
//                  // `property`, `accessor`), `read(context, args, node)` checks their
//                  // arguments, which still run when the class is defined
//                  // (`context.check(arg)`: values.mjs `loadTimeProblem`, with the
//                  // package's `allowCall(project, call)`); `metadataKeyPrefix` names
//                  // the keys they write, which a `Reflector` read may not ask for
//
// A module method's reader gets `context.provide(provider)` too: an IR provider
// (`useFactory` with a factory compiled by `compileFactory`, frontend/lib/handler.mjs)
// that the call's module provides besides what the translator's package module adds.
// `@nestjs/config` makes its configuration factories so. `context.factoryProvider(token,
// fn, inject)` reads `{ provide, useFactory, inject }` as the application's own custom
// provider would be, and `context.imports(elements)` gives the call's module those
// `imports` entries (`JwtModule.registerAsync()`).
//
// `versions` and `runtime` take the version specs of ../versions.mjs: a range
// `>=a.b.c <x.y.z` of releases from the tested version to the next major (0.x: the next
// minor), or an exact version where a newer one could answer differently unseen
// (docs/architecture.md#version-policy). The translator reads the same specs.

import fs from 'node:fs';
import path from 'node:path';

import { Code } from '../diagnostics.mjs';
import { resolveSymbol } from '../symbols.mjs';
import { LoadOrder } from '../loadorder.mjs';
import { emitApp } from '../swagger-capture.mjs';
import { checkVersions, packageDirOf, readVersion } from '../versions.mjs';
import ts from 'typescript';

import cacheManager from './cache-manager.mjs';
import config from './config.mjs';
import cron from './cron.mjs';
import eventEmitter from './event-emitter.mjs';
import hbs from './hbs.mjs';
import jwt from './jwt.mjs';
import luxon from './luxon.mjs';
import multer from './multer.mjs';
import observe from './observe.mjs';
import passport from './passport.mjs';
import prisma from './prisma.mjs';
import schedule from './schedule.mjs';
import serveStatic from './serve-static.mjs';
import swagger from './swagger.mjs';
import throttler from './throttler.mjs';
import typeormModule, { typeorm } from './typeorm.mjs';
import valibot from './valibot.mjs';
import websockets from './websockets.mjs';
import zod from './zod.mjs';
import { loadTimeProblem, unwrap } from './values.mjs';

// cron before @nestjs/schedule: the cron nested in @nestjs/schedule's own `node_modules`
// declares `CronJob` too, and its declarations are cron's.
export const PACKAGES = [serveStatic, cacheManager, eventEmitter, observe, config, swagger, jwt, passport, typeormModule, typeorm, prisma, multer, throttler, cron, luxon, schedule, zod, valibot, hbs, websockets];

/**
 * Package modules whose readers have not landed yet (none since M17). They are left out
 * of `PACKAGES`, so nothing above finds them and the build refuses their forms with the
 * core's diagnostics, as before they existed. The change that lands a package's readers
 * moves it into `PACKAGES`.
 */
export const PENDING_PACKAGES = [];

const HELP = `nest-ultrafast supports ${PACKAGES.map((p) => `${p.specifier} ${p.versions.join(' or ')}`).join(', ')}`;

/** The registered package that declares `declaration`, and its installed directory. */
export function packageOf(declaration) {
  const file = declaration.getSourceFile().fileName;
  for (const pkg of PACKAGES) {
    const dir = packageDirOf(file, pkg.specifier) ?? pkg.declares?.(file);
    if (dir) return { pkg, dir };
  }
  return null;
}

/**
 * `Export.method(...)` of a package in a module's `imports`: the IR's `package`
 * record, null after a diagnostic, or undefined when no registered package declares
 * the class (the caller reports it as before).
 */
export function readPackageModule(project, bag, call, owner, method, hooks = {}) {
  const found = packageOf(owner);
  if (!found) return undefined;
  const { pkg, dir } = found;
  const name = owner.name.text;
  const versionProblem = checkVersions(pkg, dir);
  if (versionProblem) {
    bag.at(call, Code.PACKAGE, versionProblem, { help: HELP });
    return null;
  }
  const reader = Object.hasOwn(pkg.modules, name) && Object.hasOwn(pkg.modules[name], method) ? pkg.modules[name][method] : null;
  if (!reader) {
    const supported = Object.entries(pkg.modules).flatMap(([cls, methods]) => Object.keys(methods).map((m) => `\`${cls}.${m}()\``));
    bag.at(call, Code.PACKAGE, `\`${name}.${method}()\` of ${pkg.specifier} is not supported yet`, { help: `nest-ultrafast supports ${supported.join(', ')} of ${pkg.specifier}` });
    return null;
  }
  const problems = [];
  const providers = [];
  const imports = [];
  const context = {
    project,
    bag,
    report: (node, message) => problems.push({ node, message }),
    provide: (provider) => providers.push(provider),
    // `{ provide: token, useFactory: fn, inject: list }`, read as the application's own
    // custom provider (null after a diagnostic).
    factoryProvider: (token, fn, list) => hooks.factoryProvider?.(token, fn, list, bag.source(fn)) ?? null,
    // Entries of the dynamic module's `imports`, read as the application's.
    imports: (elements) => imports.push(...elements),
  };
  const options = reader(context, call);
  for (const { node, message } of problems) bag.at(node, Code.PACKAGE, message, { help: pkg.help });
  if (problems.length > 0 || options === null) return null;
  return { specifier: pkg.specifier, version: readVersion(dir), export: name, method, options, providers, imports };
}

/**
 * A module class of a registered package imported as it is (`imports: [ConfigModule]`):
 * the IR's `package` record (`method: ''`), null after a diagnostic, or undefined when no
 * registered package declares the class (the caller reports it as before).
 */
export function readPackageStaticModule(bag, node, owner) {
  const found = packageOf(owner);
  if (!found) return undefined;
  const { pkg, dir } = found;
  const name = owner.name.text;
  if (!(pkg.staticModules ?? []).includes(name)) {
    const methods = Object.keys(pkg.modules[name] ?? {}).map((m) => `\`${name}.${m}()\``);
    bag.at(node, Code.PACKAGE, `importing \`${name}\` of ${pkg.specifier} by itself is not supported yet`, {
      help: methods.length > 0 ? `nest-ultrafast supports ${methods.join(', ')} of ${pkg.specifier}` : HELP,
    });
    return null;
  }
  if (!supported(bag, node, pkg, dir)) return null;
  return { specifier: pkg.specifier, version: readVersion(dir), export: name, method: '', options: {}, providers: [] };
}

/**
 * `X(...)` in `class A extends X(...)` where `X` is a base of a registered package
 * (`PassportStrategy(Strategy)`, `AuthGuard('jwt')`): what the class gets from it (the
 * package's reader, with `specifier`), null after a diagnostic, or undefined when `node`
 * is no such call.
 */
export function readPackageBase(project, bag, node) {
  node = unwrap(node);
  const isCall = ts.isCallExpression(node);
  if (!isCall && !ts.isIdentifier(node)) return undefined;
  const found = packageOfSymbol(resolveSymbol(project.checker, isCall ? unwrap(node.expression) : node));
  const kind = isCall ? 'bases' : 'classBases';
  if (!found || !Object.hasOwn(found.pkg[kind] ?? {}, found.name)) return undefined;
  const { pkg, dir, name } = found;
  if (!supported(bag, node, pkg, dir)) return null;
  const problems = [];
  const base = pkg[kind][name]({ project, report: (at, message) => problems.push({ node: at, message }) }, node);
  for (const { node: at, message } of problems) bag.at(at, Code.PACKAGE, message, { help: pkg.help });
  if (problems.length > 0 || !base) return null;
  return { ...base, specifier: pkg.specifier, help: pkg.help };
}

/** Whether `declaration` is a module class of a registered package (`JwtModule`, `ConfigModule`). */
export function isPackageModuleClass(declaration) {
  const found = packageOf(declaration);
  const name = declaration.name?.text;
  return Boolean(found && name && (Object.hasOwn(found.pkg.modules ?? {}, name) || (found.pkg.staticModules ?? []).includes(name)));
}

/** The registered package that declares `symbol` (one of its declarations). */
function packageOfSymbol(symbol) {
  for (const declaration of symbol?.declarations ?? []) {
    const found = packageOf(declaration);
    if (found) return { ...found, name: symbol.name };
  }
  return null;
}

/** False after reporting that the installed versions are not supported. */
function supported(bag, node, pkg, dir) {
  const problem = checkVersions(pkg, dir);
  if (problem) bag.at(node, Code.PACKAGE, problem, { help: HELP });
  return !problem;
}

function listed(pkg, kind) {
  const names = Object.keys(pkg[kind] ?? {});
  return names.length === 0 ? `nothing of this kind from ${pkg.specifier}` : `${names.map((n) => `\`${n}\``).join(', ')} of ${pkg.specifier}`;
}

/**
 * An injection token a registered package exports (`EventEmitter2` as a constructor
 * parameter's type or in `@Inject()`): the IR token, null after a diagnostic, or
 * undefined when no registered package declares `node`'s symbol.
 */
export function readPackageToken(checker, bag, node) {
  const found = packageOfSymbol(resolveSymbol(checker, node));
  if (!found) return undefined;
  const { pkg, dir, name } = found;
  if (!Object.hasOwn(pkg.injectables ?? {}, name)) {
    bag.at(node, Code.PACKAGE, `injecting \`${name}\` of ${pkg.specifier} is not supported yet`, { help: `nest-ultrafast injects ${listed(pkg, 'injectables')}` });
    return null;
  }
  if (!supported(bag, node, pkg, dir)) return null;
  return { kind: 'package', specifier: pkg.tokenSpecifier ?? pkg.specifier, name };
}

/**
 * A parameter decorator of a registered package that names an injection token
 * (`@InjectDataSource()`): the IR token, null after a diagnostic, or undefined when no
 * registered package declares it as one.
 */
export function readPackageInjector(project, bag, decorator) {
  const found = packageOfSymbol(resolveSymbol(project.checker, decorator.callee));
  if (!found || !Object.hasOwn(found.pkg.injectors ?? {}, found.name)) return undefined;
  const { pkg, dir, name } = found;
  if (!supported(bag, decorator.node, pkg, dir)) return null;
  if (decorator.args === null) {
    bag.at(decorator.node, Code.PACKAGE, `\`@${decorator.text}\` must be called: \`@${decorator.text}()\``, { help: pkg.help });
    return null;
  }
  const problems = [];
  const token = pkg.injectors[name]({ project, report: (node, message) => problems.push({ node, message }) }, decorator.args, decorator.node);
  for (const { node, message } of problems) bag.at(node, Code.PACKAGE, message, { help: pkg.help });
  return problems.length > 0 ? null : token;
}

/**
 * The methods translated code may call on a dependency whose declared type is a
 * registered package's injectable (`{ specifier, name, methods }`), or undefined.
 */
export function packageTypeMethods(checker, typeName) {
  const found = packageOfSymbol(resolveSymbol(checker, typeName));
  if (!found || !Object.hasOwn(found.pkg.injectables ?? {}, found.name)) return undefined;
  return { specifier: found.pkg.specifier, name: found.name, methods: found.pkg.injectables[found.name].methods };
}

/**
 * An enhancer class of a registered package (`CacheInterceptor`): the IR enhancer,
 * null after a diagnostic, undefined when no registered package declares it.
 */
export function readPackageEnhancer(checker, bag, node, reference, kind, { isNew, instanceOnly }) {
  const found = packageOfSymbol(resolveSymbol(checker, reference));
  if (!found) return undefined;
  const { pkg, dir, name } = found;
  if ((pkg.enhancers ?? {})[name] !== kind) {
    bag.at(node, Code.PACKAGE, `\`${name}\` of ${pkg.specifier} is not supported as ${kind === 'interceptor' ? 'an' : 'a'} ${kind} yet`, { help: `nest-ultrafast supports ${listed(pkg, 'enhancers')}` });
    return null;
  }
  if (isNew || instanceOnly) {
    bag.at(node, Code.PACKAGE, `\`${name}\` of ${pkg.specifier} is supported by class only (\`@UseInterceptors(${name})\` or \`{ provide: APP_INTERCEPTOR, useClass: ${name} }\`): Nest creates it with its dependencies`);
    return null;
  }
  if (!supported(bag, node, pkg, dir)) return null;
  return { kind: 'package', specifier: pkg.specifier, name };
}

/**
 * `X(...)` in `@UseInterceptors(X(...))` where `X` makes an interceptor class
 * (`enhancerFactories`): the IR enhancer, null after a diagnostic, or undefined when
 * `node` is no such call.
 */
export function readPackageEnhancerFactory(project, bag, node, kind, { instanceOnly }) {
  node = unwrap(node);
  if (!ts.isCallExpression(node)) return undefined;
  const found = packageOfSymbol(resolveSymbol(project.checker, unwrap(node.expression)));
  if (!found || !Object.hasOwn(found.pkg.enhancerFactories ?? {}, found.name)) return undefined;
  const { pkg, dir, name } = found;
  if (kind !== 'interceptor') {
    bag.at(node, Code.PACKAGE, `\`${name}()\` of ${pkg.specifier} makes an interceptor, not a ${kind}`, { help: pkg.help });
    return null;
  }
  if (instanceOnly) {
    bag.at(node, Code.PACKAGE, `\`${name}()\` of ${pkg.specifier} is supported in \`@UseInterceptors()\` only: Nest creates the class it makes in the controller's module`, { help: pkg.help });
    return null;
  }
  if (!supported(bag, node, pkg, dir)) return null;
  const problems = [];
  const read = pkg.enhancerFactories[name]({ project, bag, dir, report: (at, message) => problems.push({ node: at, message }) }, node);
  for (const { node: at, message } of problems) bag.at(at, Code.PACKAGE, message, { help: pkg.help });
  if (problems.length > 0 || !read) return null;
  return { kind: 'package', specifier: pkg.specifier, name: read.name, options: read.options };
}

/**
 * A method call a registered package recognizes by its receiver (`memberCall`: Prisma's
 * model delegates): `{ ir }`, `{ problem, node, help }`, or undefined.
 */
export function packageTaggedTemplate(context, node) {
  for (const pkg of PACKAGES) {
    const found = pkg.taggedTemplate?.(context, node);
    if (found) return found.problem ? { ...found, help: pkg.help } : found;
  }
  return undefined;
}

export function packageMemberCall(context, call, callee) {
  if (!ts.isPropertyAccessExpression(callee) || !ts.isIdentifier(callee.name)) return undefined;
  for (const pkg of PACKAGES) {
    const found = pkg.memberCall?.(context, call, callee);
    if (found) return found.problem ? { ...found, help: pkg.help } : found;
  }
  return undefined;
}

/**
 * The error class of a registered package `node` names (`errors`; an identifier or a
 * namespace member such as `Prisma.PrismaClientKnownRequestError`): `{ name, fields }`,
 * `{ problem, help }` when the installed version is not supported, or undefined.
 */
export function packageErrorClass(checker, node) {
  const inner = unwrap(node);
  const name = ts.isIdentifier(inner) ? inner : ts.isPropertyAccessExpression(inner) && ts.isIdentifier(inner.name) ? inner.name : null;
  if (!name) return undefined;
  return errorOfSymbol(resolveSymbol(checker, name));
}

/** The same for the static type of a value (a caught error TypeScript narrowed). */
export function packageErrorOfType(checker, type) {
  return errorOfSymbol(type?.getSymbol());
}

/**
 * `new X(...)` in `throw new X(...)` where `X` is an error class a registered package lets
 * the application throw (`throwables`): `{ function, arguments }`, `{ problem, help }`
 * when the installed version is not supported, or undefined.
 */
export function packageThrowable(checker, node) {
  const found = packageOfSymbol(resolveSymbol(checker, unwrap(node)));
  if (!found || !Object.hasOwn(found.pkg.throwables ?? {}, found.name)) return undefined;
  const problem = checkVersions(found.pkg, found.dir);
  return problem ? { problem, help: HELP } : { name: found.name, ...found.pkg.throwables[found.name] };
}

function errorOfSymbol(symbol) {
  const found = packageOfSymbol(symbol);
  if (!found || !Object.hasOwn(found.pkg.errors ?? {}, found.name)) return undefined;
  const problem = checkVersions(found.pkg, found.dir);
  return problem ? { problem, help: HELP } : { name: found.name, fields: found.pkg.errors[found.name] };
}

/**
 * A call of a registered package's function (typeorm's `In([...])`): `{ function }` (the
 * IR `package` expression's name), `{ problem, help }` when the installed version is not
 * supported, or undefined when no registered package declares it as one (`functions`).
 */
export function packageFunctionOf(checker, callee) {
  const found = packageOfSymbol(resolveSymbol(checker, unwrap(callee)));
  if (!found || !Object.hasOwn(found.pkg.functions ?? {}, found.name)) return undefined;
  const problem = checkVersions(found.pkg, found.dir);
  return problem ? { problem, help: HELP } : { function: found.pkg.functions[found.name] };
}

/**
 * A method call on an object of a registered package (`objects`: typeorm's query
 * builders), by the type of its receiver: `{ function, argument }`, `{ problem, help }`
 * for a method or version that is not supported, or undefined.
 */
export function packageMethodOf(checker, callee) {
  const type = checker.getTypeAtLocation(unwrap(callee.expression));
  const found = packageOfSymbol(type.getSymbol() ?? type.aliasSymbol);
  if (!found || !Object.hasOwn(found.pkg.objects ?? {}, found.name)) return undefined;
  const problem = checkVersions(found.pkg, found.dir);
  if (problem) return { problem, help: HELP };
  const object = found.pkg.objects[found.name];
  const method = callee.name.text;
  if (!object.methods.includes(method)) {
    return { problem: `\`${method}()\` of \`${found.name}\` (${found.pkg.specifier}) is not supported yet`, help: `nest-ultrafast supports ${object.methods.map((m) => `\`${m}()\``).join(', ')} of \`${found.name}\`` };
  }
  const max = object.arguments ? (object.arguments[method] ?? 0) : undefined;
  return { function: object.function, argument: object.argument, max, name: found.name, specifier: found.pkg.specifier, help: found.pkg.help };
}

/**
 * A property read on an object of a registered package whose spec lists `properties`
 * (cron's `job.isActive`): `{ function }` for a listed one, `{ problem, help }` for any
 * other, or undefined.
 */
export function packagePropertyOf(checker, member) {
  const type = checker.getTypeAtLocation(unwrap(member.expression));
  const found = packageOfSymbol(type.getSymbol() ?? type.aliasSymbol);
  if (!found || !Object.hasOwn(found.pkg.objects ?? {}, found.name)) return undefined;
  const object = found.pkg.objects[found.name];
  if (!object.properties) return undefined;
  const problem = checkVersions(found.pkg, found.dir);
  if (problem) return { problem, help: HELP };
  const name = member.name.text;
  if (object.properties.includes(name)) return { function: object.function };
  const supported = [...object.properties.map((p) => `\`${p}\``), ...object.methods.map((m) => `\`${m}()\``)];
  const what = object.methods.includes(name) ? `reading \`${name}\` of \`${found.name}\` (${found.pkg.specifier}) without calling it` : `\`${name}\` of \`${found.name}\` (${found.pkg.specifier})`;
  return { problem: `${what} is not supported yet`, help: `nest-ultrafast supports ${supported.join(', ')} of \`${found.name}\`` };
}

/**
 * The registered package object `node`'s value is typed as, by name (`CronJob`), when
 * the package lists `properties` for it (cron's and luxon's objects), or null.
 */
export function packageObjectName(checker, node) {
  return packageObjectOfType(checker.getNonNullableType(checker.getTypeAtLocation(unwrap(node))));
}

/**
 * The object of a registered package a type is (luxon's `DateTime`): `{ name, specifier,
 * help }`, else null.
 */
export function packageObjectOfType(type) {
  const found = packageOfSymbol(type.getSymbol() ?? type.aliasSymbol);
  return found && found.pkg.objects?.[found.name]?.properties ? { name: found.name, specifier: found.pkg.specifier, help: found.pkg.help } : null;
}

/**
 * `new X(...)` of a class a registered package lets the application create
 * (`newables`): `{ read, dir, help }`, `{ problem, help }`, or undefined.
 */
export function packageNewable(checker, callee) {
  const found = packageOfSymbol(resolveSymbol(checker, unwrap(callee)));
  if (!found || !Object.hasOwn(found.pkg.newables ?? {}, found.name)) return undefined;
  const problem = checkVersions(found.pkg, found.dir);
  if (problem) return { problem, help: HELP };
  return { read: found.pkg.newables[found.name], dir: found.dir, help: found.pkg.help };
}

/**
 * `X.method(...)` of a class of a registered package that lists static methods
 * (`statics`): `{ read, dir, help }`, `{ problem, help }` for another method or version,
 * or undefined.
 */
export function packageStaticOf(checker, callee) {
  const found = packageOfSymbol(resolveSymbol(checker, unwrap(callee.expression)));
  if (!found || !Object.hasOwn(found.pkg.statics ?? {}, found.name)) return undefined;
  const methods = found.pkg.statics[found.name];
  const name = callee.name.text;
  if (!Object.hasOwn(methods, name)) {
    return { problem: `\`${found.name}.${name}()\` of ${found.pkg.specifier} is not supported yet`, help: found.pkg.help };
  }
  const problem = checkVersions(found.pkg, found.dir);
  if (problem) return { problem, help: HELP };
  return { read: methods[name], dir: found.dir, help: found.pkg.help };
}

/**
 * An expression a registered package reads as a value of its own (`value(project, node)`:
 * typeorm's entity classes in `entities: [...]`, its migrations in `migrations: [...]`),
 * `{ problem }` for a form of it that is not supported, or undefined.
 */
export function packageValueOf(checker, node, program) {
  for (const pkg of PACKAGES) {
    const value = pkg.value?.({ checker, program }, node);
    if (value) return value;
  }
  return undefined;
}

/** Whether a decorator is a registered package's method decorator (`@OnEvent()`). */
export function isPackageMethodDecorator(checker, decorator) {
  const found = packageOfSymbol(resolveSymbol(checker, decorator.callee));
  return Boolean(found && Object.hasOwn(found.pkg.decorators ?? {}, found.name) && found.pkg.decorators[found.name].method);
}

/**
 * A decorator of a registered package on an application class or member:
 * `{ method: { specifier, name, options, source } }` for a decorator recorded on the
 * method (`@OnEvent()`), `{ metadata: { key, value } }` for a `SetMetadata` helper
 * (`@CacheTTL()`, `value` a JavaScript literal), null after a diagnostic, undefined
 * when no registered package declares it.
 */
export function readPackageDecorator(project, bag, decorator, where) {
  const found = packageOfSymbol(resolveSymbol(project.checker, decorator.callee));
  if (!found) return undefined;
  const { pkg, dir, name } = found;
  if (Object.hasOwn(pkg.inert ?? {}, name)) {
    // Read, wherever it is, by `checkInertDecorators`; nothing to record.
    if (where === 'class' || where === 'route') return { inert: true };
    bag.at(decorator.node, Code.PACKAGE, `\`@${decorator.text}\` of ${pkg.specifier} is supported on controllers, route handlers, DTOs and classes created with \`new\` only`, { help: pkg.help });
    return null;
  }
  const spec = Object.hasOwn(pkg.decorators ?? {}, name) ? pkg.decorators[name] : null;
  const kind = spec?.method ? 'method' : spec?.metadata ? 'metadata' : null;
  if (!kind || (kind === 'method' && where !== 'method')) {
    const what = kind ? `on ${where === 'class' ? 'a class' : 'a route handler'}` : '';
    bag.at(decorator.node, Code.PACKAGE, `\`@${decorator.text}\` of ${pkg.specifier} is not supported ${what || 'yet'}`.trim(), { help: `nest-ultrafast supports ${listed(pkg, 'decorators')}` });
    return null;
  }
  if (!supported(bag, decorator.node, pkg, dir)) return null;
  if (decorator.args === null) {
    bag.at(decorator.node, Code.PACKAGE, `\`@${decorator.text}\` must be called`);
    return null;
  }
  const problems = [];
  const read = spec[kind]({ project, report: (node, message) => problems.push({ node, message }) }, decorator.args, decorator.node);
  for (const { node, message } of problems) bag.at(node, Code.PACKAGE, message, { help: pkg.help });
  if (problems.length > 0 || read === null) return null;
  if (kind === 'metadata') return { metadata: read };
  return { method: { specifier: pkg.specifier, name, options: read, source: bag.source(decorator.node) } };
}

/**
 * Whether a decorator is a registered package's decorator that only records metadata
 * (`@ApiProperty()`): the class readers leave it out, `checkInertDecorators` reads it.
 */
export function isInertPackageDecorator(checker, decorator) {
  const found = packageOfSymbol(resolveSymbol(checker, decorator.callee));
  return Boolean(found && Object.hasOwn(found.pkg.inert ?? {}, found.name));
}

/**
 * The registered package whose decorators write metadata under `key`
 * (`swagger/apiOperation`), or null: the build does not record that metadata.
 */
export function packageOfMetadataKey(key) {
  return PACKAGES.find((pkg) => pkg.metadataKeyPrefix && key.startsWith(pkg.metadataKeyPrefix)) ?? null;
}

/**
 * Every decorator of a registered package that only records metadata (`inert`), in every
 * file of the application that Node loads: where it is, whether it is called, and its
 * arguments, which run when the class is defined. The class readers then leave these
 * decorators out wherever they accept them.
 */
function checkInertDecorators(project, bag) {
  const { program, checker } = project;
  if (!project.entryFile) return;
  const loads = (project.loads ??= new LoadOrder(project));
  const versionOk = new Map();
  const where = (node) => {
    if (ts.isClassLike(node)) return 'class';
    if (ts.isMethodDeclaration(node)) return 'method';
    if (ts.isPropertyDeclaration(node)) return 'property';
    if (ts.isGetAccessorDeclaration(node) || ts.isSetAccessorDeclaration(node)) return 'accessor';
    return 'parameter';
  };
  const check = (decorator, host) => {
    const call = ts.isCallExpression(decorator.expression) ? decorator.expression : null;
    const callee = call ? call.expression : decorator.expression;
    const found = packageOfSymbol(resolveSymbol(checker, callee));
    if (!found || !Object.hasOwn(found.pkg.inert ?? {}, found.name)) return;
    const { pkg, dir, name } = found;
    if (!versionOk.has(pkg)) versionOk.set(pkg, supported(bag, decorator, pkg, dir));
    if (!versionOk.get(pkg)) return;
    const spec = pkg.inert[name];
    const text = callee.getText();
    if (!call) {
      bag.at(decorator, Code.PACKAGE, `\`@${text}\` must be called: \`@${text}()\``, { help: pkg.help });
      return;
    }
    const at = where(decorator.parent);
    if (!spec.on.includes(at)) {
      const places = { class: 'a class', method: 'a method', property: 'a field', accessor: 'a getter or setter' };
      bag.at(decorator, Code.PACKAGE, `\`@${text}\` of ${pkg.specifier} applies to ${spec.on.map((p) => places[p]).join(' or ')}, not to ${places[at] ?? 'a parameter'}`, { help: pkg.help });
      return;
    }
    const report = (node, message) => bag.at(node, Code.PACKAGE, message, { help: pkg.help });
    const allowCall = (c) => Boolean(pkg.allowCall?.(project, c));
    const context = {
      project,
      name,
      report,
      check: (arg) => {
        const problem = loadTimeProblem(project, arg, host, { allowCall });
        if (problem) report(problem.node, `\`@${text}()\`: ${problem.message}`);
      },
    };
    spec.read(context, [...call.arguments], decorator);
  };
  for (const file of program.getSourceFiles()) {
    if (file.isDeclarationFile || file.fileName.split(path.sep).join('/').includes('/node_modules/')) continue;
    // A file Node never loads defines no class.
    if (!loads.bodyStart.has(file)) continue;
    const visit = (node) => {
      if (ts.isClassLike(node)) {
        for (const decorator of ts.getDecorators(node) ?? []) check(decorator, node);
        for (const member of node.members) {
          for (const decorator of (ts.canHaveDecorators(member) && ts.getDecorators(member)) || []) check(decorator, node);
          for (const parameter of member.parameters ?? []) {
            for (const decorator of ts.getDecorators(parameter) ?? []) check(decorator, node);
          }
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
}

/**
 * The compiler plugin of a package in nest-cli.json (`compilerOptions.plugins`). The
 * @nestjs/swagger plugin rewrites the JavaScript that `nest build` emits with the tsc
 * and webpack builders (plugin/visitors/*.js): each DTO class gets a static
 * `_OPENAPI_METADATA_FACTORY()` that returns every field's initializer as `default` and
 * its enum as an eager reference (`require("./role.enum").Role`), which `@ApiProperty()`
 * calls while the class is defined, and each route handler gets an `@ApiResponse()` whose
 * `type` is `require()`d right away. That runs field initializers and loads files at a
 * different point than the source says, which the build does not reproduce. Every other
 * plugin (@nestjs/graphql's, a custom transformer) rewrites the emitted JavaScript too, so
 * each entry is NU0010 with the tsc and webpack builders. With the swc builder plugins only
 * write `metadata.ts` (for `SwaggerModule.loadPluginMetadata()` and the like).
 */
const SWAGGER_PLUGIN_HELP = "nest-ultrafast reproduces @nestjs/swagger's compiler plugin with the tsc builder (nest-cli.json's default), whose JavaScript it emits with the application's own TypeScript; or build with the swc builder, which only generates `metadata.ts` from it";

function checkCompilerPlugins(project, bag) {
  const nest = project.nest;
  if (!nest?.file) return;
  const plugins = nest.get('compilerOptions', 'plugins');
  if (!Array.isArray(plugins)) return;
  const builder = nest.get('compilerOptions', 'webpack') === true ? 'webpack' : (() => {
    const value = nest.get('compilerOptions', 'builder') ?? 'tsc';
    return typeof value === 'string' ? value : value?.type;
  })();
  if (builder === 'swc') return;
  const text = fs.readFileSync(nest.file, 'utf8');
  const plugsAt = Math.max(0, text.indexOf('"plugins"'));
  for (const entry of plugins) {
    const name = typeof entry === 'string' ? entry : entry?.name;
    const at = typeof name === 'string' ? text.indexOf(`"${name}"`, plugsAt) : -1;
    const before = text.slice(0, at < 0 ? plugsAt : at);
    const line = before.split('\n').length;
    const column = before.length - before.lastIndexOf('\n');
    if (name === swagger.specifier && builder === 'tsc') {
      // M16: the build emits the application with the plugin (../swagger-capture.mjs):
      // the files it loads earlier are in the load order (../loadorder.mjs), and its
      // metadata only reaches `SwaggerModule.createDocument()`, run at build time.
      const emitted = emitApp(project);
      if (emitted.problem) {
        bag.inFile(nest.file, Code.PACKAGE, `the compiler plugin of @nestjs/swagger cannot be reproduced here: ${emitted.problem}`, { line, column, help: SWAGGER_PLUGIN_HELP });
      }
    } else if (name === swagger.specifier) {
      bag.inFile(nest.file, Code.PACKAGE, `the compiler plugin of @nestjs/swagger is not supported with the ${builder} builder: it adds code that runs while classes are defined (each DTO field's initializer as \`default\`, \`require()\` of the files that declare enums and response types) to what that builder emits, which the build does not reproduce`, {
        line,
        column,
        help: SWAGGER_PLUGIN_HELP,
      });
    } else {
      // Any other compiler plugin rewrites the emitted JavaScript too; reading the source
      // as written would silently differ from what `nest build` runs.
      bag.inFile(nest.file, Code.PACKAGE, `the compiler plugin ${typeof name === 'string' ? `\`${name}\`` : 'of this entry'} is not supported: with the ${builder} builder it rewrites the JavaScript that \`nest build\` emits, which the build does not reproduce`, {
        line,
        column,
        help: 'remove it from `compilerOptions.plugins`, or build with the swc builder',
      });
    }
  }
}

/**
 * The binding `ObserveModule` (or `ObserveInstrument`) of `export const { ... } = f()`
 * where `f` is a registered package's factory: `{ pkg, dir, factory, property, kind,
 * declaration, call }`, or null when `node` is no such binding.
 */
export function packageFactoryBinding(checker, node) {
  node = unwrap(node);
  if (!ts.isIdentifier(node)) return null;
  const declaration = resolveSymbol(checker, node)?.declarations?.[0];
  if (!declaration || !ts.isBindingElement(declaration) || !ts.isObjectBindingPattern(declaration.parent)) return null;
  const variable = declaration.parent.parent;
  if (!ts.isVariableDeclaration(variable) || !variable.initializer) return null;
  const call = unwrap(variable.initializer);
  if (!ts.isCallExpression(call)) return null;
  const found = packageOfSymbol(resolveSymbol(checker, unwrap(call.expression)));
  const factory = found && Object.hasOwn(found.pkg.factories ?? {}, found.name) ? found.pkg.factories[found.name] : null;
  if (!factory) return null;
  const property = (declaration.propertyName ?? declaration.name).getText();
  if (!Object.hasOwn(factory.returns, property)) return null;
  return { pkg: found.pkg, dir: found.dir, factory: found.name, property, kind: factory.returns[property], declaration, call };
}

/**
 * `ObserveModule.forRoot(...)` in `imports`, where `ObserveModule` is a module a
 * package's factory returned ([`packageFactoryBinding`]): the IR's `package` record, or
 * null after a diagnostic.
 */
export function readPackageFactoryModule(project, bag, call, binding, method) {
  const { pkg, dir, property, kind } = binding;
  if (kind !== 'module') {
    bag.at(call, Code.PACKAGE, `\`${property}\` of ${pkg.specifier} is not a module`, { help: pkg.help });
    return null;
  }
  if (!supported(bag, call, pkg, dir)) return null;
  const reader = Object.hasOwn(pkg.modules, property) && Object.hasOwn(pkg.modules[property], method) ? pkg.modules[property][method] : null;
  if (!reader) {
    const methods = Object.keys(pkg.modules[property] ?? {}).map((m) => `\`${property}.${m}()\``);
    bag.at(call, Code.PACKAGE, `\`${property}.${method}()\` of ${pkg.specifier} is not supported yet`, { help: `nest-ultrafast supports ${methods.join(', ')} of ${pkg.specifier}` });
    return null;
  }
  const problems = [];
  const options = reader({ project, report: (node, message) => problems.push({ node, message }) }, call);
  for (const { node, message } of problems) bag.at(node, Code.PACKAGE, message, { help: pkg.help });
  if (problems.length > 0 || options === null) return null;
  return { specifier: pkg.specifier, version: readVersion(dir), export: property, method, options };
}

/**
 * The `instrument` option of `NestFactory.create()`: `{ specifier, export }` when it is
 * the instrument a registered package's factory returned, null after a diagnostic,
 * undefined when it is no such binding.
 */
export function readPackageInstrument(checker, bag, node) {
  const binding = packageFactoryBinding(checker, node);
  if (!binding) return undefined;
  const { pkg, dir, property, kind } = binding;
  if (kind !== 'instrument') {
    bag.at(node, Code.BOOTSTRAP, `\`${property}\` of ${pkg.specifier} is not an instrument`, { help: pkg.help });
    return null;
  }
  if (!supported(bag, node, pkg, dir)) return null;
  return { specifier: pkg.specifier, export: property };
}

/**
 * The checks of registered packages over the whole program: the compiler plugins of
 * nest-cli.json (`checkCompilerPlugins`), the decorators that only record metadata
 * (`checkInertDecorators`), and calls of a registered package's exports at the top level
 * of the application's files (outside functions and classes), which run when the file
 * loads. A factory
 * (`createObserveModule()`) is read where the package module says, once per
 * application, in the form `export const { A, B } = f(options);`; any other such call
 * is reported, never left out.
 */
export function checkTopLevelPackageCalls(project, bag) {
  const { program, checker } = project;
  checkCompilerPlugins(project, bag);
  checkInertDecorators(project, bag);
  const factoryCalls = new Map();
  const loads = project.entryFile ? (project.loads ??= new LoadOrder(project)) : null;
  for (const pkg of PACKAGES) pkg.check?.(project, bag, (file) => !loads || loads.bodyStart.has(file));
  for (const file of program.getSourceFiles()) {
    if (file.isDeclarationFile || file.fileName.split(path.sep).join('/').includes('/node_modules/')) continue;
    const loaded = !loads || loads.bodyStart.has(file);
    for (const statement of file.statements) {
      const visit = (node) => {
        if (ts.isFunctionLike(node) || ts.isClassLike(node)) return;
        if (ts.isCallExpression(node) || ts.isNewExpression(node)) topLevelCall(node, statement, loaded);
        ts.forEachChild(node, visit);
      };
      // The entry file's statements are code (`readBootstrapCode` compiled or refused them).
      if (project.entryStatements?.has(statement)) continue;
      visit(statement);
    }
  }

  function topLevelCall(call, statement, loaded) {
    const found = packageOfSymbol(resolveSymbol(checker, unwrap(call.expression)));
    if (!found) return;
    const { pkg, dir, name } = found;
    // typeorm's `new DataSource(...)` in a file only the TypeORM CLI loads.
    if (pkg.tokenSpecifier && !loaded) return;
    // zod's and valibot's schemas: read where Nest validates with them.
    if (pkg.topLevelCall) {
      const problem = pkg.topLevelCall(name, call);
      if (problem) bag.at(call, Code.PACKAGE, problem, { help: pkg.help });
      return;
    }
    if (ts.isCallExpression(call) && (pkg.topLevel ?? []).includes(name)) {
      supported(bag, call, pkg, dir);
      return;
    }
    const factory = ts.isCallExpression(call) && Object.hasOwn(pkg.factories ?? {}, name) ? pkg.factories[name] : null;
    if (!factory) {
      bag.at(call, Code.PACKAGE, `\`${call.getText().split('(')[0]}()\` of ${pkg.specifier} at the top level of a file is not supported yet`, { help: pkg.help });
      return;
    }
    const form = `\`export const { ${Object.keys(factory.returns).join(', ')} } = ${name}();\``;
    const declarations = ts.isVariableStatement(statement) ? statement.declarationList.declarations : [];
    const [declaration] = declarations;
    const pattern = declarations.length === 1 && declaration.initializer && unwrap(declaration.initializer) === call && ts.isObjectBindingPattern(declaration.name)
      ? declaration.name
      : null;
    if (!pattern || !(statement.declarationList.flags & ts.NodeFlags.Const)) {
      bag.at(call, Code.PACKAGE, `\`${name}()\` of ${pkg.specifier} is supported only as ${form} at the top level of a file`, { help: pkg.help });
      return;
    }
    for (const element of pattern.elements) {
      const property = (element.propertyName ?? element.name).getText();
      if (element.dotDotDotToken || element.initializer || !ts.isIdentifier(element.name) || !Object.hasOwn(factory.returns, property)) {
        bag.at(element, Code.PACKAGE, `\`${element.getText()}\` is not supported here: ${name}() is destructured as ${form}`, { help: pkg.help });
      }
    }
    const earlier = factoryCalls.get(`${pkg.specifier} ${name}`);
    if (earlier) {
      bag.at(call, Code.PACKAGE, `\`${name}()\` of ${pkg.specifier} is called more than once (first at ${bag.relative(earlier.getSourceFile().fileName)}): one per application is supported`, { help: pkg.help });
      return;
    }
    factoryCalls.set(`${pkg.specifier} ${name}`, call);
    if (!supported(bag, call, pkg, dir)) return;
    const problems = [];
    factory.read({ project, report: (node, message) => problems.push({ node, message }) }, call);
    for (const { node, message } of problems) bag.at(node, Code.PACKAGE, message, { help: pkg.help });
  }
}
