// The entry file: `async function bootstrap() { const app = await NestFactory.create(M);
// await app.listen(port); }` followed by `bootstrap();`, `void bootstrap();` or (in an ES
// module) `await bootstrap();`.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { compileBootstrapTail } from './handler.mjs';
import { isEsmFile } from './loadorder.mjs';
import { readPackageInstrument } from './packages/index.mjs';
import { Problem, literal, objectEntries } from './packages/values.mjs';
import { classDeclarationOf, isFromPackage, packageExport, resolveSymbol } from './symbols.mjs';
import { NEST_CORE, NEST_HELP, checkVersions, packageDirOf } from './versions.mjs';

const UNSUPPORTED_HELP =
  'bootstrap supports `NestFactory.create(AppModule)`, `app.useGlobalPipes/Guards/Interceptors(new X())`, `app.setGlobalPrefix(prefix, { exclude })`, `app.enableShutdownHooks()`, `app.listen(port)` and, after it, statements such as `console.log(`...${await app.getUrl()}`)`';
const PREFIX_HELP =
  '`app.setGlobalPrefix()` takes a string and optionally `{ exclude: [...] }` with paths (strings) or `{ path, method: RequestMethod.X }` objects';
const GLOBALS = { useGlobalPipes: 'pipe', useGlobalGuards: 'guard', useGlobalInterceptors: 'interceptor' };

/**
 * Options of `NestFactory.create()` that are accepted with the value that is Nest 12's
 * default (`appOptions.bodyParser !== false`, `!!appOptions.rawBody`, ...), which
 * changes nothing; any other value is reported with why it is not reproduced.
 */
const DEFAULT_OPTIONS = {
  abortOnError: [true, 'an error while the application starts always ends the process here'],
  autoFlushLogs: [true, "Nest's startup log is not reproduced, so there is nothing to buffer"],
  bodyParser: [true, 'the JSON and urlencoded body parsers always run'],
  bufferLogs: [false, "Nest's startup log is not reproduced, so there is nothing to buffer"],
  cors: [false, 'CORS is not reproduced yet'],
  forceCloseConnections: [false, 'busy connections always get to finish their response'],
  preview: [false, 'preview mode (no providers created) is not reproduced'],
  rawBody: [false, 'the raw request body (`req.rawBody`) is not kept'],
  return503OnClosing: [false, 'requests while closing are answered as usual'],
  snapshot: [false, 'the graph snapshot is not recorded'],
};
const OTHER_OPTIONS = {
  logger: "the binary writes Nest's logger lines in its own form (docs/diagnostics.md#known-differences), so a logger or log levels cannot be set yet",
  httpsOptions: 'the binary serves HTTP only',
  cookies: 'cookie parsing is not reproduced yet',
  forceConsole: "the binary writes Nest's logger lines in its own form",
  moduleIdGeneratorAlgorithm: 'module ids are not observable in the binary, and only the default is reproduced',
  routeConflictPolicy: "only Nest's default route conflict handling is reproduced",
  routeResolutionStrategy: "only Nest's default route resolution is reproduced",
};
const OPTIONS_HELP =
  "`NestFactory.create(AppModule, options)` supports `instrument: ObserveInstrument` (@nestjs/observe) and Nest's default values of `abortOnError` (true), `autoFlushLogs` (true), `bodyParser` (true), `bufferLogs` (false), `cors` (false), `forceCloseConnections` (false), `preview` (false), `rawBody` (false), `return503OnClosing` (false) and `snapshot` (false)";

