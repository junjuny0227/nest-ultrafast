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

import fs from 'node:fs';
import path from 'node:path';

import { Code } from '../diagnostics.mjs';
import { resolveSymbol } from '../symbols.mjs';
import cacheManager from './cache-manager.mjs';
import eventEmitter from './event-emitter.mjs';
import serveStatic from './serve-static.mjs';

export const PACKAGES = [serveStatic, cacheManager, eventEmitter];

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
  const options = reader({ project, report: (node, message) => problems.push({ node, message }) }, call);
  for (const { node, message } of problems) bag.at(node, Code.PACKAGE, message, { help: pkg.help });
  if (problems.length > 0 || options === null) return null;
  return { specifier: pkg.specifier, version: readVersion(dir), export: name, method, options };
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
  if (!pkg.versions.includes(version)) {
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
