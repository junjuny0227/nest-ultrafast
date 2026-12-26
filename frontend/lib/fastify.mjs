// Applications on Fastify (M23): `NestFactory.create(AppModule, new FastifyAdapter())` of
// @nestjs/platform-fastify. What the binary reproduces there is in the runtime's
// `fastify` module; this file says which application is one, and refuses what only
// Express has here: methods of the application, the request's and response's Express
// members, and packages whose support answers as they do on Express.

import path from 'node:path';

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { LoadOrder } from './loadorder.mjs';
import { packageExport, resolveSymbol } from './symbols.mjs';
import { FIXED_IN, MODELLED_IN, PLATFORM_FASTIFY, checkVersions, installedBefore, loadedPackageDir, packageDirOf, resolvePackageDir } from './versions.mjs';

const SPECIFIER = '@nestjs/platform-fastify';

export const FASTIFY_HELP =
  'on Fastify, nest-ultrafast supports `NestFactory.create(AppModule, new FastifyAdapter(), options)` with the adapter\'s defaults; routes with guards, interceptors and pipes; `app.useGlobalPipes/Guards/Interceptors(new X())`, `app.setGlobalPrefix()`, `app.get()`, `app.useLogger()`, `app.useStaticAssets({ root, prefix })`, `app.setViewEngine({ engine: { handlebars }, templates })`, `app.listen(port, address)` and `app.getUrl()`';
export const FASTIFY_REQUEST_HELP =
  'nest-ultrafast models `method`, `url`, `originalUrl`, `headers`, `params`, `query`, `body`, `ip`, `host`, `hostname` and `protocol` of Fastify\'s request, and properties the application sets itself';

/** The application read runs on Fastify (one application per process). */
let active = false;

export const onFastify = () => active;

const unwrap = (node) => {
  while (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isNonNullExpression(node) || ts.isSatisfiesExpression(node)) node = node.expression;
  return node;
};

/** `new FastifyAdapter(...)` of @nestjs/platform-fastify. */
export function isFastifyAdapter(checker, node) {
  node = unwrap(node);
  return ts.isNewExpression(node) && packageExport(checker, unwrap(node.expression), [SPECIFIER])?.name === 'FastifyAdapter';
}

/** An HTTP adapter as the second argument of `NestFactory.create()`, wherever it was made. */
export function isAdapterValue(checker, node) {
  return ts.isNewExpression(unwrap(node)) || isAdapterType(checker, checker.getTypeAtLocation(node));
}

/** Whether `type`, or a part of a union, is an HTTP adapter of Nest or a class that extends one. */
function isAdapterType(checker, type, names = ['ExpressAdapter', 'FastifyAdapter', 'AbstractHttpAdapter']) {
  if (type.isUnion()) return type.types.some((part) => isAdapterType(checker, part, names));
  if (names.includes(type.symbol?.name)) return true;
  const bases = type.isClassOrInterface() ? checker.getBaseTypes(type) : [];
  return bases.some((base) => isAdapterType(checker, base, names));
}

/**
 * The framework an adapter value runs on by its type, however it was made: `'express'`
 * (also one that may be either), `'fastify'`, or null for another one.
 */
export function adapterKind(checker, node) {
  const type = checker.getTypeAtLocation(node);
  return isAdapterType(checker, type, ['ExpressAdapter']) ? 'express' : isAdapterType(checker, type, ['FastifyAdapter']) ? 'fastify' : null;
}

/** An adapter chosen when the application starts: `flag ? new ExpressAdapter() : new FastifyAdapter()`, `x ?? new FastifyAdapter()`. */
export function choosesAdapter(checker, node) {
  node = unwrap(node);
  const chosen = ts.isConditionalExpression(node) || (ts.isBinaryExpression(node) && [ts.SyntaxKind.QuestionQuestionToken, ts.SyntaxKind.BarBarToken, ts.SyntaxKind.AmpersandAmpersandToken].includes(node.operatorToken.kind));
  return chosen && isAdapterType(checker, checker.getTypeAtLocation(node));
}

