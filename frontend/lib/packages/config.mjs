// @nestjs/config: `ConfigModule.forRoot(options)`, `ConfigModule.forFeature(config)`,
// `registerAs(name, factory)` and `ConfigService`'s `get` and `getOrThrow`.
//
// The runtime (crates/nest-ultrafast-runtime/src/packages/config) reads the env files
// with dotenv's parser and `process.env`'s precedence, and answers `get` as the
// package does. The configuration factories (`load`, `forFeature()`, the function
// `registerAs()` wraps) are the application's code: each is compiled like a
// `useFactory` (frontend/lib/handler.mjs, so `process.env.NAME`, `parseInt`, `??`,
// template literals, ...) and becomes a provider of the call's module under Nest's
// token (`CONFIGURATION(<name>)`). Options whose effect is not reproduced (variable
// expansion, validation, a custom parser) fail the build where they are written.

import ts from 'typescript';

import { compileFactory } from '../handler.mjs';
import { resolveSymbol } from '../symbols.mjs';
import { FsPathValue, Problem, fsPath, literal, objectEntries, unwrap } from './values.mjs';

const SPECIFIER = '@nestjs/config';

/** Options of `forRoot()` that are booleans the runtime reads. */
const FLAGS = ['isGlobal', 'cache', 'ignoreEnvFile', 'override', 'skipProcessEnv'];
/** Options that only change what a validator gets, which is not supported: no effect. */
const VALIDATION_INPUT = ['validatePredefined', 'ignoreEnvVars'];

export default {
  specifier: SPECIFIER,
  versions: ['>=12.1.1 <13.0.0'],
  // The env file parser the package calls (`getDefaultParser()`), and the property
  // path parser of `ConfigService#get`, both loaded by the package itself.
  runtime: [['dotenv', '>=18.0.3 <19.0.0'], ['es-toolkit', '>=1.53.1 <2.0.0', SPECIFIER]],
  help: 'nest-ultrafast reads `ConfigModule` imported by itself, `ConfigModule.forRoot()` with `envFilePath` (paths), `load` (configuration factories), `isGlobal`, `cache`, `ignoreEnvFile`, `override` and `skipProcessEnv`, `ConfigModule.forFeature(config)`, `registerAs(name, factory)` with a string name, and `get` and `getOrThrow` of `ConfigService`; a configuration factory is translated like a `useFactory`',
  modules: {
    ConfigModule: { forRoot: readForRoot, forFeature: readForFeature },
  },
  // `imports: [ConfigModule]`: the class's own metadata, which provides and exports
  // `ConfigService` (the same instance as everywhere).
  staticModules: ['ConfigModule'],
  injectables: {
    ConfigService: { methods: ['get', 'getOrThrow'] },
  },
  // Called at the top level of a file (`export default registerAs(...)`): read where
  // `load` or `forFeature()` uses the result.
  topLevel: ['registerAs'],
  // `class AppConfigService extends ConfigService<AppConfig>`, a provider of its own.
  classBases: { ConfigService: readServiceBase },
};

/**
 * The members of `ConfigService` 12.1.1 other than `get` and `getOrThrow`: its state and
 * the methods that read or change it, which a subclass may neither declare nor call.
 */
const SERVICE_MEMBERS = [
  'internalConfig', 'cache', '_changes$', '_skipProcessEnv', '_isCacheEnabled', 'envFilePaths', 'envFileConfig',
  'expansionEnv', 'predefinedEnv', 'loadedEnv', 'explicitlySetKeys', 'parser', 'isCacheEnabled', 'skipProcessEnv',
  'changes$', 'validatedEnv', 'set', 'setEnvFilePaths', 'setEnvFileConfig', 'setExpansionEnv', 'setPredefinedEnv',
  'getFromCache', 'getFromProcessEnv', 'getFromInternalConfig', 'setInCacheIfDefined', 'isGetOptionsObject',
  'updateInterpolatedEnv', 'getExpandedEnv', 'reloadEnvFiles',
];

/**
 * `class X extends ConfigService` (no constructor of its own): Nest injects the shared
 * configuration (`CONFIGURATION_TOKEN`, `@Optional()`) into the inherited constructor,
 * so `get` reads what every `ConfigService` reads. Unlike the instance `ConfigModule`
 * provides, the subclass's own instance has no cache and reads `process.env` even under
 * `skipProcessEnv` (those are set on the package's instance only). `get` and
 * `getOrThrow` may be overridden; `super.get(...)` and `super.getOrThrow(...)` call the
 * package's, and the package's `getOrThrow` calls `this.get(...)` (an override too).
 */
