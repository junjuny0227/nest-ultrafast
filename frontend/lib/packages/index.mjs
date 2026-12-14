// Supported packages: one module per package, by import specifier.
//
// The core frontend asks this registry about a symbol that a package declares. A
// package module says which of its exports it handles and how it reads them:
//
//   export default {
//     specifier: '@nestjs/serve-static',   // the import specifier
//     versions: ['12.1.1'],               // installed versions the runtime reproduces
//     runtime: [['express'], ['serve-static', ['2.2.1']], ...],
//                                         // what it runs, resolved as Node loads it,
//                                         // each from the one before; pinned when
//                                         // versions are given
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
//
// A module method's reader gets `context.provide(provider)` too: an IR provider
// (`useFactory` with a factory compiled by `compileFactory`, frontend/lib/handler.mjs)
// that the call's module provides besides what the translator's package module adds.
// `@nestjs/config` makes its configuration factories so.
//
// `versions` lists exact versions, or a range `>=a.b.c <x.y.z` of releases
// (`versionMatches`; the translator reads the same specs).

import fs from 'node:fs';
import path from 'node:path';

import { Code } from '../diagnostics.mjs';
import { resolveSymbol } from '../symbols.mjs';
import ts from 'typescript';

import cacheManager from './cache-manager.mjs';
import config from './config.mjs';
import eventEmitter from './event-emitter.mjs';
import observe from './observe.mjs';
import serveStatic from './serve-static.mjs';
import { unwrap } from './values.mjs';

export const PACKAGES = [serveStatic, cacheManager, eventEmitter, observe, config];

const HELP = `nest-ultrafast supports ${PACKAGES.map((p) => `${p.specifier} ${p.versions.join(' or ')}`).join(', ')}`;

/** The registered package that declares `declaration`, and its installed directory. */
export function packageOf(declaration) {
  const file = declaration.getSourceFile().fileName.split(path.sep).join('/');
  for (const pkg of PACKAGES) {
    const marker = `/node_modules/${pkg.specifier}/`;
    const at = file.lastIndexOf(marker);
    if (at !== -1) return { pkg, dir: file.slice(0, at + marker.length - 1) };
  }
  return null;
}

/**
 * `Export.method(...)` of a package in a module's `imports`: the IR's `package`
 * record, null after a diagnostic, or undefined when no registered package declares
 * the class (the caller reports it as before).
 */
export function readPackageModule(project, bag, call, owner, method) {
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
  const context = { project, bag, report: (node, message) => problems.push({ node, message }), provide: (provider) => providers.push(provider) };
  const options = reader(context, call);
  for (const { node, message } of problems) bag.at(node, Code.PACKAGE, message, { help: pkg.help });
  if (problems.length > 0 || options === null) return null;
  return { specifier: pkg.specifier, version: readVersion(dir), export: name, method, options, providers };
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
  return { kind: 'package', specifier: pkg.specifier, name };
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
 * Calls of a registered package's exports at the top level of the application's files
 * (outside functions and classes), which run when the file loads. A factory
 * (`createObserveModule()`) is read where the package module says, once per
 * application, in the form `export const { A, B } = f(options);`; any other such call
 * is reported, never left out.
 */
export function checkTopLevelPackageCalls(project, bag) {
  const { program, checker } = project;
  const factoryCalls = new Map();
  for (const file of program.getSourceFiles()) {
    if (file.isDeclarationFile || file.fileName.split(path.sep).join('/').includes('/node_modules/')) continue;
    for (const statement of file.statements) {
      const visit = (node) => {
        if (ts.isFunctionLike(node) || ts.isClassLike(node)) return;
        if (ts.isCallExpression(node) || ts.isNewExpression(node)) topLevelCall(node, statement);
        ts.forEachChild(node, visit);
      };
      visit(statement);
    }
  }

  function topLevelCall(call, statement) {
    const found = packageOfSymbol(resolveSymbol(checker, unwrap(call.expression)));
    if (!found) return;
    const { pkg, dir, name } = found;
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

function readVersion(dir) {
  try {
    return JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8')).version ?? null;
  } catch {
    return null;
  }
}

/**
 * The version policy: the package and each pinned package it runs must be installed
 * in a version the support was written and difftested against. A message, or null.
 */
function checkVersions(pkg, dir) {
  const version = readVersion(dir);
  if (!pkg.versions.some((spec) => versionMatches(spec, version))) {
    return `${pkg.specifier} ${version ?? '(unknown version)'} is installed; nest-ultrafast supports ${pkg.versions.join(', ')}`;
  }
  let from = dir;
  for (const [name, versions] of pkg.runtime ?? []) {
    const found = resolvePackageDir(from, name);
    if (!found) return `${pkg.specifier} needs \`${name}\`, which is not installed where Node would load it from`;
    const installed = readVersion(found);
    if (versions && !versions.includes(installed)) {
      return `${pkg.specifier} runs ${name} ${installed}, which nest-ultrafast does not reproduce: it supports ${name} ${versions.join(', ')}`;
    }
    from = found;
  }
  return null;
}

/**
 * Whether `version` is `spec`: the same exact version, or for a range `>=a.b.c <x.y.z`
 * a release (no prerelease tag) from `a.b.c` up to, not including, `x.y.z`.
 */
export function versionMatches(spec, version) {
  if (typeof version !== 'string') return false;
  if (!spec.startsWith('>=')) return spec === version;
  const parse = (text) => (/^\d+\.\d+\.\d+$/.test(text) ? text.split('.').map(Number) : null);
  const [low, high] = spec.slice(2).split(' <').map(parse);
  const at = parse(version);
  if (!low || !high || !at) return false;
  const compare = (a, b) => a.map((n, i) => n - b[i]).find((d) => d !== 0) ?? 0;
  return compare(low, at) <= 0 && compare(at, high) < 0;
}

/** Node's lookup of a bare specifier from `dir`: `node_modules/<name>` upwards. */
function resolvePackageDir(dir, name) {
  for (let current = dir; ; current = path.dirname(current)) {
    if (path.basename(current) !== 'node_modules') {
      const candidate = path.join(current, 'node_modules', name);
      if (fs.existsSync(path.join(candidate, 'package.json'))) return candidate;
    }
    if (path.dirname(current) === current) return null;
  }
}
