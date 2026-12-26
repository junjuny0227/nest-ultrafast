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
function isAdapterType(checker, type) {
  if (type.isUnion()) return type.types.some((part) => isAdapterType(checker, part));
  if (['ExpressAdapter', 'FastifyAdapter', 'AbstractHttpAdapter'].includes(type.symbol?.name)) return true;
  return Boolean(type.isClassOrInterface() && checker.getBaseTypes(type).some((base) => isAdapterType(checker, base)));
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
]);

/**
 * Finds out whether the application runs on Fastify, before anything of it is read, and
 * refuses the imports whose support is Express's. An import of types only is none.
 */
export function readAdapter(project, bag) {
  const { program, checker } = project;
  const loads = (project.loads ??= new LoadOrder(project));
  const files = program.getSourceFiles().filter((file) => !file.isDeclarationFile && !file.fileName.split(path.sep).join('/').includes('/node_modules/') && loads.bodyStart.has(file));
  const creates = (node) =>
    (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && node.expression.name.text === 'create' &&
      node.arguments.length > 1 && isFastifyAdapter(checker, node.arguments[1]) &&
      packageExport(checker, unwrap(node.expression.expression), ['@nestjs/core'])?.name === 'NestFactory') ||
    Boolean(ts.forEachChild(node, creates));
  active = files.some(creates);
  if (!active) return;
  for (const file of files) {
    for (const statement of file.statements) {
      if (!ts.isImportDeclaration(statement) || !ts.isStringLiteral(statement.moduleSpecifier)) continue;
      const specifier = statement.moduleSpecifier.text;
      const clause = statement.importClause;
      const names = clause?.namedBindings && ts.isNamedImports(clause.namedBindings) ? clause.namedBindings.elements : [];
      if (specifier === '@nestjs/swagger') {
        const setup = names.find((name) => (name.propertyName ?? name.name).text === 'SwaggerModule');
        if (setup) bag.at(setup, Code.PACKAGE, '`SwaggerModule` of @nestjs/swagger is not supported on Fastify yet: its pages are reproduced as Express serves them', { help: FASTIFY_HELP });
        continue;
      }
      const why = EXPRESS_ONLY.get(specifier);
      if (!why || (clause && importsTypesOnly(checker, clause, names))) continue;
      bag.at(statement.moduleSpecifier, Code.PACKAGE, `\`${specifier}\` is not supported in an application on Fastify: ${why}`, { help: FASTIFY_HELP });
    }
  }
}

function importsTypesOnly(checker, clause, names) {
  if (clause.isTypeOnly) return true;
  if (clause.name || names.length === 0) return false;
  return names.every((name) => name.isTypeOnly || !((resolveSymbol(checker, name.name)?.flags ?? ts.SymbolFlags.Value) & ts.SymbolFlags.Value));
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