/** @returns {{ rootModule: ts.ClassDeclaration, port: object, source: object } | null} */
export function readBootstrap(project, bag) {
  const { checker, entryFile } = project;
  const functions = new Map();
  let invoked = null;

  for (const statement of entryFile.statements) {
    if (ts.isImportDeclaration(statement)) continue;
    // `declare const module: any;`: an ambient declaration emits no JavaScript.
    if ((ts.getModifiers(statement) ?? []).some((m) => m.kind === ts.SyntaxKind.DeclareKeyword)) continue;
    if (ts.isFunctionDeclaration(statement) && statement.name && statement.body) {
      functions.set(resolveSymbol(checker, statement.name), statement);
      continue;
    }
    const call = ts.isExpressionStatement(statement) ? invocation(statement.expression) : null;
    if (call && !invoked) {
      invoked = call;
      continue;
    }
    bag.at(statement, Code.BOOTSTRAP, 'unsupported statement in the entry file', { help: UNSUPPORTED_HELP });
  }

  const bootstrap = invoked && functions.get(resolveSymbol(checker, invoked.expression));
  if (!bootstrap) {
    bag.at(invoked ?? entryFile, Code.BOOTSTRAP, 'cannot find the invoked bootstrap function', {
      help: 'the entry file should declare `async function bootstrap()` and call it',
    });
    return null;
  }
  return readBootstrapBody(project, bootstrap, bag);
}

/** `f()`, `void f()` or `await f()` with no arguments. */
function invocation(expression) {
  const inner = ts.isVoidExpression(expression) || ts.isAwaitExpression(expression) ? expression.expression : expression;
  return ts.isCallExpression(inner) && ts.isIdentifier(inner.expression) && inner.arguments.length === 0
    ? inner
    : null;
}

function readBootstrapBody(project, bootstrap, bag) {
  const { checker } = project;
  let appSymbol = null;
  let rootModule = null;
  let port = null;
  const globals = [];
  const statements = bootstrap.body.statements;
  let afterListen = [];
  let globalPrefix = null;
  // One list of signal names per `app.enableShutdownHooks()` call (empty: Nest's default).
  const shutdownHooks = [];
  // `NestFactory.create(M, { instrument })`: the package's instrument.
  let instrument = null;

  for (const [index, statement] of statements.entries()) {
    const create = !appSymbol && nestFactoryCreate(checker, statement);
    if (create) {
      appSymbol = resolveSymbol(checker, create.name);
      // The version policy for Nest itself, where the application starts it.
      const versionProblem = checkVersions(NEST_CORE, create.coreDir);
      if (versionProblem) bag.at(create.call, Code.PACKAGE, versionProblem, { help: NEST_HELP });
      const [moduleArg, optionsArg, ...extra] = create.call.arguments;
      if (!moduleArg || extra.length > 0) {
        bag.at(create.call, Code.BOOTSTRAP, '`NestFactory.create()` takes the root module and, optionally, options here', {
          help: OPTIONS_HELP,
        });
        continue;
      }
      if (optionsArg) {
        const options = readCreateOptions(project, optionsArg, bag);
        if (!options) continue;
        instrument = options.instrument;
      }
      rootModule = classDeclarationOf(checker, moduleArg);
      if (!rootModule || isFromPackage(rootModule)) {
        bag.at(moduleArg, Code.BOOTSTRAP, 'the root module must be a class declared in this application');
        rootModule = null;
      }
      continue;
    }
    const listen = appSymbol && !port && appListen(checker, statement, appSymbol);
    if (listen) {
      port = readPort(listen, bag);
      // What follows `await app.listen()` runs once the server listens.
      const esm = isEsmFile(project.program, project.entryFile);
      afterListen = compileBootstrapTail(project, statements.slice(index + 1), appSymbol, bag, { esm }) ?? [];
      break;
    }
    const call = appSymbol && !port && appCall(checker, statement, appSymbol);
    if (call?.name === 'setGlobalPrefix') {
      const read = readGlobalPrefix(checker, call.call, bag);
      // Nest keeps the last prefix, and the last options given with one.
      if (read) globalPrefix = { prefix: read.prefix, exclude: read.exclude ?? globalPrefix?.exclude ?? [] };
      continue;
    }
    if (call?.name === 'enableShutdownHooks') {
      const signals = readSignals(call.call, bag);
      if (signals) shutdownHooks.push(signals.list);
      continue;
    }
    const global = appSymbol && !port && useGlobal(checker, statement, appSymbol);
    if (global) {
      for (const node of global.call.arguments) globals.push({ kind: global.kind, node });
      continue;
    }
    bag.at(statement, Code.BOOTSTRAP, `\`${firstLine(statement)}\` is not supported yet`, { help: UNSUPPORTED_HELP });
  }

  if (!rootModule || !port) {
    if (!bag.hasErrors()) {
      bag.at(bootstrap.name, Code.BOOTSTRAP, 'bootstrap must create the app and call `app.listen()`', {
        help: UNSUPPORTED_HELP,
      });
    }
    return null;
  }
  return { rootModule, port, source: bag.source(bootstrap), globals, afterListen, globalPrefix, shutdownHooks, instrument };
}