/** Every property name of a `FastifyRequest` without plugins (own and inherited). */
const REQUEST_NAMES = new Set([
  'additionalHeaders', 'body', 'compileValidationSchema', 'getDecorator', 'getValidationFunction', 'headers', 'host',
  'hostname', 'id', 'ip', 'is404', 'log', 'mediaType', 'method', 'originalUrl', 'params', 'port', 'protocol', 'query',
  'raw', 'routeOptions', 'server', 'setDecorator', 'signal', 'socket', 'url', 'validateInput', 'validationError',
]);
const MODELED_REQUEST_NAMES = new Set(['method', 'url', 'originalUrl', 'headers', 'params', 'query', 'body', 'ip', 'host', 'hostname', 'protocol']);

/**
 * Why `request.<property>` is not supported on Fastify, or null. A name neither Fastify
 * nor the application has (Express's `request.path`) reads `undefined`, as in Node.
 */
export function fastifyRequestProblem(property, write) {
  if (!REQUEST_NAMES.has(property) || (!write && MODELED_REQUEST_NAMES.has(property))) return null;
  return write ? `assigning \`request.${property}\` is not supported` : `\`request.${property}\` of Fastify's request is not supported yet`;
}

/** Packages whose support reproduces what they do on Express, and what of each. */
const EXPRESS_ONLY = new Map([
  ['@nestjs/platform-express', 'it is the Express adapter'],
  ['@nestjs/serve-static', 'its static files are reproduced as Express serves them'],
  ['@nestjs/throttler', 'its guard is reproduced on Express\'s request and response'],
  ['@nestjs/passport', 'its guards are reproduced on Express\'s request and response'],
  ['@nestjs/cache-manager', 'its interceptor is reproduced on Express\'s request and response'],
  ['@nestjs/observe', 'its request lines are reproduced for Express'],
  ['@nestjs/platform-fastify/multipart', 'file uploads on Fastify are not reproduced'],
  ['express', 'its functions work on Express\'s request and response'],
  ['body-parser', 'its parsers work on Express\'s request and response'],
  ['cookie-parser', 'it works on Express\'s request and response'],
  ['helmet', 'it works on Express\'s request and response'],
  ['fastify', 'code that calls Fastify itself is not translated'],
  // Of use only with the packages above.
  ['multer', 'its storages are for the upload interceptors of @nestjs/platform-express'],
  ['passport', 'its strategies run on Express\'s request and response'],
  ['passport-jwt', 'its strategies run on Express\'s request and response'],
  ['passport-local', 'its strategies run on Express\'s request and response'],
  ['hbs', 'it renders the views of Express (`app.setViewEngine()` takes `handlebars` on Fastify)'],
]);

/** Exports refused on Fastify, of packages that are supported there otherwise. */
const EXPRESS_ONLY_EXPORTS = new Map([['@nestjs/swagger SwaggerModule', '`SwaggerModule` of @nestjs/swagger is not supported on Fastify yet: its pages are reproduced as Express serves them']]);

/**
 * Finds out whether the application runs on Fastify, before anything of it is read, and
 * refuses what its files take from a package whose support is Express's. This is the one
 * place that decides it, by the package a module reference resolves to and by the package
 * that declares the symbol a name stands for, so the way the symbol takes through the
 * application's files makes no difference:
 *
 * - `import`, `import x = require()`, `require()` and `import()` of the package itself are
 *   refused where they name it;
 * - what another file hands on (`export { X } from`, `export *`, `import *` of such a file)
 *   is refused where the application uses it; a re-export nothing uses changes nothing.
 *
 * Types are no use: they are gone when Node runs the file.
 */
export function readAdapter(project, bag) {
  const { checker } = project;
  const files = reachedFiles(project);
  const creates = (node) =>
    (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && node.expression.name.text === 'create' &&
      node.arguments.length > 1 && adapterKind(checker, node.arguments[1]) === 'fastify' &&
      packageExport(checker, unwrap(node.expression.expression), ['@nestjs/core'])?.name === 'NestFactory') ||
    Boolean(ts.forEachChild(node, creates));
  active = files.some(creates);
  if (!active) return;
  const direct = new Set();
  const names = files.map((file) => namesOf(checker, file));
  files.forEach((file, i) => checkReferences(project, file, names[i], direct, bag));
  names.forEach((used) => checkNames(checker, used, direct, bag));
}