function readServiceBase(context, node) {
  let owner = node.parent;
  while (owner && !ts.isClassDeclaration(owner)) owner = owner.parent;
  const ctor = owner?.members.find((m) => ts.isConstructorDeclaration(m) && m.body);
  if (ctor) {
    context.report(ctor, 'a constructor in a class that extends `ConfigService` is not supported yet: Nest injects the configuration into the inherited one');
    return null;
  }
  const args = ['#c0', '#c1', '#c2'];
  const params = args.map((name) => ({ kind: 'local', name }));
  const GET = '#config:ConfigService.get';
  const GET_OR_THROW = '#config:ConfigService.getOrThrow';
  return {
    kind: 'config',
    text: 'ConfigService',
    members: new Set(SERVICE_MEMBERS),
    requires: [],
    superStatements(compiler, superArgs, call) {
      if (superArgs.length > 0) compiler.fail(superArgs[0], '`super()` of `ConfigService` takes no arguments here');
      return [];
    },
    superMethod(name) {
      return { get: GET, getOrThrow: GET_OR_THROW }[name] ?? null;
    },
    superArgs(compiler, name, list) {
      if (list.length > 3) compiler.fail(list[3], `\`super.${name}()\` takes at most three arguments`);
      return list.map((arg) => compiler.expression(arg));
    },
    methods(ownerId, defined) {
      const getOrThrow = (name) => ({
        name,
        params: args,
        async: false,
        body: [
          { kind: 'const', name: '#v', value: { kind: 'methodCall', receiver: { kind: 'this' }, class: ownerId, method: 'get', args: params } },
          { kind: 'return', value: { kind: 'package', function: 'config.found', args: [{ kind: 'local', name: '#v' }, params[0]] } },
        ],
      });
      const out = [{ name: GET, params: args, async: false, body: [{ kind: 'return', value: { kind: 'package', function: 'config.get', args: params } }] }, getOrThrow(GET_OR_THROW)];
      if (!defined.has('get')) out.push({ name: 'get', params: args, async: false, body: [{ kind: 'return', value: { kind: 'package', function: 'config.get', args: params } }] });
      if (!defined.has('getOrThrow')) out.push(getOrThrow('getOrThrow'));
      return out;
    },
  };
}

/** `ConfigModule.forRoot(options = {})` */
function readForRoot(context, call) {
  const { project, report } = context;
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`ConfigModule.forRoot()` takes one options object');
  const out = { load: [] };
  if (!arg) return out;
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`ConfigModule.forRoot()\` ${entries.message}`);
    return null;
  }
  for (const { key, keyNode, node } of entries) {
    if (FLAGS.includes(key) || VALIDATION_INPUT.includes(key)) {
      const v = literal(project, node);
      if (v === undefined) continue;
      if (typeof v !== 'boolean') {
        report(node, `\`${key}\` must be \`true\` or \`false\` here`);
      } else if (FLAGS.includes(key)) {
        out[key] = v;
      }
    } else if (key === 'envFilePath') {
      const files = readEnvFilePath(project, node, report);
      if (files !== undefined) out.envFilePath = files;
    } else if (key === 'load') {
      const list = unwrap(node);
      if (!ts.isArrayLiteralExpression(list)) {
        report(node, '`load` must be an array literal of configuration factories here');
        continue;
      }
      list.elements.forEach((element, index) => {
        if (ts.isSpreadElement(element) || ts.isOmittedExpression(element)) {
          report(element, 'spread elements and holes in `load` are not supported');
          return;
        }
        const registration = readRegistration(context, element, `load[${index}]`);
        if (registration) out.load.push(registration);
      });
    } else if (key === 'expandVariables') {
      report(keyNode, '`expandVariables` is not supported yet: nest-ultrafast reads env files without dotenv-expand');
    } else if (key === 'validate') {
      // The application's function, run while the module loads: a call of a library in
      // it is what stops it (e-invoice-eu's `v.parse(schema, ...)` of valibot).
      const library = libraryCallIn(project, follow(project.checker, node));
      if (library) report(library.node, `\`${library.text}()\` is code of the package ${library.owner}: \`validate\` of \`ConfigModule.forRoot()\` would call it at startup, which is not supported`);
      else report(keyNode, '`validate` is not supported yet: nest-ultrafast does not run a validation function of the environment');
    } else if (key === 'validationSchema' || key === 'validationOptions') {
      report(keyNode, `\`${key}\` is not supported yet: nest-ultrafast does not validate the environment`);
    } else if (key === 'parser') {
      report(keyNode, '`parser` is not supported: nest-ultrafast reads env files with dotenv\'s parser, the package\'s default');
    } else {
      report(keyNode, `\`${key}\` is not an option of \`ConfigModule.forRoot()\` that nest-ultrafast supports`);
    }
  }
  return out;
}

/** `ConfigModule.forFeature(config)` */
function readForFeature(context, call) {
  const { report } = context;
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`ConfigModule.forFeature()` takes one configuration factory');
  if (!arg) {
    report(call, '`ConfigModule.forFeature()` needs a configuration factory');
    return null;
  }
  const registration = readRegistration(context, arg, 'forFeature');
  return registration && { config: registration };
}