/**
 * The options of `NestFactory.create(M, options)`: `{ instrument }` (null without
 * one), or null after diagnostics. Every option is read: the `instrument` of a
 * supported package, or one of Nest's with its default value; anything else is
 * reported by name.
 */
function readCreateOptions(project, node, bag) {
  const fail = (at, message) => {
    bag.at(at, Code.BOOTSTRAP, message, { help: OPTIONS_HELP });
    return null;
  };
  if (ts.isNewExpression(unwrap(node))) {
    return fail(node, 'an HTTP adapter (`NestFactory.create(AppModule, adapter)`) is not supported: nest-ultrafast reproduces Nest on Express, its default adapter');
  }
  const entries = objectEntries(project, node);
  if (entries instanceof Problem) return fail(entries.node, `the options of \`NestFactory.create()\` ${entries.message}`);
  let instrument = null;
  let ok = true;
  for (const { key, keyNode, node: valueNode } of entries) {
    if (key === 'instrument') {
      const read = readPackageInstrument(project.checker, bag, valueNode);
      if (read === undefined) {
        ok = fail(valueNode, '`instrument` must be the `ObserveInstrument` that `createObserveModule()` of @nestjs/observe returns here') ?? false;
      } else if (read === null) {
        ok = false;
      } else {
        instrument = read;
      }
    } else if (Object.hasOwn(DEFAULT_OPTIONS, key)) {
      const [standard, why] = DEFAULT_OPTIONS[key];
      const value = literal(project, valueNode);
      if (value instanceof Problem || typeof value !== 'boolean') {
        ok = fail(valueNode, `\`${key}\` of \`NestFactory.create()\` must be \`true\` or \`false\` here`) ?? false;
      } else if (value !== standard) {
        ok = fail(keyNode, `\`${key}: ${value}\` is not supported yet: ${why}`) ?? false;
      }
    } else if (Object.hasOwn(OTHER_OPTIONS, key)) {
      ok = fail(keyNode, `the \`${key}\` option of \`NestFactory.create()\` is not supported yet: ${OTHER_OPTIONS[key]}`) ?? false;
    } else {
      ok = fail(keyNode, `\`${key}\` is not an option of \`NestFactory.create()\` that nest-ultrafast supports`) ?? false;
    }
  }
  return ok ? { instrument } : null;
}

/** `app.<name>(...)` as a statement, on the bootstrap's `app`. */
function appCall(checker, statement, appSymbol) {
  if (!ts.isExpressionStatement(statement) || !ts.isCallExpression(statement.expression)) return null;
  const call = statement.expression;
  if (!ts.isPropertyAccessExpression(call.expression)) return null;
  const { expression: receiver, name } = call.expression;
  if (!ts.isIdentifier(receiver) || resolveSymbol(checker, receiver) !== appSymbol) return null;
  return { name: name.text, call };
}

/** A string literal or a module-level `const` of one. */
function constantString(checker, node) {
  node = unwrap(node);
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return node.text;
  if (!ts.isIdentifier(node)) return null;
  const declaration = resolveSymbol(checker, node)?.declarations?.[0];
  if (!declaration || !ts.isVariableDeclaration(declaration) || !(declaration.parent.flags & ts.NodeFlags.Const)) return null;
  const init = declaration.initializer && unwrap(declaration.initializer);
  return init && (ts.isStringLiteral(init) || ts.isNoSubstitutionTemplateLiteral(init)) ? init.text : null;
}

/**
 * `app.setGlobalPrefix(prefix, { exclude })`: `{ prefix, exclude }`, where `exclude` is
 * null when no options were given (Nest keeps the previous ones then). Each excluded
 * route is `{ path, method, tokens }`: the path as `mapToExcludeRoute` compiles it
 * (after `LegacyRouteConverter.tryConvert`), `method` the `RequestMethod` member name
 * (`ALL` for a string) and `tokens` its path-to-regexp tokens.
 */