/** The package a file of `node_modules` belongs to, as `EXPRESS_ONLY` names it, or null. */
function packageOfFile(fileName) {
  const match = /.*\/node_modules\/((?:@[^/]+\/)?[^/]+)\/(.*)$/.exec(fileName.split('\\').join('/'));
  if (!match) return null;
  const [, name, rest] = match;
  if (name === '@types/express-serve-static-core') return 'express';
  if (name.startsWith('@types/')) return name.slice('@types/'.length).replace(/^(.+)__/, '@$1/');
  return name === SPECIFIER && rest.startsWith('multipart') ? `${SPECIFIER}/multipart` : name;
}

/** The module reference `node` is, by its string: `{ specifier, node, kind }`, or null. */
function moduleReference(checker, node) {
  const text = (specifier) => (specifier && ts.isStringLiteralLike(specifier) ? specifier : null);
  if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) return text(node.moduleSpecifier) && { specifier: node.moduleSpecifier, kind: ts.isImportDeclaration(node) ? 'import' : 'export' };
  if (ts.isImportEqualsDeclaration(node)) return ts.isExternalModuleReference(node.moduleReference) && text(node.moduleReference.expression) ? { specifier: node.moduleReference.expression, kind: 'equals' } : null;
  if (!ts.isCallExpression(node) || !text(node.arguments[0])) return null;
  if (node.expression.kind === ts.SyntaxKind.ImportKeyword) return { specifier: node.arguments[0], kind: 'dynamic' };
  const callee = unwrap(node.expression);
  const ambient = ts.isIdentifier(callee) && callee.text === 'require' && (resolveSymbol(checker, callee)?.declarations ?? []).every((d) => d.getSourceFile().isDeclarationFile);
  return ambient ? { specifier: node.arguments[0], kind: 'require' } : null;
}

/** The source file `specifier` names (a package's declarations, or a file of the application), or null. */
function resolvedFile({ program, checker }, specifier) {
  const known = checker.getSymbolAtLocation(specifier)?.declarations?.find(ts.isSourceFile);
  if (known) return known;
  const from = specifier.getSourceFile();
  const mode = ts.getModeForUsageLocation?.(from, specifier, program.getCompilerOptions());
  const { resolvedModule } = ts.resolveModuleName(specifier.text, from.fileName, program.getCompilerOptions(), ts.sys, undefined, undefined, mode);
  return (resolvedModule && program.getSourceFile(resolvedModule.resolvedFileName)) ?? null;
}

const isAppFile = (file) => !file.isDeclarationFile && !file.fileName.split(path.sep).join('/').includes('/node_modules/');