/**
 * `envFilePath`: a path or a list of them, as `{ base, path, shown }`; undefined for
 * the default (no option, `undefined`, or `''`).
 */
function readEnvFilePath(project, node, report) {
  const value = literal(project, node);
  if (value instanceof Problem) {
    report(value.node, `\`envFilePath\`: ${value.message}`);
    return undefined;
  }
  if (value === undefined || value === '') return undefined;
  const one = (v) => {
    if (typeof v !== 'string' && !(v instanceof FsPathValue)) return null;
    const where = fsPath(project, v);
    return { ...where, shown: typeof v === 'string' ? v : where.path };
  };
  const files = (Array.isArray(value) ? value : [value]).map(one);
  if (files.some((file) => file === null)) {
    report(node, '`envFilePath` must be a path or an array of paths here');
    return undefined;
  }
  return files;
}

/**
 * A configuration factory in `load` or `forFeature()`: a function, `registerAs(name,
 * function)`, or a `const`/default export holding one. Its compiled body becomes a
 * `useFactory` provider of the module (`context.provide`); returns `{ token,
 * namespace }`, or null after a diagnostic.
 */
function readRegistration(context, element, where) {
  const { project, report } = context;
  const { checker } = project;
  const node = follow(checker, element);
  let namespace = null;
  let fn = node;
  if (ts.isCallExpression(node) && isRegisterAs(checker, node)) {
    const [name, factory, ...extra] = node.arguments;
    for (const arg of extra) report(arg, '`registerAs()` takes a name and a factory');
    const value = name && literal(project, name);
    if (typeof value !== 'string') {
      report(name ?? node, '`registerAs()` is supported with a string name here');
      return null;
    }
    namespace = value;
    fn = factory ? follow(checker, factory) : null;
  }
  if (!fn || !(ts.isArrowFunction(fn) || ts.isFunctionExpression(fn) || ts.isFunctionDeclaration(fn))) {
    report(element, `\`${shorten(element.getText())}\` (${where}) is not supported: a configuration factory is a function, or \`registerAs(name, function)\`, here`);
    return null;
  }
  const factory = compileFactory(project, fn, context.bag);
  if (!factory) return null;
  const token = namespace === null ? `CONFIGURATION(${context.bag.relative(fn.getSourceFile().fileName)}:${context.bag.source(fn).line}:${context.bag.source(fn).column})` : `CONFIGURATION(${namespace})`;
  context.provide({ kind: 'useFactory', token: { kind: 'string', value: token }, factory, inject: [], source: context.bag.source(element) });
  return { token, namespace };
}

/**
 * What `node` stands for, through `const`s, default exports and function declarations:
 * a function, a call, or the node itself.
 */
function follow(checker, node) {
  node = unwrap(node);
  for (let depth = 0; depth < 32 && ts.isIdentifier(node); depth++) {
    const declaration = resolveSymbol(checker, node)?.declarations?.[0];
    if (declaration && ts.isVariableDeclaration(declaration) && declaration.parent.flags & ts.NodeFlags.Const && declaration.initializer) {
      node = unwrap(declaration.initializer);
    } else if (declaration && ts.isExportAssignment(declaration)) {
      node = unwrap(declaration.expression);
    } else if (declaration && ts.isFunctionDeclaration(declaration) && declaration.body) {
      return declaration;
    } else {
      break;
    }
  }
  return node;
}

function isRegisterAs(checker, call) {
  const declaration = resolveSymbol(checker, unwrap(call.expression))?.declarations?.[0];
  const file = declaration?.getSourceFile().fileName.split('\\').join('/') ?? '';
  return declaration !== undefined && declaration.name?.getText() === 'registerAs' && file.includes(`/node_modules/${SPECIFIER}/`);
}

/**
 * The first call in a function's body whose callee a package's declaration file declares
 * (not Node's or the default library's): `{ node, text, owner }`, or null.
 */
function libraryCallIn(project, fn) {
  if (!fn || !(ts.isArrowFunction(fn) || ts.isFunctionExpression(fn) || ts.isFunctionDeclaration(fn)) || !fn.body) return null;
  const { checker, program } = project;
  let found = null;
  const visit = (n) => {
    if (found) return;
    if (ts.isCallExpression(n)) {
      const file = checker.getResolvedSignature(n)?.getDeclaration()?.getSourceFile();
      const name = file?.fileName.split('\\').join('/') ?? '';
      const match = /.*\/node_modules\/((?:@[^/]+\/)?[^/]+)\//.exec(name);
      if (file?.isDeclarationFile && !program.isSourceFileDefaultLibrary(file) && match && !match[1].startsWith('@types/')) {
        found = { node: n, text: shorten(n.expression.getText()), owner: match[1] };
        return;
      }
    }
    ts.forEachChild(n, visit);
  };
  visit(fn.body);
  return found;
}

function shorten(text) {
  const flat = text.replace(/\s+/g, ' ');
  return flat.length > 60 ? `${flat.slice(0, 57)}...` : flat;
}