function readGlobalPrefix(checker, call, bag) {
  const [prefixNode, optionsNode, ...rest] = call.arguments;
  const fail = (node, message) => {
    bag.at(node, Code.BOOTSTRAP, message, { help: PREFIX_HELP });
    return null;
  };
  if (!prefixNode || rest.length > 0) return fail(call, '`app.setGlobalPrefix()` takes a prefix and optional options');
  const prefix = constantString(checker, prefixNode);
  if (prefix === null) return fail(prefixNode, 'the global prefix must be a string literal here');
  // The prefix becomes part of every route's path: literal text and `:name` segments.
  const tokens = parsePathPattern(prefix);
  const plain = Array.isArray(tokens) && tokens.every((t) => t.kind === 'text' || (t.kind === 'param' && /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(t.name)));
  if (!plain || /:[^/]*:|[^/]:/.test(prefix)) {
    return fail(prefixNode, 'the global prefix may only have literal segments and whole-segment `:name` parameters here');
  }
  if (!optionsNode) return { prefix, exclude: null };
  const options = unwrap(optionsNode);
  if (!ts.isObjectLiteralExpression(options)) return fail(optionsNode, 'the options of `app.setGlobalPrefix()` must be an object literal here');
  let exclude = [];
  for (const property of options.properties) {
    const name = ts.isPropertyAssignment(property) && ts.isIdentifier(property.name) ? property.name.text : null;
    if (name !== 'exclude') return fail(property, 'only the `exclude` option of `app.setGlobalPrefix()` is supported yet');
    const list = unwrap(property.initializer);
    if (!ts.isArrayLiteralExpression(list)) return fail(property.initializer, '`exclude` must be an array literal here');
    exclude = [];
    for (const element of list.elements) {
      const route = excludedRoute(checker, element, fail);
      if (!route) return null;
      exclude.push(route);
    }
  }
  return { prefix, exclude };
}

function excludedRoute(checker, element, fail) {
  const node = unwrap(element);
  let path = constantString(checker, node);
  let method = 'ALL';
  if (path === null) {
    if (!ts.isObjectLiteralExpression(node)) return fail(element, 'an excluded route must be a path or `{ path, method }` here');
    method = null;
    for (const property of node.properties) {
      const name = ts.isPropertyAssignment(property) && ts.isIdentifier(property.name) ? property.name.text : null;
      if (name === 'path') {
        path = constantString(checker, property.initializer);
        if (path === null) return fail(property.initializer, 'the path of an excluded route must be a string literal here');
      } else if (name === 'method') {
        const member = unwrap(property.initializer);
        const target = ts.isPropertyAccessExpression(member) ? member.expression : null;
        if (!target || packageExport(checker, target, ['@nestjs/common'])?.name !== 'RequestMethod') {
          return fail(property.initializer, 'the method of an excluded route must be a `RequestMethod` member here');
        }
        method = member.name.text;
      } else {
        return fail(property, 'an excluded route takes `path` and `method` here (no `version`)');
      }
    }
    if (path === null) return fail(element, 'an excluded route needs a `path`');
  }
  const converted = convertLegacyRoute(path);
  // `compileExcludedPath`: no trailing slash, a leading one, `/` for an empty path.
  const routePath = addLeadingSlash(converted.length > 1 ? converted.replace(/\/+$/, '') : converted) || '/';
  const mount = addLeadingSlash(converted);
  for (const checked of [routePath, mount]) {
    const tokens = parsePathPattern(checked);
    if (typeof tokens === 'string') return fail(element, `\`${path}\` is not a path Nest can exclude: ${tokens}`);
  }
  return { path: routePath, mount, method };
}

function addLeadingSlash(path) {
  return path && !path.startsWith('/') && !path.startsWith('{/') ? `/${path}` : path;
}