/** The application's files Node loads, also through `import x = require()`, `require()` and `import()`. */
function reachedFiles(project) {
  const { program, checker } = project;
  const loads = (project.loads ??= new LoadOrder(project));
  const files = program.getSourceFiles().filter((file) => isAppFile(file) && loads.bodyStart.has(file));
  const seen = new Set(files);
  for (const file of files) {
    const visit = (node) => {
      const reference = moduleReference(checker, node);
      const target = reference && !['import', 'export'].includes(reference.kind) && resolvedFile(project, reference.specifier);
      // `files` grows while it is walked: what the new file imports is reached too.
      const add = (next) => {
        if (!next || seen.has(next) || !isAppFile(next)) return;
        seen.add(next);
        files.push(next);
        loads.dependencies(next).forEach(add);
      };
      add(target);
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
  return files;
}

const refuseAt = (bag, node, message) => bag.at(node, Code.PACKAGE, message, { help: FASTIFY_HELP });

/**
 * Why the value `symbol`, written `text`, is refused, or null. A property (`request.query`)
 * is no export, except where an import or export names it (`json` of body-parser, whose
 * `export =` is a value with that member).
 */
function symbolProblem(checker, symbol, text) {
  const named = Boolean(symbol && symbol.flags & ts.SymbolFlags.Alias);
  if (named) symbol = checker.getAliasedSymbol(symbol);
  const kinds = named ? ts.SymbolFlags.Value : ts.SymbolFlags.Class | ts.SymbolFlags.Function | ts.SymbolFlags.Variable | ts.SymbolFlags.Enum;
  // A package as a whole (`export * as t from`) is refused at the member taken from it.
  if (!symbol || !(symbol.flags & kinds) || symbol.declarations?.some(ts.isSourceFile)) return null;
  for (const declaration of symbol.declarations ?? []) {
    const pkg = packageOfFile(declaration.getSourceFile().fileName);
    const why = pkg && EXPRESS_ONLY.get(pkg);
    // Nest's packages have named exports only; elsewhere a default's own name says little (`e` of express).
    if (why) return `\`${pkg.startsWith('@nestjs/') ? symbol.name : text}\` of ${pkg} is not supported in an application on Fastify: ${why}`;
    const message = EXPRESS_ONLY_EXPORTS.get(`${pkg} ${symbol.name}`);
    if (message) return message;
  }
  return null;
}

/**
 * Refuses a file's own references to the Express-only packages. `direct` collects the
 * bindings and `import()` calls refused so: what they give is not reported again.
 */
function checkReferences(project, file, names, direct, bag) {
  const { checker } = project;
  const check = ({ specifier, kind }, node) => {
    // A re-export runs nothing: its name is refused where it is used.
    if (kind === 'export') return;
    const target = resolvedFile(project, specifier);
    const pkg = (target && packageOfFile(target.fileName)) ?? specifier.text;
    const why = EXPRESS_ONLY.get(pkg);
    const clause = kind === 'import' ? node.importClause : null;
    if (!why && kind === 'import' && clause?.namedBindings && ts.isNamedImports(clause.namedBindings)) {
      for (const element of clause.isTypeOnly ? [] : clause.namedBindings.elements) {
        const message = EXPRESS_ONLY_EXPORTS.get(`${pkg} ${(element.propertyName ?? element.name).text}`);
        if (!message || element.isTypeOnly) continue;
        refuseAt(bag, element, message);
        direct.add(checker.getSymbolAtLocation(element.name));
      }
    }
    if (!why && kind === 'require') {
      // Its value is untyped: what the file exports is not followed any further.
      const module = target && checker.getSymbolAtLocation(target);
      const problem = module && checker.getExportsOfModule(module).map((symbol) => symbolProblem(checker, symbol, symbol.name)).find(Boolean);
      if (problem) refuseAt(bag, specifier, problem);
    }
    if (!why) return;
    const bound = kind === 'import' ? boundNames(clause) : kind === 'equals' ? [node.name] : [];
    if (bound.length > 0 && (clause?.isTypeOnly || node.isTypeOnly || bound.every((name) => isTypeOnlyName(checker, name, names)))) return;
    for (const name of bound) direct.add(checker.getSymbolAtLocation(name));
    if (kind === 'dynamic') direct.add(node);
    refuseAt(bag, specifier, `\`${pkg}\` is not supported in an application on Fastify: ${why}`);
  };
  const visit = (node) => {
    const reference = moduleReference(checker, node);
    if (reference) check(reference, node);
    ts.forEachChild(node, visit);
  };
  visit(file);
}

/** What an import or export stands for in the file it names, or null (TypeScript's own aliases have no declaration). */
function nextAlias(checker, symbol) {
  const named = symbol.flags & ts.SymbolFlags.Alias && symbol.declarations?.some((d) => ts.isImportSpecifier(d) || ts.isExportSpecifier(d) || ts.isImportClause(d) || ts.isNamespaceImport(d) || ts.isNamespaceExport(d) || ts.isImportEqualsDeclaration(d) || ts.isExportAssignment(d));
  return named ? checker.getImmediateAliasedSymbol(symbol) : null;
}

/** Refuses what one file uses of the Express-only packages through other files, each export at its first use. */
function checkNames(checker, names, direct, bag) {
  const reported = new Set();
  /** Whether a name comes from an import that is refused itself, in this file or on its way here. */
  const isDirect = (symbol) => {
    for (const seen = new Set(); symbol && !seen.has(symbol); symbol = nextAlias(checker, symbol)) {
      if (direct.has(symbol)) return true;
      seen.add(symbol);
    }
    return false;
  };
  for (const { node, at, symbol, root } of names.values) {
    if (direct.has(root) || isDirect(symbol)) continue;
    const problem = symbolProblem(checker, symbol, node.text);
    // `e.json` of a re-exported `e`: `e` says it.
    if (!problem || reported.has(problem) || reported.has(at.getStart())) continue;
    reported.add(problem).add(at.getStart());
    refuseAt(bag, at, problem);
  }
}

/** The names an import declaration binds. */
function boundNames(clause) {
  if (!clause) return [];
  const { namedBindings } = clause;
  return [
    ...(clause.name ? [clause.name] : []),
    ...(!namedBindings ? [] : ts.isNamespaceImport(namedBindings) ? [namedBindings.name] : namedBindings.elements.map((element) => element.name)),
  ];
}

/** Whether an imported name is a type, or stands only for types in the file (`express.Request`). */
function isTypeOnlyName(checker, name, names) {
  if (name.parent.isTypeOnly || !((resolveSymbol(checker, name)?.flags ?? ts.SymbolFlags.Value) & ts.SymbolFlags.Value)) return true;
  const symbol = checker.getSymbolAtLocation(name);
  return names.types.has(symbol) && !names.values.some((use) => use.root === symbol);
}

/**
 * The names a file uses: `values`, those in code Node runs (`{ node, at, symbol, root }`:
 * where to report it, what it stands for, and the binding or `import()` call a member is
 * read from), and `types`, the bindings named in types.
 */
function namesOf(checker, file) {
  const values = [];
  const types = new Set();
  const rootOf = (node) => {
    let base = node;
    while (ts.isPropertyAccessExpression(base) || ts.isElementAccessExpression(base) || ts.isAwaitExpression(base) || base !== unwrap(base)) base = base === unwrap(base) ? base.expression : unwrap(base);
    return ts.isCallExpression(base) && base.expression.kind === ts.SyntaxKind.ImportKeyword ? base : checker.getSymbolAtLocation(base);
  };
  const visitType = (node) => {
    if (ts.isIdentifier(node)) types.add(checker.getSymbolAtLocation(node));
    ts.forEachChild(node, visitType);
  };
  const visit = (node) => {
    if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node) || ts.isImportEqualsDeclaration(node)) return;
    if (ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node) || (ts.isHeritageClause(node) && node.token === ts.SyntaxKind.ImplementsKeyword)) return visitType(node);
    // The base of `class A extends B<T>` runs, its type arguments do not.
    if (ts.isTypeNode(node) && !ts.isExpressionWithTypeArguments(node)) return visitType(node);
    if (ts.canHaveModifiers(node) && ts.getModifiers(node)?.some((m) => m.kind === ts.SyntaxKind.DeclareKeyword)) return;
    if (ts.isIdentifier(node)) {
      const { parent } = node;
      const member = ts.isPropertyAccessExpression(parent) && parent.name === node;
      let symbol = ts.isShorthandPropertyAssignment(parent) && parent.name === node ? checker.getShorthandAssignmentValueSymbol(parent) : checker.getSymbolAtLocation(node);
      let root = member ? rootOf(parent) : symbol;
      // `const { X } = await import('./lib')`: the member of the value the pattern takes apart.
      if (ts.isBindingElement(parent) && (parent.propertyName ?? parent.name) === node && ts.isObjectBindingPattern(parent.parent)) {
        symbol = checker.getTypeAtLocation(parent.parent).getProperty(node.text) ?? symbol;
        const { initializer } = parent.parent.parent;
        if (initializer) root = rootOf(initializer);
      }
      values.push({ node, at: member ? parent : node, symbol, root });
      return;
    }
    // `lib['X']`
    if (ts.isElementAccessExpression(node) && ts.isStringLiteralLike(node.argumentExpression)) {
      values.push({ node: node.argumentExpression, at: node, symbol: checker.getSymbolAtLocation(node.argumentExpression), root: rootOf(node) });
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  return { values, types };
}

/**
 * The adapter given to `NestFactory.create()`: the IR's `fastify`. `refuse(node, message,
 * help)` makes the diagnostic to throw; `report(node, message)` reports a version;
 * `coreDir` is the installed `@nestjs/core`.
 */
export function readFastifyAdapter(checker, node, coreDir, refuse, report) {
  const created = unwrap(node);
  const [options, ...more] = created.arguments ?? [];
  if (options) {
    const object = unwrap(options);
    if (more.length > 0 || !ts.isObjectLiteralExpression(object)) {
      throw refuse(more[0] ?? options, '`new FastifyAdapter()` takes no Fastify instance and no options known only at run time here: Fastify\'s defaults are reproduced', FASTIFY_HELP);
    }
    const [property] = object.properties;
    if (property) {
      const name = property.name?.text ?? property.getText();
      throw refuse(property, `the option \`${name}\` of \`new FastifyAdapter()\` is not supported yet: Fastify's defaults are reproduced`, FASTIFY_HELP);
    }
  }
  const declaration = resolveSymbol(checker, unwrap(created.expression))?.declarations?.[0];
  const dir = declaration && packageDirOf(declaration.getSourceFile().fileName, SPECIFIER);
  const older = [
    [FIXED_IN.fastifyAdapter, dir],
    [FIXED_IN.fastifyCore, coreDir],
    [FIXED_IN.fastifyCommon, coreDir && resolvePackageDir(coreDir, '@nestjs/common')],
  ].map(([fixed, at]) => ({ ...fixed, installed: installedBefore(at, fixed.version) })).find((fixed) => fixed.installed);
  const problem = older
    ? `\`new FastifyAdapter()\` is not supported with this release: ${older.specifier} ${older.installed}, before ${older.version}, answers malformed URLs, unmatched routes, forms and a 205 in other ways, which nest-ultrafast does not reproduce: update Nest's packages to ${older.version} or later`
    : checkVersions(PLATFORM_FASTIFY, dir);
  if (problem) report(node, problem);
  const { version } = MODELLED_IN.fastifyMediaType;
  return { strictMediaType: !installedBefore(dir && loadedPackageDir(dir, 'fastify'), version) };
}

/** The options of `NestFactory.create()` that Fastify's adapter reads its own way. */
export function checkFastifyOptions(options, read, refuse) {
  const at = (name) => {
    const object = unwrap(options);
    return (ts.isObjectLiteralExpression(object) && object.properties.find((p) => p.name?.getText() === name)) || options;
  };
  const no = (name, why) => refuse(at(name), `the option \`${name}\` of \`NestFactory.create()\` is not supported on Fastify yet: ${why}`, FASTIFY_HELP);
  if (read.corsNode && unwrap(read.corsNode).kind !== ts.SyntaxKind.FalseKeyword) throw no('cors', 'CORS is reproduced as the `cors` package of Express answers, not as @fastify/cors does');
  if (read.rawBody) throw no('rawBody', '`request.rawBody` is reproduced for Express\'s body parsers');
  if (read.bodyParser === false) throw no('bodyParser', 'Nest\'s body parsers on Fastify always run');
  if (read.forceCloseConnections) throw no('forceCloseConnections', 'how Fastify closes its connections is not reproduced');
  if (read.instrument) throw no('instrument', '@nestjs/observe is reproduced for Express');
}

/** Methods of the application that mean the same on both adapters. */
const SHARED = new Set(['useGlobalPipes', 'useGlobalGuards', 'useGlobalInterceptors', 'useGlobalFilters', 'setGlobalPrefix', 'get', 'resolve', 'getUrl', 'listen', 'useLogger', 'flushLogs', 'select', 'init', 'close', 'enableVersioning', 'useWebSocketAdapter', 'connectMicroservice', 'startAllMicroservices', 'getHttpServer', 'useStaticAssets', 'setViewEngine']);
const WHY = {
  register: 'Fastify plugins run code of npm packages that nest-ultrafast does not translate',
  inject: 'Fastify\'s `inject()` is for tests',
  use: 'middleware on Fastify runs through @fastify/middie on Node\'s own request and response, which is not reproduced',
  enableCors: 'CORS is reproduced as the `cors` package of Express answers, not as @fastify/cors does',
  useBodyParser: 'only the body parsers Nest registers on Fastify itself are reproduced',
  getHttpAdapter: 'the adapter and the Fastify instance (`getInstance()`, its hooks, decorators and plugins) are not exposed',
  enableShutdownHooks: 'how Fastify closes its connections is not reproduced',
};

/** Refuses `app.<method>()` on Fastify unless it is one Nest answers itself. */
export function checkFastifyCall(node, method, refuse) {
  if (SHARED.has(method)) return;
  throw refuse(node, `\`app.${method}()\` is not supported on Fastify${WHY[method] ? `: ${WHY[method]}` : ' yet'}`, FASTIFY_HELP);
}

/** The host of `app.listen(port, host)`: an address, or `localhost`, which is Fastify's default. */
export function checkFastifyHost(node, host, refuse) {
  if (host === 'localhost' || (host !== null && (/^\d{1,3}(\.\d{1,3}){3}$/.test(host) || (host.includes(':') && /^[0-9A-Fa-f:.]+$/.test(host))))) return;
  throw refuse(node, "the host of `app.listen()` on Fastify must be an IP address or 'localhost' written here (`app.listen(port, '0.0.0.0')`): without one Fastify listens on `localhost` only, so what an unset host means depends on the environment", FASTIFY_HELP);
}