/** `LegacyRouteConverter.tryConvert` of Nest 12: `*` and `(.*)` wildcards to `{*path}`. */
function convertLegacyRoute(route) {
  const withSlash = route.startsWith('/') ? route : `/${route}`;
  const normalized = route.endsWith('/') ? withSlash : `${withSlash}/`;
  if (normalized.endsWith('/(.*)/')) return route.replace('(.*)', '{*path}');
  if (normalized.endsWith('/*/')) return route.replace('*', '{*path}');
  if (normalized.endsWith('/+/')) return route.replace('/+', '/*path');
  if (normalized.includes('/*/')) return route.replaceAll(/\/\*(?=\/)/g, (match, offset) => `/*path${offset}`);
  return route;
}

const ID_START = /[$_\p{ID_Start}]/u;
const ID_CONTINUE = /[$\u200c\u200d\p{ID_Continue}]/u;

/**
 * path-to-regexp 8's `parse()`: text, `:name` parameters, `*name` wildcards, `{...}`
 * optional groups and `\\` escapes. Returns the tokens, or the message of the
 * `TypeError` it throws.
 */
function parsePathPattern(path) {
  const chars = [...path];
  let i = 0;
  const name = () => {
    let value = '';
    if (chars[i] === '"') {
      i++;
      while (i < chars.length && chars[i] !== '"') {
        if (chars[i] === '\\') i++;
        value += chars[i++] ?? '';
      }
      if (chars[i] !== '"') return null;
      i++;
      return value || null;
    }
    if (!ID_START.test(chars[i] ?? '')) return null;
    value += chars[i++];
    while (i < chars.length && ID_CONTINUE.test(chars[i])) value += chars[i++];
    return value;
  };
  const sequence = (closing) => {
    const tokens = [];
    let text = '';
    const flush = () => {
      if (text) tokens.push({ kind: 'text', value: text });
      text = '';
    };
    while (i < chars.length) {
      const c = chars[i];
      if (c === '}' && closing) {
        flush();
        i++;
        return tokens;
      }
      if (c === '\\') {
        text += chars[i + 1] ?? '';
        i += 2;
      } else if (c === ':' || c === '*') {
        flush();
        i++;
        const n = name();
        if (n === null) throw `missing parameter name at index ${i}`;
        tokens.push({ kind: c === ':' ? 'param' : 'wildcard', name: n });
      } else if (c === '{') {
        flush();
        i++;
        tokens.push({ kind: 'group', tokens: sequence(true) });
      } else if ('()[]?+!}'.includes(c)) {
        throw `unexpected ${c} at index ${i}`;
      } else {
        text += c;
        i++;
      }
    }
    if (closing) throw `unexpected end at index ${i}, expected }`;
    flush();
    return tokens;
  };
  try {
    return sequence(false);
  } catch (message) {
    if (typeof message !== 'string') throw message;
    return message;
  }
}

/** `app.enableShutdownHooks()` or `app.enableShutdownHooks(['SIGTERM', ...])`: `{ list }`. */
function readSignals(call, bag) {
  const [signalsNode, ...rest] = call.arguments;
  const fail = (node, message) => {
    bag.at(node, Code.BOOTSTRAP, message, { help: '`app.enableShutdownHooks()` takes no arguments or an array of signal names' });
    return null;
  };
  if (rest.length > 0) return fail(rest[0], 'options of `app.enableShutdownHooks()` are not supported yet');
  if (!signalsNode) return { list: [] };
  const list = unwrap(signalsNode);
  if (!ts.isArrayLiteralExpression(list)) return fail(signalsNode, 'the signals must be an array literal of strings here');
  const signals = [];
  for (const element of list.elements) {
    const value = unwrap(element);
    if (!ts.isStringLiteral(value) && !ts.isNoSubstitutionTemplateLiteral(value)) {
      return fail(element, 'a signal must be a string literal here');
    }
    signals.push(value.text);
  }
  return { list: signals };
}

function unwrap(node) {
  while (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isSatisfiesExpression(node) || ts.isNonNullExpression(node)) {
    node = node.expression;
  }
  return node;
}

/** `app.useGlobalPipes(...)`, `app.useGlobalGuards(...)`, `app.useGlobalInterceptors(...)` */
function useGlobal(checker, statement, appSymbol) {
  if (!ts.isExpressionStatement(statement) || !ts.isCallExpression(statement.expression)) return null;
  const call = statement.expression;
  if (!ts.isPropertyAccessExpression(call.expression)) return null;
  const { expression: receiver, name } = call.expression;
  const kind = GLOBALS[name.text];
  if (!kind || !ts.isIdentifier(receiver) || resolveSymbol(checker, receiver) !== appSymbol) return null;
  return { kind, call };
}

/** `const app = await NestFactory.create(...)`, with `@nestjs/core`'s installed directory. */
function nestFactoryCreate(checker, statement) {
  if (!ts.isVariableStatement(statement)) return null;
  const [declaration] = statement.declarationList.declarations;
  if (statement.declarationList.declarations.length !== 1 || !ts.isIdentifier(declaration.name)) return null;
  const init = declaration.initializer;
  const call = init && ts.isAwaitExpression(init) ? init.expression : null;
  if (!call || !ts.isCallExpression(call) || !ts.isPropertyAccessExpression(call.expression)) return null;
  const { expression: receiver, name } = call.expression;
  if (name.text !== 'create') return null;
  const factory = packageExport(checker, receiver, ['@nestjs/core']);
  if (factory?.name !== 'NestFactory') return null;
  // `@nestjs/core`'s directory, from the file that declares `NestFactory`.
  const coreDir = packageDirOf(resolveSymbol(checker, receiver).declarations[0].getSourceFile().fileName, '@nestjs/core');
  return { name: declaration.name, call, coreDir };
}

/** `await app.listen(port)` or `app.listen(port)` */
function appListen(checker, statement, appSymbol) {
  if (!ts.isExpressionStatement(statement)) return null;
  const expression = ts.isAwaitExpression(statement.expression) ? statement.expression.expression : statement.expression;
  if (!ts.isCallExpression(expression) || !ts.isPropertyAccessExpression(expression.expression)) return null;
  const { expression: receiver, name } = expression.expression;
  if (name.text !== 'listen' || !ts.isIdentifier(receiver)) return null;
  return resolveSymbol(checker, receiver) === appSymbol ? expression : null;
}

function readPort(listen, bag) {
  if (listen.arguments.length !== 1) {
    bag.at(listen, Code.BOOTSTRAP, '`app.listen()` takes exactly a port here; a host argument is not supported yet');
    return null;
  }
  const arg = listen.arguments[0];
  if (ts.isNumericLiteral(arg)) return fixedPort(arg, bag);
  if (
    ts.isBinaryExpression(arg) &&
    (arg.operatorToken.kind === ts.SyntaxKind.QuestionQuestionToken || arg.operatorToken.kind === ts.SyntaxKind.BarBarToken)
  ) {
    const name = processEnvName(arg.left);
    if (name && ts.isNumericLiteral(arg.right)) {
      const fallback = arg.operatorToken.kind === ts.SyntaxKind.QuestionQuestionToken ? 'nullish' : 'falsy';
      const port = fixedPort(arg.right, bag);
      return port && { kind: 'env', name, default: port.value, fallback };
    }
  }
  bag.at(arg, Code.BOOTSTRAP, 'the port must be a number or `process.env.NAME ?? number`');
  return null;
}

function fixedPort(literal, bag) {
  const value = Number(literal.text);
  if (!Number.isInteger(value) || value < 0 || value > 65535) {
    bag.at(literal, Code.BOOTSTRAP, `${literal.text} is not a TCP port`);
    return null;
  }
  return { kind: 'fixed', value };
}

/** `process.env.PORT` or `process.env['PORT']` → 'PORT' */
function processEnvName(node) {
  const isProcessEnv = (expression) =>
    ts.isPropertyAccessExpression(expression) &&
    ts.isIdentifier(expression.expression) &&
    expression.expression.text === 'process' &&
    expression.name.text === 'env';
  if (ts.isPropertyAccessExpression(node) && isProcessEnv(node.expression)) return node.name.text;
  if (ts.isElementAccessExpression(node) && isProcessEnv(node.expression) && ts.isStringLiteral(node.argumentExpression)) {
    return node.argumentExpression.text;
  }
  return null;
}

function firstLine(node) {
  const text = node.getText().split('\n')[0].trim();
  return text.length > 60 ? `${text.slice(0, 57)}...` : text;
}
