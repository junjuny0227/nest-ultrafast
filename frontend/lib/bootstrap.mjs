// The entry file: `async function bootstrap() { const app = await NestFactory.create(M);
// await app.listen(port); }` followed by `bootstrap();`, `void bootstrap();` or (in an ES
// module) `await bootstrap();`. The function may also be a `const` of an async arrow
// function, exported, or imported from another file of the application; the entry file
// and the function may declare `const`s of literals and `process.env` reads (pure
// values, see `isPure`), which the listen port and the statements after
// `app.listen()` may read.

import { createRequire } from 'node:module';
import path from 'node:path';

import ts from 'typescript';

import { Code, DiagnosticBag } from './diagnostics.mjs';
import { BOOT_REPORTED, Unsupported, awaitIn, compileBootstrapTail, compileEntry, compileExpression, compileHelpersNow, compiledHelpers, findMethod, isAsync, isExpressApplication, isNestApplication, setBoot } from './handler.mjs';
import { adapterKind, checkFastifyCall, checkFastifyHost, checkFastifyOptions, choosesAdapter, isAdapterValue, isFastifyAdapter, onFastify, readFastifyAdapter } from './fastify.mjs';
import { heldAdapterOptions, readAdapterCall, usesGateways } from './gateways.mjs';
import { isEsmFile } from './loadorder.mjs';
import { packageTypeMethods, readPackageInstrument, readPackageToken } from './packages/index.mjs';
import { FASTIFY_VIEW_HELP, readFastifyStatic, readFastifyViews } from './packages/fastify-plugins.mjs';
import { VIEW_HELP, hbsProblem } from './packages/hbs.mjs';
import { readStaticOptions } from './packages/serve-static.mjs';
import { FsPathValue, Problem, followConst, fsPath, literal, objectEntries } from './packages/values.mjs';
import { ClassRef, RequestMethodRef, SWAGGER_HELP, exportedName } from './swagger-capture.mjs';
import { classDeclarationOf, isFromPackage, packageExport, resolveSymbol } from './symbols.mjs';
import { FIXED_IN, MODELLED_IN, NEST_CORE, NEST_CORE_FASTIFY, NEST_FASTIFY_HELP, NEST_HELP, checkVersions, installedBefore, loadedPackageDir, packageDirOf, releasesOf, resolvePackageDir } from './versions.mjs';

const UNSUPPORTED_HELP =
  'bootstrap supports `NestFactory.create(AppModule, options)`, `app.useGlobalPipes/Guards/Interceptors(new X())`, `app.enableCors(options)`, `app.setGlobalPrefix(prefix, { exclude })`, `app.enableShutdownHooks()`, `app.get(ConfigService)` or `app.get(SomeProvider)` and calls of their methods, `Logger` and `console` lines, `app.useLogger(...)`, `const`s of such values, `app.listen(port, host)` and, after it, statements such as `console.log(`...${await app.getUrl()}`)`';
const PREFIX_HELP =
  '`app.setGlobalPrefix()` takes a string and optionally `{ exclude: [...] }` with paths (strings) or `{ path, method: RequestMethod.X }` objects';
const GLOBALS = { useGlobalPipes: 'pipe', useGlobalGuards: 'guard', useGlobalInterceptors: 'interceptor' };

/**
 * Options of `NestFactory.create()` that are accepted with the value that is Nest 12's
 * default (`appOptions.bodyParser !== false`, `!!appOptions.rawBody`, ...), which
 * changes nothing; any other value is reported with why it is not reproduced.
 */
const DEFAULT_OPTIONS = {
  autoFlushLogs: [true, 'only the automatic flush of the lines `bufferLogs` keeps (when `app.listen()` initializes the application) is reproduced'],
  bodyParser: [true, 'the JSON and urlencoded body parsers always run'],
  preview: [false, 'preview mode (no providers created) is not reproduced'],
  rawBody: [false, 'the raw request body (`req.rawBody`) is not kept'],
  return503OnClosing: [false, 'requests while closing are answered as usual'],
  snapshot: [false, 'the graph snapshot is not recorded'],
};
const OTHER_OPTIONS = {
  httpsOptions: 'the binary serves HTTP only',
  cookies: 'cookie parsing is not reproduced yet',
  forceConsole: "the binary writes Nest's logger lines in its own form",
  moduleIdGeneratorAlgorithm: 'module ids are not observable in the binary, and only the default is reproduced',
  routeConflictPolicy: "only Nest's default route conflict handling is reproduced",
  routeResolutionStrategy: "only Nest's default route resolution is reproduced",
};
/** Options of `NestFactory.create()`'s HTTP application that a standalone application context does not have. */
const HTTP_OPTIONS = ['cors', 'bodyParser', 'rawBody', 'forceCloseConnections', 'return503OnClosing', 'httpsOptions', 'cookies', 'routeConflictPolicy', 'routeResolutionStrategy'];
const CONTEXT_OPTIONS_HELP =
  '`NestFactory.createApplicationContext(AppModule, options)` supports `abortOnError` and `bufferLogs` (`true` or `false`), `logger` (an array of log levels, `true` or `false`) and Nest\'s default values of `autoFlushLogs` (true), `preview` (false) and `snapshot` (false)';
const OPTIONS_HELP =
  "`NestFactory.create(AppModule, options)` supports `instrument: ObserveInstrument` (@nestjs/observe), `abortOnError`, `bodyParser`, `bufferLogs` and `rawBody` (`true` or `false`), `logger` (an array of log levels, `true` or `false`), `cors` (`true`, `false` or the options of `app.enableCors()`), `forceCloseConnections` (`true` or `false`) and Nest's default values of `autoFlushLogs` (true), `preview` (false), `return503OnClosing` (false) and `snapshot` (false)";

/**
 * The bootstrap: in the statement form below when it is one (the IR the existing apps
 * are proven with), else as application code (`readBootstrapCode`). With gateways (M24) it
 * is always code: `app.listen()` registers them there.
 * @returns {{ rootModule: ts.ClassDeclaration, port: object, source: object } | null}
 */
export function readBootstrap(project, bag) {
  if (usesGateways(project.program)) return readBootstrapCode(project, bag);
  const probe = new DiagnosticBag(bag.appDir);
  const read = readBootstrapStatements(project, probe);
  // A form refused only for the installed release (versions.mjs `FIXED_IN`) is refused
  // alike as application code, whose reading of the rest may differ: the statement
  // form's reading stands.
  if (read && probe.items.every((d) => FIX_REFUSALS.has(d))) {
    bag.items.push(...probe.items);
    return read;
  }
  return readBootstrapCode(project, bag);
}

/** Diagnostics of forms that answer differently under an older installed release. */
const FIX_REFUSALS = new WeakSet();

function readBootstrapStatements(project, bag) {
  const { checker, entryFile } = project;
  const context = {
    project,
    pure: new Map(),
    functions: new Map(),
    // `const logger = new Logger(context)` of @nestjs/common: symbol -> the `new` expression.
    loggers: new Map(),
    // `app.get(token)` calls: `{ ir: { token, name, source }, declaration, methods }`.
    appGets: [],
    // `const config = app.get(ConfigService)`: symbol -> index in `appGets`.
    providerLocals: new Map(),
    // `const port = config.get('PORT')` before `app.listen()`: symbol -> `{ name, init, recomputable }`.
    values: new Map(),
  };
  let invoked = null;
  let startFailure = null;

  for (const statement of entryFile.statements) {
    if (ts.isImportDeclaration(statement) || ts.isImportEqualsDeclaration(statement)) continue;
    // `declare const module: any;`: an ambient declaration emits no JavaScript.
    if ((ts.getModifiers(statement) ?? []).some((m) => m.kind === ts.SyntaxKind.DeclareKeyword)) continue;
    // Types and interfaces emit nothing; `export { main }` only names what the file exports.
    if (ts.isTypeAliasDeclaration(statement) || ts.isInterfaceDeclaration(statement)) continue;
    if (ts.isExportDeclaration(statement)) continue;
    if (moduleLevel(context, statement)) continue;
    const call = ts.isExpressionStatement(statement) ? invocation(statement.expression) : null;
    if (call && !invoked) {
      invoked = call;
      continue;
    }
    const chained = ts.isExpressionStatement(statement) ? chainedInvocation(statement.expression) : null;
    // `bootstrap().catch((error) => { console.error(...); process.exit(1); })`
    if (chained?.handler && !invoked) {
      startFailure = readCatchHandler(context, chained.handler, bag);
      invoked = chained.call;
      continue;
    }
    if (chained) {
      bag.at(chained.name, Code.BOOTSTRAP, `\`bootstrap().${chained.name.text}(...)\` is not supported yet: its handler runs when the promise of bootstrap() settles, and nest-ultrafast does not run it`, {
        help: CALL_HELP,
      });
      // The function is still read, so that its own diagnostics are reported too.
      if (!invoked) invoked = chained.call;
      continue;
    }
    reportEntryStatement(checker, bag, statement);
  }

  const bootstrap = invoked && bootstrapFunction(context, invoked.expression, bag);
  if (!bootstrap) {
    if (!bag.hasErrors()) {
      bag.at(invoked ?? entryFile, Code.BOOTSTRAP, 'cannot find the invoked bootstrap function', {
        help: 'the entry file should declare `async function bootstrap()` (or `const bootstrap = async () => { ... }`) and call it',
      });
    }
    return null;
  }
  const read = readBootstrapBody(project, bootstrap, bag, context);
  if (!read || !startFailure) return read;
  const { status, handler } = startFailure;
  return { ...read, startFailure: { status }, ...(handler.length > 0 ? { failureHandler: handler } : {}) };
}

const CALL_HELP =
  'the entry file may declare a bootstrap function (`async function bootstrap()`, `const bootstrap = async () => { ... }`, exported or imported from a file of the application), `const`s of literals and `process.env` reads, and call it once as `bootstrap();`, `void bootstrap();` or (in an ES module) `await bootstrap();`';

/**
 * A statement of the entry file (or of the file that declares the bootstrap function)
 * that runs nothing nest-ultrafast has to reproduce: a function declaration (recorded),
 * or a `const` of a function (recorded) or of a pure value (recorded, so the bootstrap
 * may read it). False for anything else.
 */
function moduleLevel(context, statement) {
  const { checker } = context.project;
  if (ts.isFunctionDeclaration(statement) && statement.name && statement.body) {
    context.functions.set(resolveSymbol(checker, statement.name), statement);
    return true;
  }
  if (!ts.isVariableStatement(statement) || !(statement.declarationList.flags & ts.NodeFlags.Const)) return false;
  const functions = [];
  const loggers = [];
  for (const declaration of statement.declarationList.declarations) {
    if (!ts.isIdentifier(declaration.name) || !declaration.initializer) return false;
    const init = unwrap(declaration.initializer);
    if ((ts.isArrowFunction(init) || ts.isFunctionExpression(init)) && ts.isBlock(init.body)) {
      functions.push([resolveSymbol(checker, declaration.name), init]);
    } else if (newLogger(checker, init)) {
      loggers.push([resolveSymbol(checker, declaration.name), init]);
    } else if (!isPure(context, init)) {
      return false;
    }
  }
  for (const [symbol, fn] of functions) context.functions.set(symbol, fn);
  for (const [symbol, created] of loggers) context.loggers.set(symbol, created);
  recordPure(context, statement);
  return true;
}

/** Records the pure `const`s a statement declares (functions aside). */
function recordPure(context, statement) {
  const { checker } = context.project;
  for (const declaration of statement.declarationList.declarations) {
    const init = unwrap(declaration.initializer);
    if (ts.isArrowFunction(init) || ts.isFunctionExpression(init) || newLogger(context.project.checker, init)) continue;
    context.pure.set(resolveSymbol(checker, declaration.name), { declaration, statement });
  }
}

/**
 * An expression that reads only literals, `process.env` and `const`s of the same kind,
 * and cannot throw: computing it at a later point gives the same value with no other
 * effect (the environment nest-ultrafast reads is fixed once the process started).
 */
function isPure(context, node, seen = new Set()) {
  const { project } = context;
  const { checker, program } = project;
  node = unwrap(node);
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node) || ts.isNumericLiteral(node)) return true;
  if ([ts.SyntaxKind.TrueKeyword, ts.SyntaxKind.FalseKeyword, ts.SyntaxKind.NullKeyword].includes(node.kind)) return true;
  if (ts.isTemplateExpression(node)) return node.templateSpans.every((span) => isPure(context, span.expression, seen));
  // An array of such values (`const ORIGINS = ['https://a.example']`): read where it is
  // given (the CORS options), never mutated by the statements nest-ultrafast reads.
  if (ts.isArrayLiteralExpression(node)) return node.elements.every((element) => !ts.isSpreadElement(element) && !ts.isOmittedExpression(element) && isPure(context, element, seen));
  if (processEnvName(checker, program, node) !== null) return true;
  if (ts.isIdentifier(node)) {
    const symbol = resolveSymbol(checker, node);
    if (node.text === 'undefined' && isDefaultLibrary(program, symbol)) return true;
    const declaration = symbol?.declarations?.[0];
    if (!declaration || !ts.isVariableDeclaration(declaration) || !declaration.initializer) return false;
    if (!(declaration.parent.flags & ts.NodeFlags.Const) || seen.has(declaration)) return false;
    if (declaration.getSourceFile() !== node.getSourceFile()) return false;
    // `seen` holds the `const`s on the way here (a cycle is not pure), not every one read.
    return isPure(context, declaration.initializer, new Set(seen).add(declaration));
  }
  if (ts.isPrefixUnaryExpression(node)) {
    return [ts.SyntaxKind.ExclamationToken, ts.SyntaxKind.MinusToken, ts.SyntaxKind.PlusToken].includes(node.operator) && isPure(context, node.operand, seen);
  }
  if (ts.isBinaryExpression(node)) {
    return PURE_OPERATORS.has(node.operatorToken.kind) && isPure(context, node.left, seen) && isPure(context, node.right, seen);
  }
  if (ts.isConditionalExpression(node)) {
    return isPure(context, node.condition, seen) && isPure(context, node.whenTrue, seen) && isPure(context, node.whenFalse, seen);
  }
  if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && !node.questionDotToken) {
    const name = node.expression.text;
    if (!['Number', 'String', 'parseInt'].includes(name) || !isDefaultLibrary(program, resolveSymbol(checker, node.expression))) return false;
    const [value, radix, ...rest] = node.arguments;
    if (!value || rest.length > 0 || (radix && (name !== 'parseInt' || !ts.isNumericLiteral(unwrap(radix)) || Number(unwrap(radix).text) !== 10))) return false;
    return !ts.isSpreadElement(value) && isPure(context, value, seen);
  }
  return false;
}

const PURE_OPERATORS = new Set([
  ts.SyntaxKind.PlusToken,
  ts.SyntaxKind.MinusToken,
  ts.SyntaxKind.AsteriskToken,
  ts.SyntaxKind.SlashToken,
  ts.SyntaxKind.PercentToken,
  ts.SyntaxKind.LessThanToken,
  ts.SyntaxKind.LessThanEqualsToken,
  ts.SyntaxKind.GreaterThanToken,
  ts.SyntaxKind.GreaterThanEqualsToken,
  ts.SyntaxKind.EqualsEqualsEqualsToken,
  ts.SyntaxKind.ExclamationEqualsEqualsToken,
  ts.SyntaxKind.AmpersandAmpersandToken,
  ts.SyntaxKind.BarBarToken,
  ts.SyntaxKind.QuestionQuestionToken,
]);

function isDefaultLibrary(program, symbol) {
  const declaration = symbol?.declarations?.[0];
  return Boolean(declaration && program.isSourceFileDefaultLibrary(declaration.getSourceFile()));
}

/** Node's global `process` (declared by @types/node or the default library), not a local. */
function isNodeProcess(checker, program, node) {
  if (!ts.isIdentifier(node) || node.text !== 'process') return false;
  return (resolveSymbol(checker, node)?.declarations ?? []).some((declaration) => {
    const file = declaration.getSourceFile();
    return program.isSourceFileDefaultLibrary(file) || file.fileName.split('\\').join('/').includes('/node_modules/@types/node/');
  });
}

/** `f()`, `void f()` or `await f()` with no arguments. */
function invocation(expression) {
  const inner = ts.isVoidExpression(expression) || ts.isAwaitExpression(expression) ? expression.expression : expression;
  return ts.isCallExpression(inner) && ts.isIdentifier(inner.expression) && inner.arguments.length === 0
    ? inner
    : null;
}

/** `f().catch(...)`, `f().then(...)`, `f().finally(...)` (possibly chained): the first handler's name. */
function chainedInvocation(expression) {
  let node = ts.isVoidExpression(expression) || ts.isAwaitExpression(expression) ? expression.expression : expression;
  let first = null;
  while (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && ['catch', 'then', 'finally'].includes(node.expression.name.text)) {
    first = node.expression.name;
    node = node.expression.expression;
  }
  const call = first && invocation(node);
  if (!call) return null;
  // Exactly `f().catch(handler)`: the handler the frontend reads.
  const outer = ts.isVoidExpression(expression) || ts.isAwaitExpression(expression) ? expression.expression : expression;
  const single = outer.expression?.expression === call && first.text === 'catch' && outer.arguments.length === 1;
  return { name: first, call, handler: single ? outer.arguments[0] : null };
}

const CATCH_HELP =
  'the `.catch()` handler of `bootstrap()` may take the error without reading it, write `console.log/info/debug/error/warn(...)` lines and the lines of a `Logger` of @nestjs/common (their arguments read literals, `const`s and `process.env`, not the error: its message and stack are Node\'s or Nest\'s text, which the binary does not reproduce), set `process.exitCode = n`, and must end with `process.exit()` or `process.exit(n)`; the binary also writes its own line about the failed start on stderr';

/**
 * `bootstrap().catch(handler)` whose handler ends with `process.exit()`: `{ status,
 * handler }`, the status the process ends with and the IR of its `console` and `Logger`
 * lines, written as Node writes them. Their arguments may not read the error: its
 * message and stack are Node's or Nest's text. A handler that does not exit is not
 * supported: whether Node then ends, and when, depends on what the failed start left
 * open (a port in use, a pipe `listen()` opened for a port that is not a number).
 * Null after a diagnostic.
 */
function readCatchHandler(context, handler, bag) {
  const { checker, program } = context.project;
  handler = unwrap(handler);
  if (!(ts.isArrowFunction(handler) || ts.isFunctionExpression(handler)) || handler.parameters.length > 1 || handler.asteriskToken) {
    bag.at(handler, Code.BOOTSTRAP, 'the handler of `bootstrap().catch()` must be a function written here, of at most one parameter', { help: CATCH_HELP });
    return null;
  }
  const param = handler.parameters[0];
  if (param && (!ts.isIdentifier(param.name) || param.initializer || param.dotDotDotToken)) {
    bag.at(param, Code.BOOTSTRAP, 'the parameter of the `.catch()` handler must be a plain name here', { help: CATCH_HELP });
    return null;
  }
  const errorSymbol = param ? resolveSymbol(checker, param.name) : null;
  const statements = ts.isBlock(handler.body) ? handler.body.statements : [ts.factory.createExpressionStatement(handler.body)];
  // `logger.error(...)` of a `Logger` of @nestjs/common: its lines, before the exit.
  const logs = new BootCode(context, null, bag, 'failure');
  logs.errorSymbol = errorSymbol;
  const lines = [];
  let status = 0;
  let ok = true;
  for (const statement of statements) {
    const at = statement.pos >= 0 ? statement : handler.body;
    const expression = ts.isExpressionStatement(statement) ? unwrap(statement.expression) : null;
    // `process.exitCode = n`
    if (
      expression && ts.isBinaryExpression(expression) && expression.operatorToken.kind === ts.SyntaxKind.EqualsToken &&
      ts.isPropertyAccessExpression(expression.left) && expression.left.name.text === 'exitCode' &&
      isNodeProcess(checker, program, expression.left.expression)
    ) {
      const code = exitStatus(expression.right);
      if (code === null) {
        bag.at(expression.right, Code.BOOTSTRAP, '`process.exitCode` must be an integer from 0 to 255 here', { help: CATCH_HELP });
        ok = false;
      } else status = code;
      continue;
    }
    if (expression && ts.isCallExpression(expression) && ts.isPropertyAccessExpression(expression.expression)) {
      const { expression: receiver, name } = expression.expression;
      // `process.exit(n)`: the process ends there; what follows never runs.
      if (name.text === 'exit' && isNodeProcess(checker, program, receiver)) {
        const [arg, ...rest] = expression.arguments;
        const code = arg ? exitStatus(arg) : status;
        if (code === null || rest.length > 0) {
          bag.at(arg ?? expression, Code.BOOTSTRAP, '`process.exit()` takes an integer from 0 to 255 here', { help: CATCH_HELP });
          return null;
        }
        if (!ok) return null;
        const handled = logs.finish(lines);
        return handled ? { status: code, handler: handled } : null;
      }
      // A `Logger` line, or `console.error(...)` (stderr), `console.log(...)` (stdout), ...
      if (logs.loggerOf(unwrap(receiver)) || isNodeConsole(checker, program, unwrap(receiver))) {
        const out = logs.run(statement);
        if (out) lines.push(...out);
        else ok = false;
        continue;
      }
    }
    bag.at(at, Code.BOOTSTRAP, `\`${firstLine(statement.pos >= 0 ? statement : handler.body)}\` is not supported in the \`.catch()\` handler of \`bootstrap()\``, { help: CATCH_HELP });
    ok = false;
  }
  if (ok) {
    bag.at(handler, Code.BOOTSTRAP, 'a `.catch()` handler of `bootstrap()` that does not end with `process.exit()` is not supported yet: whether Node then ends the process, and when, depends on what the failed start left open', { help: CATCH_HELP });
  }
  return null;
}

/** Node's global `console` (declared by @types/node or the default library), not a local. */
function isNodeConsole(checker, program, node) {
  if (!ts.isIdentifier(node) || node.text !== 'console') return false;
  return (resolveSymbol(checker, node)?.declarations ?? []).some((declaration) => {
    const file = declaration.getSourceFile();
    return program.isSourceFileDefaultLibrary(file) || file.fileName.split('\\').join('/').includes('/node_modules/@types/node/');
  });
}

/** An integer literal from 0 to 255: the status Node exits with. */
function exitStatus(node) {
  node = unwrap(node);
  if (!ts.isNumericLiteral(node)) return null;
  const value = Number(node.text);
  return Number.isInteger(value) && value >= 0 && value <= 255 ? value : null;
}

/** What a statement of the entry file does that nest-ultrafast does not run, if known. */
function entryStatementReason(checker, statement) {
  const call = firstCall(statement);
  if (call && ts.isPropertyAccessExpression(call.expression) && ts.isIdentifier(call.expression.expression) && call.expression.expression.text === 'process') {
    return `\`process.${call.expression.name.text}(...)\` is not supported: the binary has no \`process\` events (\`unhandledRejection\`, \`uncaughtException\`, signals other than \`app.enableShutdownHooks()\`'s), so the handler would never run`;
  }
  const created = firstNew(statement);
  if (created && isNestLogger(checker, created.expression)) return LOGGER_HELP;
  if (ts.isVariableStatement(statement)) {
    return statement.declarationList.flags & ts.NodeFlags.Const
      ? 'only `const`s of literals and `process.env` reads (and of functions) are supported yet: this value is computed by code nest-ultrafast does not run here'
      : '`let` and `var` are not supported yet';
  }
  if (ts.isTryStatement(statement) || (ts.isExpressionStatement(statement) && ts.isAwaitExpression(statement.expression))) {
    return 'top-level code is not supported as the bootstrap: the entry file should declare a bootstrap function and call it';
  }
  return null;
}

/** `unsupported statement in the entry file`, with what is known about why in the help. */
function reportEntryStatement(checker, bag, statement, where = '') {
  const reason = entryStatementReason(checker, statement);
  bag.at(statement, Code.BOOTSTRAP, `unsupported statement in the entry file${where}`, { help: reason ? `${reason}; ${CALL_HELP}` : CALL_HELP });
}

function firstCall(node) {
  let found = null;
  const visit = (n) => {
    if (found) return;
    if (ts.isCallExpression(n)) found = n;
    else ts.forEachChild(n, visit);
  };
  visit(node);
  return found;
}

function firstNew(node) {
  let found = null;
  const visit = (n) => {
    if (found) return;
    if (ts.isNewExpression(n)) found = n;
    else ts.forEachChild(n, visit);
  };
  visit(node);
  return found;
}

/**
 * The function an entry file's call invokes: a function declaration or a `const` of an
 * arrow or function expression with a block body, in the entry file or imported from
 * another file of the application, taking no parameters. Null after a diagnostic (or
 * when there is none).
 */
function bootstrapFunction(context, callee, bag) {
  const { checker } = context.project;
  const symbol = resolveSymbol(checker, callee);
  let fn = context.functions.get(symbol) ?? null;
  if (!fn) {
    const declaration = symbol?.declarations?.[0];
    if (!declaration) return null;
    if (declaration.getSourceFile().isDeclarationFile || isFromPackage(declaration)) {
      bag.at(callee, Code.BOOTSTRAP, `\`${callee.text}\` is not a function of this application`, { help: CALL_HELP });
      return null;
    }
    // Imported from another file of the application: that file's top level must be as
    // plain as the entry file's.
    const file = declaration.getSourceFile();
    for (const statement of file.statements) {
      if (ts.isImportDeclaration(statement) || ts.isImportEqualsDeclaration(statement) || ts.isExportDeclaration(statement)) continue;
      if ((ts.getModifiers(statement) ?? []).some((m) => m.kind === ts.SyntaxKind.DeclareKeyword)) continue;
      if (ts.isTypeAliasDeclaration(statement) || ts.isInterfaceDeclaration(statement) || ts.isClassDeclaration(statement)) continue;
      if (moduleLevel(context, statement)) continue;
      reportEntryStatement(checker, bag, statement, ' (the file that declares the bootstrap function)');
    }
    fn = context.functions.get(symbol) ?? null;
    if (!fn) return null;
  }
  if (fn.parameters.length > 0) {
    bag.at(fn.parameters[0], Code.BOOTSTRAP, 'the bootstrap function takes no parameters here', { help: CALL_HELP });
    return null;
  }
  if (fn.asteriskToken) {
    bag.at(fn, Code.BOOTSTRAP, 'the bootstrap function cannot be a generator', { help: CALL_HELP });
    return null;
  }
  return fn;
}

function readBootstrapBody(project, bootstrap, bag, context) {
  const { checker } = project;
  let appSymbol = null;
  let rootModule = null;
  let port = null;
  const globals = [];
  const statements = bootstrap.body.statements;
  let afterListen = [];
  let globalPrefix = null;
  // Where `NestFactory` is installed: the Nest core the application runs.
  let coreDir = null;
  // One list of signal names per `app.enableShutdownHooks()` call (empty: Nest's default).
  const shutdownHooks = [];
  // `NestFactory.create(M, { instrument })`: the package's instrument.
  let instrument = null;
  // `app.listen(port, host)`
  let host = null;
  // `NestFactory.create(M, { cors })` or `app.enableCors(options)`, and where it was set.
  let cors = null;
  // `NestFactory.create(M, { logger, bufferLogs })`
  let logger = null;
  let bufferLogs = false;
  let abortOnError = true;
  let forceCloseConnections = false;
  // The statements between `NestFactory.create()` and `app.listen()` that run code, and
  // the port and host computed by them.
  let code = null;
  const beforeListen = [];
  let hostValue = null;
  // Where diagnostics about the whole function go: its name, or the function itself.
  const named = bootstrap.name ?? (ts.isVariableDeclaration(bootstrap.parent) ? bootstrap.parent.name : bootstrap);

  for (const [index, statement] of statements.entries()) {
    const create = !appSymbol && nestFactoryCreate(checker, statement);
    if (create) {
      appSymbol = resolveSymbol(checker, create.name);
      code = new BootCode(context, appSymbol, bag, 'before');
      coreDir = create.coreDir;
      // The version policy for Nest itself, where the application starts it.
      const versionProblem = checkVersions(NEST_CORE, create.coreDir);
      if (versionProblem) bag.at(create.call, Code.PACKAGE, versionProblem, { help: NEST_HELP });
      const [moduleArg, optionsArg, ...extra] = create.call.arguments;
      if (!moduleArg || extra.length > 0) {
        bag.at(create.call, Code.BOOTSTRAP, extra.length > 0 && ts.isNewExpression(unwrap(optionsArg))
          ? 'an HTTP adapter (`NestFactory.create(AppModule, adapter, options)`) is not supported: nest-ultrafast reproduces Nest on Express, its default adapter'
          : '`NestFactory.create()` takes the root module and, optionally, options here', {
          help: OPTIONS_HELP,
        });
        continue;
      }
      if (optionsArg) {
        const options = readCreateOptions(project, optionsArg, bag);
        if (!options) continue;
        instrument = options.instrument;
        if (options.cors) cors = options.cors;
        logger = options.logger;
        bufferLogs = options.bufferLogs;
        abortOnError = options.abortOnError;
        forceCloseConnections = options.forceCloseConnections;
      }
      rootModule = classDeclarationOf(checker, moduleArg);
      if (!rootModule || isFromPackage(rootModule)) {
        bag.at(moduleArg, Code.BOOTSTRAP, 'the root module must be a class declared in this application');
        rootModule = null;
      }
      continue;
    }
    // `const port = process.env.PORT ?? 3000`: computed again where it is read.
    if (isPureConstStatement(context, statement)) {
      recordPure(context, statement);
      continue;
    }
    const listen = appSymbol && !port && appListen(checker, statement, appSymbol);
    if (listen) {
      port = readPort(context, listen, bag, code);
      if (port) {
        host = readHost(context, listen, bag, code);
        if (host?.kind === 'value') {
          hostValue = host.value;
          host = { kind: 'value' };
        }
      }
      // What follows `await app.listen()` runs once the server listens, with the
      // `const`s it reads (pure, so computing them there gives the same values).
      const esm = isEsmFile(project.program, bootstrap.getSourceFile());
      const tail = statements.slice(index + 1);
      if (code.reads(tail)) {
        // A `Logger`'s lines, or what `app.get()` returned: read as the bootstrap's own code.
        const after = new BootCode(context, appSymbol, bag, 'after');
        const out = [];
        for (const statement of tail) {
          const read = after.run(statement);
          if (read) out.push(...read);
        }
        afterListen = after.finish(out) ?? [];
      } else {
        const hoisted = hoistedConsts(context, tail, bag);
        if (hoisted) afterListen = compileBootstrapTail(project, [...hoisted, ...tail], appSymbol, bag, { esm }) ?? [];
      }
      break;
    }
    const call = appSymbol && !port && appCall(checker, statement, appSymbol);
    if (call?.name === 'setGlobalPrefix') {
      const read = readGlobalPrefix(checker, call.call, bag, coreDir);
      // Nest keeps the last prefix, and the last options given with one.
      if (read) globalPrefix = { prefix: read.prefix, exclude: read.exclude ?? globalPrefix?.exclude ?? [] };
      continue;
    }
    if (call?.name === 'enableCors') {
      const [options, ...rest] = call.call.arguments;
      if (rest.length > 0) {
        bag.at(rest[0], Code.BOOTSTRAP, '`app.enableCors()` takes one options object here', { help: CORS_HELP });
      } else if (cors) {
        // Each call mounts one more `cors` middleware; the first answers preflights.
        bag.at(statement, Code.BOOTSTRAP, 'CORS is enabled twice (`app.enableCors()` or the `cors` option of `NestFactory.create()`): only one is supported', { help: CORS_HELP });
      } else {
        cors = options ? readCorsOptions(project, options, bag) : corsDefaults();
      }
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
    // `const config = app.get(ConfigService)`, `logger.log(...)`, `app.useLogger(...)`, ...
    if (code?.accepts(statement)) {
      const read = code.run(statement);
      if (read) beforeListen.push(...read);
      continue;
    }
    const [at, message, help] = bodyStatementProblem(project, statement, appSymbol, context);
    bag.at(at, Code.BOOTSTRAP, message, { help });
  }

  if (!rootModule || !port) {
    if (!bag.hasErrors()) {
      bag.at(named, Code.BOOTSTRAP, 'bootstrap must create the app and call `app.listen()`', {
        help: UNSUPPORTED_HELP,
      });
    }
    return null;
  }
  // The declaration: the function's, or the `const` statement that holds it.
  const declared = ts.isVariableDeclaration(bootstrap.parent) ? bootstrap.parent.parent.parent : bootstrap;
  const before = code.finish(beforeListen);
  if (!before) return null;
  return {
    rootModule,
    port,
    source: bag.source(declared),
    globals,
    afterListen,
    globalPrefix,
    shutdownHooks,
    instrument,
    ...(host ? { host } : {}),
    ...(cors?.origin !== undefined ? { cors } : {}),
    ...(before.length > 0 ? { beforeListen: before } : {}),
    ...(hostValue ? { hostValue } : {}),
    ...(logger ? { logger } : {}),
    ...(bufferLogs ? { bufferLogs } : {}),
    ...(abortOnError ? {} : { abortOnError }),
    ...(forceCloseConnections ? { forceCloseConnections } : {}),
    appGets: context.appGets,
    releases: releasesOf(coreDir),
  };
}

/** A `const` statement whose every value is pure ([`isPure`]). */
function isPureConstStatement(context, statement) {
  if (!ts.isVariableStatement(statement) || !(statement.declarationList.flags & ts.NodeFlags.Const)) return false;
  return statement.declarationList.declarations.every(
    (declaration) => ts.isIdentifier(declaration.name) && declaration.initializer && isPure(context, declaration.initializer),
  );
}

/**
 * The statements of the pure `const`s (entry file and bootstrap) that `statements`
 * read, directly or through each other, in source order. Null after a diagnostic.
 */
function hoistedConsts(context, statements, bag) {
  const { checker } = context.project;
  const needed = new Set();
  const visit = (node) => {
    if (ts.isIdentifier(node)) {
      const found = context.pure.get(resolveSymbol(checker, node));
      if (found && !needed.has(found.statement)) {
        needed.add(found.statement);
        visit(found.declaration.initializer);
      }
    }
    ts.forEachChild(node, visit);
  };
  for (const statement of statements) visit(statement);
  const ordered = [...new Set([...context.pure.values()].map((p) => p.statement))].filter((s) => needed.has(s));
  const names = new Map();
  for (const statement of ordered) {
    for (const declaration of statement.declarationList.declarations) {
      const name = declaration.name.text;
      if (names.has(name)) {
        bag.at(declaration.name, Code.BOOTSTRAP, `\`${name}\` is declared in the entry file and in the bootstrap function: rename one of them`, { help: UNSUPPORTED_HELP });
        return null;
      }
      names.set(name, declaration);
    }
  }
  return ordered;
}

/**
 * What a `app.<method>(...)` call in the bootstrap does that nest-ultrafast does not
 * reproduce, by method.
 */
const APP_METHODS = {
  use: 'Express middleware (`app.use()`) runs code of npm packages or of the application that nest-ultrafast does not translate yet',
  set: 'Express settings (`app.set()`) are not reproduced yet',
  disable: 'Express settings (`app.disable()`) are not reproduced yet',
  enable: 'Express settings (`app.enable()`) are not reproduced yet',
  engine: "registering a view engine is not supported (`app.setViewEngine('hbs')` is)",
  setBaseViewsDir: 'a views directory is supported as a statement on the application',
  setViewEngine: 'a view engine is supported as a statement on the application',
  get: '`app.get(Token)` is supported as `const x = app.get(Token)` or `app.get(Token).method(...)` (of `ConfigService` or a class provider of the application), whose methods the bootstrap then calls',
  resolve: '`app.resolve()` of a provider in the bootstrap is not supported yet',
  select: '`app.select()` of a module in the bootstrap is not supported yet',
  useLogger: '`app.useLogger()` takes `false`, an array of log levels or a `Logger` of @nestjs/common (`new Logger(context)`) here',
  flushLogs: '`app.flushLogs()` is supported as a statement of its own',
  enableVersioning: 'API versioning (`app.enableVersioning()`) is not supported yet',
  useStaticAssets: '`app.useStaticAssets()` is not supported yet (`ServeStaticModule` of @nestjs/serve-static is)',
  useBodyParser: '`app.useBodyParser()` is not supported yet: the default JSON and urlencoded parsers always run',
  useGlobalFilters: 'global exception filters (`app.useGlobalFilters()`) are not supported yet',
  useWebSocketAdapter: 'WebSockets are not supported',
  connectMicroservice: 'microservices are not supported',
  startAllMicroservices: 'microservices are not supported',
  getHttpAdapter: 'the Express instance (`app.getHttpAdapter()`) is not exposed: nest-ultrafast reproduces what Nest does with it, not Express itself',
  getHttpServer: 'the HTTP server (`app.getHttpServer()`) is not exposed',
  useSecurityHeaders: '`app.useSecurityHeaders()` is not supported yet',
  register: '`app.register()` is a method of Fastify\'s application, and this one runs on Express',
  init: '`app.init()` before `app.listen()` is not supported yet',
  close: '`app.close()` in the bootstrap is not supported yet',
};

/**
 * Where and why a statement of the bootstrap function is not supported: the statement,
 * the message (`` `<its first line>` is not supported yet ``) and a help that says
 * what the statement does that nest-ultrafast does not reproduce, when that is known.
 */
function bodyStatementProblem(project, statement, appSymbol, context) {
  const { checker } = project;
  let reason = null;
  const visit = (node) => {
    if (reason) return;
    if (!appSymbol && ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)) {
      const receiver = unwrap(node.expression.expression);
      if ((ts.isIdentifier(receiver) && context.loggers.has(resolveSymbol(checker, receiver))) || isNestLogger(checker, receiver)) {
        reason = "a `Logger`'s line before `NestFactory.create()` is not supported yet: Nest's logger options and its buffer apply from `NestFactory.create()` on, and the binary sets them up first";
        return;
      }
    }
    if (
      appSymbol &&
      ts.isCallExpression(node) &&
      ts.isPropertyAccessExpression(node.expression) &&
      ts.isIdentifier(node.expression.expression) &&
      resolveSymbol(checker, node.expression.expression) === appSymbol
    ) {
      const name = node.expression.name.text;
      reason = APP_METHODS[name] ? `\`app.${name}()\`: ${APP_METHODS[name]}` : `\`app.${name}()\` is not supported yet`;
      return;
    }
    if (ts.isCallExpression(node) || ts.isNewExpression(node)) {
      const callee = ts.isPropertyAccessExpression(node.expression) ? node.expression.expression : node.expression;
      const swagger = ts.isIdentifier(callee) && packageExport(checker, callee, ['@nestjs/swagger']);
      if (swagger) {
        reason = `\`${swagger.name}\` of @nestjs/swagger is not supported here: nest-ultrafast computes what \`SwaggerModule.setup()\` serves when the application is built, from the bootstrap function's own calls after \`NestFactory.create()\``;
        return;
      }
      if (ts.isPropertyAccessExpression(node.expression) && isNodeProcess(checker, project.program, node.expression.expression)) {
        const name = node.expression.name.text;
        reason = ['on', 'once', 'addListener'].includes(name)
          ? `\`process.${name}(...)\` is not supported: the binary has no \`process\` events, so the handler would never run`
          : `\`process.${name}()\` is not supported yet`;
        return;
      }
      if (ts.isNewExpression(node) && isNestLogger(checker, node.expression)) {
        reason = LOGGER_HELP;
        return;
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(statement);
  return [statement, `\`${firstLine(statement)}\` is not supported yet`, reason ? `${reason}; ${UNSUPPORTED_HELP}` : UNSUPPORTED_HELP];
}

/**
 * The options of `NestFactory.create(M, options)`: `{ instrument }` (null without
 * one), or null after diagnostics. Every option is read: the `instrument` of a
 * supported package, or one of Nest's with its default value; anything else is
 * reported by name.
 */
function readCreateOptions(project, node, bag, { dynamicCors = false, context = false } = {}) {
  // `bodyParser` and `rawBody` are read where the bootstrap runs as application code,
  // whose runtime mounts the parsers (`dynamicCors`).
  const appOptions = {};
  const fail = (at, message) => {
    bag.at(at, Code.BOOTSTRAP, context ? message.replaceAll('`NestFactory.create()`', '`NestFactory.createApplicationContext()`') : message, { help: context ? CONTEXT_OPTIONS_HELP : OPTIONS_HELP });
    return null;
  };
  if (ts.isNewExpression(unwrap(node))) {
    return fail(node, 'an HTTP adapter (`NestFactory.create(AppModule, adapter)`) is not supported: nest-ultrafast reproduces Nest on Express, its default adapter');
  }
  const entries = objectEntries(project, node);
  if (entries instanceof Problem) return fail(entries.node, `the options of \`NestFactory.create()\` ${entries.message}`);
  let instrument = null;
  let cors = null;
  let logger = null;
  let bufferLogs = false;
  // Nest's `ExceptionsZone` around `create()` and the application's methods: exit with
  // status 1 (`true`, the default) or rethrow (`false`).
  let abortOnError = true;
  let forceCloseConnections = false;
  let corsNode = null;
  let ok = true;
  for (const { key, keyNode, node: valueNode } of entries) {
    if (context && (HTTP_OPTIONS.includes(key) || key === 'instrument')) {
      const message = key === 'instrument'
        ? "the `instrument` option of `NestFactory.createApplicationContext()` is not supported yet: nest-ultrafast reproduces @nestjs/observe's instrument for an HTTP application's requests"
        : `\`${key}\` is an option of the HTTP application \`NestFactory.create()\` makes: a standalone application context (\`NestFactory.createApplicationContext()\`) serves no requests`;
      bag.at(keyNode, Code.BOOTSTRAP, message, { help: CONTEXT_OPTIONS_HELP });
      ok = false;
      continue;
    }
    if (key === 'logger') {
      // `registerLoggerConfiguration()`: `Logger.overrideLogger(logger)` unless `true`.
      const value = unwrap(valueNode);
      if (value.kind === ts.SyntaxKind.FalseKeyword) logger = { kind: 'disabled' };
      else if (ts.isArrayLiteralExpression(value)) {
        const levels = logLevels(value, bag, OPTIONS_HELP);
        if (levels) logger = { kind: 'levels', levels };
        else ok = false;
      } else if (value.kind !== ts.SyntaxKind.TrueKeyword) {
        ok = fail(keyNode, "a logger object as the `logger` option of `NestFactory.create()` is not supported: Nest then writes its `InstanceLoader` lines through it, one per module in the order its injector settles each module's promises, which nest-ultrafast does not reproduce; the option takes an array of log levels, `true` or `false` written here, and the application's own logger is supported from `app.useLogger(app.get(AppLogger))` on, after `NestFactory.create()`") ?? false;
      }
    } else if (key === 'bufferLogs') {
      const value = literal(project, valueNode);
      if (value instanceof Problem || typeof value !== 'boolean') {
        ok = fail(valueNode, '`bufferLogs` of `NestFactory.create()` must be `true` or `false` here') ?? false;
      } else bufferLogs = value;
    } else if (key === 'forceCloseConnections') {
      // ExpressAdapter `trackOpenConnections()`: at `close()`, every open socket is
      // destroyed, busy or not, before `server.close()` (the same in every 12.x).
      const value = literal(project, valueNode);
      if (value instanceof Problem || typeof value !== 'boolean') {
        ok = fail(valueNode, '`forceCloseConnections` of `NestFactory.create()` must be `true` or `false` here') ?? false;
      } else forceCloseConnections = value;
    } else if (key === 'abortOnError') {
      const value = literal(project, valueNode);
      if (value instanceof Problem || typeof value !== 'boolean') {
        ok = fail(valueNode, '`abortOnError` of `NestFactory.create()` must be `true` or `false` here') ?? false;
      } else abortOnError = value;
    } else if (key === 'cors' && dynamicCors) {
      // Read where the code computes it; `applyOptions()` mounts it in `init()`.
      corsNode = valueNode;
    } else if (key === 'cors') {
      // `applyOptions()`: `enableCors()` for `true`, `enableCors(options)` for an object.
      const value = unwrap(valueNode);
      if (value.kind === ts.SyntaxKind.TrueKeyword) cors = corsDefaults();
      else if (ts.isObjectLiteralExpression(value)) ok = Boolean((cors = readCorsOptions(project, value, bag))) && ok;
      else if (value.kind !== ts.SyntaxKind.FalseKeyword) {
        ok = fail(valueNode, '`cors` of `NestFactory.create()` must be `true`, `false` or an options object written here') ?? false;
      }
    } else if (key === 'instrument') {
      const read = readPackageInstrument(project.checker, bag, valueNode);
      if (read === undefined) {
        ok = fail(valueNode, '`instrument` must be the `ObserveInstrument` that `createObserveModule()` of @nestjs/observe returns here') ?? false;
      } else if (read === null) {
        ok = false;
      } else {
        instrument = read;
      }
    } else if (dynamicCors && (key === 'bodyParser' || key === 'rawBody')) {
      const value = literal(project, valueNode);
      if (value instanceof Problem || typeof value !== 'boolean') {
        ok = fail(valueNode, `\`${key}\` of \`NestFactory.create()\` must be \`true\` or \`false\` here`) ?? false;
      } else appOptions[key] = value;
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
  return ok ? { instrument, cors, logger, bufferLogs, abortOnError, forceCloseConnections, corsNode, ...appOptions } : null;
}

const CORS_HELP =
  "`app.enableCors(options)` and the `cors` option of `NestFactory.create()` support the `cors` middleware's `origin` (a string, a boolean or an array of strings), `methods`, `allowedHeaders` (or `headers`) and `exposedHeaders` (a string or an array of strings), `credentials`, `maxAge`, `preflightContinue` and `optionsSuccessStatus`, each known when the application is built (literals and `const`s of them); a RegExp or function `origin` and an options function are not supported yet";

/** `cors()`: the middleware's defaults, in the LIR's shape. */
function corsDefaults() {
  return {
    origin: { kind: 'any' },
    methods: 'GET,HEAD,PUT,PATCH,POST,DELETE',
    allowedHeaders: null,
    exposedHeaders: '',
    credentials: false,
    maxAge: '',
    preflightContinue: false,
    optionsSuccessStatus: 204,
  };
}

/**
 * The options of the `cors` middleware (2.8), resolved as it reads them
 * (`Object.assign({}, defaults, options)`, then each `configure*()`): an empty string
 * is a header it does not send. Null after a diagnostic.
 */
function readCorsOptions(project, node, bag) {
  const fail = (at, message) => {
    bag.at(at, Code.BOOTSTRAP, message, { help: CORS_HELP });
    return null;
  };
  if (!ts.isObjectLiteralExpression(unwrap(node)) && (ts.isArrowFunction(unwrap(node)) || ts.isFunctionExpression(unwrap(node)))) {
    return fail(node, 'an options function of `app.enableCors()` is not supported yet');
  }
  const entries = objectEntries(project, node);
  if (entries instanceof Problem) return fail(entries.node, `the CORS options ${entries.message}`);
  const options = { ...corsDefaults() };
  const given = {};
  let ok = true;
  for (const { key, keyNode, node: valueNode } of entries) {
    const value = literal(project, valueNode);
    if (value instanceof Problem) {
      ok = fail(value.node, `\`${key}\` of the CORS options: ${value.message}${/regular expression|function/.test(value.message) ? ' yet' : ''}`) ?? false;
      continue;
    }
    if (!['origin', 'methods', 'allowedHeaders', 'headers', 'exposedHeaders', 'credentials', 'maxAge', 'preflightContinue', 'optionsSuccessStatus'].includes(key)) {
      ok = fail(keyNode, `\`${key}\` is not an option of the \`cors\` middleware that nest-ultrafast supports`) ?? false;
      continue;
    }
    given[key] = { value, node: valueNode };
  }
  if (!ok) return null;
  const strings = (value) => Array.isArray(value) && value.every((item) => typeof item === 'string');
  // `origin`: a falsy one leaves every request alone.
  if (Object.hasOwn(given, 'origin')) {
    const { value, node: at } = given.origin;
    if (!value) options.origin = null;
    else if (value === '*') options.origin = { kind: 'any' };
    else if (typeof value === 'string') options.origin = { kind: 'fixed', value };
    else if (value === true) options.origin = { kind: 'allowed', values: null };
    else if (strings(value)) options.origin = { kind: 'allowed', values: value };
    else return fail(at, '`origin` of the CORS options must be a string, a boolean or an array of strings here');
  }
  // `methods`: `methods.join(',')` for an array, the string otherwise.
  if (Object.hasOwn(given, 'methods')) {
    const { value, node: at } = given.methods;
    if (typeof value === 'string') options.methods = value;
    else if (strings(value)) options.methods = value.join(',');
    else return fail(at, '`methods` of the CORS options must be a string or an array of strings here');
  }
  // `allowedHeaders || headers`: falsy reflects the request's
  // `Access-Control-Request-Headers`; an array is joined (and may join to nothing).
  for (const key of ['allowedHeaders', 'headers']) {
    if (!Object.hasOwn(given, key)) continue;
    const { value, node: at } = given[key];
    if (value !== undefined && value !== null && value !== false && typeof value !== 'string' && !strings(value)) {
      return fail(at, `\`${key}\` of the CORS options must be a string or an array of strings here`);
    }
  }
  const allowed = given.allowedHeaders?.value || given.headers?.value;
  options.allowedHeaders = !allowed ? null : Array.isArray(allowed) ? allowed.join(',') : allowed;
  if (Object.hasOwn(given, 'exposedHeaders')) {
    const { value, node: at } = given.exposedHeaders;
    if (!value) options.exposedHeaders = '';
    else if (typeof value === 'string') options.exposedHeaders = value;
    else if (strings(value)) options.exposedHeaders = value.join(',');
    else return fail(at, '`exposedHeaders` of the CORS options must be a string or an array of strings here');
  }
  if (Object.hasOwn(given, 'credentials')) options.credentials = given.credentials.value === true;
  // `(typeof maxAge === 'number' || maxAge) && maxAge.toString()`
  if (Object.hasOwn(given, 'maxAge')) {
    const { value, node: at } = given.maxAge;
    if (typeof value === 'number' || typeof value === 'string') options.maxAge = String(value);
    else if (!value) options.maxAge = '';
    else return fail(at, '`maxAge` of the CORS options must be a number or a string here');
  }
  if (Object.hasOwn(given, 'preflightContinue')) options.preflightContinue = Boolean(given.preflightContinue.value);
  if (Object.hasOwn(given, 'optionsSuccessStatus')) {
    const { value, node: at } = given.optionsSuccessStatus;
    // Node refuses a status outside 100-999 (`res.statusCode = ...` throws).
    if (!Number.isInteger(value) || value < 100 || value > 999) {
      return fail(at, '`optionsSuccessStatus` of the CORS options must be an integer from 100 to 999 here');
    }
    options.optionsSuccessStatus = value;
  }
  return options;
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

/**
 * A string known when the application is built: a literal, or an expression of
 * literals and `const`s of them that JavaScript evaluates to a string (`` `v${N}` ``,
 * `N > 1 ? 'v2' : 'v1'`). Null otherwise.
 */
function constantString(checker, node) {
  const value = constantValue(checker, node, 0);
  return value !== null && typeof value.value === 'string' ? value.value : null;
}

/**
 * `{ value }` of an expression of literals, `const`s of such expressions, the
 * operators of `isPure` and `Number()`, `String()` and `parseInt()`, computed with
 * JavaScript's own operators; null when it reads anything else (`process.env`).
 */
function constantValue(checker, node, depth) {
  if (depth > 32) return null;
  const of = (child) => constantValue(checker, child, depth + 1);
  node = unwrap(node);
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return { value: node.text };
  if (ts.isNumericLiteral(node)) return { value: Number(node.text) };
  if (node.kind === ts.SyntaxKind.TrueKeyword) return { value: true };
  if (node.kind === ts.SyntaxKind.FalseKeyword) return { value: false };
  if (node.kind === ts.SyntaxKind.NullKeyword) return { value: null };
  if (ts.isTemplateExpression(node)) {
    let text = node.head.text;
    for (const span of node.templateSpans) {
      const part = of(span.expression);
      if (!part || typeof part.value === 'symbol') return null;
      text += `${part.value}${span.literal.text}`;
    }
    return { value: text };
  }
  if (ts.isIdentifier(node)) {
    const declaration = resolveSymbol(checker, node)?.declarations?.[0];
    if (!declaration || !ts.isVariableDeclaration(declaration) || !(declaration.parent.flags & ts.NodeFlags.Const)) return null;
    return declaration.initializer ? of(declaration.initializer) : null;
  }
  if (ts.isPrefixUnaryExpression(node)) {
    const operand = of(node.operand);
    if (!operand) return null;
    switch (node.operator) {
      case ts.SyntaxKind.ExclamationToken: return { value: !operand.value };
      case ts.SyntaxKind.MinusToken: return { value: -operand.value };
      case ts.SyntaxKind.PlusToken: return { value: +operand.value };
      default: return null;
    }
  }
  if (ts.isConditionalExpression(node)) {
    const test = of(node.condition);
    return test ? of(test.value ? node.whenTrue : node.whenFalse) : null;
  }
  if (ts.isBinaryExpression(node)) {
    const left = of(node.left);
    if (!left) return null;
    const kind = node.operatorToken.kind;
    // The short-circuit operators read the right side only when JavaScript would.
    if (kind === ts.SyntaxKind.AmpersandAmpersandToken) return left.value ? of(node.right) : left;
    if (kind === ts.SyntaxKind.BarBarToken) return left.value ? left : of(node.right);
    if (kind === ts.SyntaxKind.QuestionQuestionToken) return left.value === null ? of(node.right) : left;
    const right = of(node.right);
    if (!right) return null;
    const [a, b] = [left.value, right.value];
    const operators = {
      [ts.SyntaxKind.PlusToken]: () => a + b,
      [ts.SyntaxKind.MinusToken]: () => a - b,
      [ts.SyntaxKind.AsteriskToken]: () => a * b,
      [ts.SyntaxKind.SlashToken]: () => a / b,
      [ts.SyntaxKind.PercentToken]: () => a % b,
      [ts.SyntaxKind.LessThanToken]: () => a < b,
      [ts.SyntaxKind.LessThanEqualsToken]: () => a <= b,
      [ts.SyntaxKind.GreaterThanToken]: () => a > b,
      [ts.SyntaxKind.GreaterThanEqualsToken]: () => a >= b,
      [ts.SyntaxKind.EqualsEqualsEqualsToken]: () => a === b,
      [ts.SyntaxKind.ExclamationEqualsEqualsToken]: () => a !== b,
    };
    return operators[kind] ? { value: operators[kind]() } : null;
  }
  if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && !node.questionDotToken) {
    const [arg, radix, ...rest] = node.arguments;
    const fn = { Number, String, parseInt: (v) => (radix ? parseInt(v, 10) : parseInt(v)) }[node.expression.text];
    if (!fn || !arg || rest.length > 0 || (radix && (node.expression.text !== 'parseInt' || constantValue(checker, radix, depth + 1)?.value !== 10))) return null;
    const value = of(arg);
    return value ? { value: fn(value.value) } : null;
  }
  return null;
}

/**
 * `app.setGlobalPrefix(prefix, { exclude })`: `{ prefix, exclude }`, where `exclude` is
 * null when no options were given (Nest keeps the previous ones then). Each excluded
 * route is `{ path, method, tokens }`: the path as `mapToExcludeRoute` compiles it
 * (after `LegacyRouteConverter.tryConvert`), `method` the `RequestMethod` member name
 * (`ALL` for a string) and `tokens` its path-to-regexp tokens. `coreDir` is the installed
 * `@nestjs/core`, whose version decides how a path with a trailing slash is compiled.
 */
function readGlobalPrefix(checker, call, bag, coreDir) {
  const [prefixNode, optionsNode, ...rest] = call.arguments;
  const fail = (node, message, { fix = false } = {}) => {
    bag.at(node, Code.BOOTSTRAP, message, { help: PREFIX_HELP });
    if (fix) FIX_REFUSALS.add(bag.items.at(-1));
    return null;
  };
  if (!prefixNode || rest.length > 0) return fail(call, '`app.setGlobalPrefix()` takes a prefix and optional options');
  const prefix = constantString(checker, prefixNode);
  if (prefix === null) return fail(prefixNode, 'the global prefix must be known when the application is built here: a string, or an expression of literals and `const`s of them (not `process.env` or a value of `ConfigService`, read when the binary starts: the prefix is part of every route\'s path, which nest-ultrafast fixes when it builds)');
  // The prefix becomes part of every route's path: literal text and `:name` segments.
  const tokens = parsePathPattern(prefix);
  const plain = Array.isArray(tokens) && tokens.every((t) => t.kind === 'text' || (t.kind === 'param' && /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(t.name)));
  if (!plain || /:[^/]*:|[^/]:/.test(prefix)) {
    return fail(prefixNode, 'the global prefix may only have literal segments and whole-segment `:name` parameters here');
  }
  if (onFastify() && prefix.includes('//')) return fail(prefixNode, 'a global prefix with `//` is not supported on Fastify yet: find-my-way matches both slashes there');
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
      const route = excludedRoute(checker, element, fail, coreDir);
      if (!route) return null;
      exclude.push(route);
    }
  }
  return { prefix, exclude };
}

function excludedRoute(checker, element, fail, coreDir) {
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
  // Before 12.6.1 Nest compiled `addLeadingSlash(path)` as it is (FIXED_IN.excludeTrailingSlash).
  const fixed = FIXED_IN.excludeTrailingSlash;
  const older = mount !== routePath && installedBefore(coreDir, fixed.version);
  if (older) {
    const shape = converted === '' ? 'is empty' : 'ends with `/`';
    return fail(element, `the excluded path ${JSON.stringify(path)} ${shape}: ${fixed.specifier} ${older}, before ${fixed.version}, matches it as written, ${JSON.stringify(mount)}, and so excludes other routes from the prefix than ${fixed.version} and later, which match ${JSON.stringify(routePath)} and which nest-ultrafast reproduces: exclude ${JSON.stringify(routePath)}, or update ${fixed.specifier} to ${fixed.version} or later`, { fix: true });
  }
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

const LOG_LEVELS = ['verbose', 'debug', 'log', 'warn', 'error', 'fatal'];
const LOGGER_HELP =
  '`new Logger()` and `new Logger(context)` of @nestjs/common (the context a string known when the application is built: a literal or a `const`) are supported in the entry file and in the bootstrap, with its `log`, `error`, `warn`, `debug`, `verbose` and `fatal` lines (also the static `Logger.log(...)`) after `NestFactory.create()`, after `app.listen()` and in the `.catch()` handler; their arguments may be strings, numbers, booleans or `null` (not `undefined`, objects or errors)';
const CODE_HELP =
  'between `NestFactory.create()` and `app.listen()` (and after it) the bootstrap may declare `const x = app.get(Token)` of `ConfigService` or of a class provider and call its methods (`config.get(\'PORT\')`, `config.getOrThrow(\'app.port\', { infer: true })`), `const`s of such values, a `Logger`\'s lines, `console.log(...)`, `app.useLogger(...)` and `app.flushLogs()`; ' +
  LOGGER_HELP;
const CONSOLE = ['log', 'info', 'debug', 'error', 'warn'];
const OPERATORS = new Map([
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
const UNARY = new Map([
  [ts.SyntaxKind.ExclamationToken, '!'],
  [ts.SyntaxKind.MinusToken, '-'],
  [ts.SyntaxKind.PlusToken, '+'],
]);

/** `Logger` of @nestjs/common, by its identifier. */
function isNestLogger(checker, node) {
  node = unwrap(node);
  return ts.isIdentifier(node) && packageExport(checker, node, ['@nestjs/common'])?.name === 'Logger';
}

/** `new Logger(...)` of @nestjs/common: the expression, else null. */
function newLogger(checker, node) {
  node = unwrap(node);
  return ts.isNewExpression(node) && isNestLogger(checker, node.expression) ? node : null;
}

/** An array literal of log level names: the names, or null after a diagnostic. */
function logLevels(node, bag, help) {
  const levels = [];
  for (const element of unwrap(node).elements) {
    const value = unwrap(element);
    if (!(ts.isStringLiteral(value) || ts.isNoSubstitutionTemplateLiteral(value)) || !LOG_LEVELS.includes(value.text)) {
      bag.at(element, Code.BOOTSTRAP, `a log level must be one of ${LOG_LEVELS.map((l) => `'${l}'`).join(', ')}, written here`, { help });
      return null;
    }
    levels.push(value.text);
  }
  return levels;
}

/** What the bootstrap's own code cannot do, where. */
class BootError {
  constructor(node, message, help = CODE_HELP, code = Code.BOOTSTRAP) {
    this.node = node;
    this.message = message;
    this.help = help;
    this.code = code;
  }
}

/** A diagnostic already reported (by the handler compiler). */
const REPORTED = Symbol('reported');

/**
 * The bootstrap's own code, read into IR statements of one function: `before` (the
 * statements between `NestFactory.create()` and `app.listen()`, then the port and host
 * computed there), `after` (the statements after `app.listen()`) or `failure` (the
 * `console` and `Logger` lines of the `.catch()` handler). What it reads: `app.get(Token)` (a provider,
 * called by method), the `Logger`s of @nestjs/common (a `Logger` is its context: the
 * IR passes that), `const`s of values computed from them, `console.*` lines,
 * `app.useLogger()` and `app.flushLogs()`. The pure `const`s it reads (entry file and
 * bootstrap) are declared again at the start of the function, as after `app.listen()`.
 */
class BootCode {
  constructor(context, appSymbol, bag, mode) {
    this.context = context;
    this.project = context.project;
    this.checker = context.project.checker;
    this.appSymbol = appSymbol;
    this.bag = bag;
    this.mode = mode;
    /** symbol -> name: the `const`s this function declares. */
    this.locals = new Map();
    /** Nodes whose pure `const`s the function declares first. */
    this.pureRefs = [];
    /** `const`s computed before `app.listen()`, computed again after it. */
    this.prelude = [];
    /** The `.catch()` handler's error parameter. */
    this.errorSymbol = null;
  }

  /** The statement as IR statements, or null after a diagnostic. */
  run(statement) {
    try {
      return this.statement(statement);
    } catch (error) {
      if (error === REPORTED) return null;
      if (!(error instanceof BootError)) throw error;
      this.bag.at(error.node, error.code, error.message, { help: error.help });
      return null;
    }
  }

  /** `node` as a value of the port or the host, or null when it is not such code. */
  tryValue(node) {
    try {
      return this.expr(node);
    } catch (error) {
      if (error === REPORTED || error instanceof BootError) return null;
      throw error;
    }
  }

  /**
   * The function's statements: the pure `const`s read, the values computed again,
   * then `statements`. Null after a diagnostic.
   */
  finish(statements) {
    const hoisted = hoistedConsts(this.context, this.pureRefs, this.bag);
    if (!hoisted) return null;
    let head = [];
    if (hoisted.length > 0) {
      head = compileBootstrapTail(this.project, hoisted, this.appSymbol, this.bag);
      if (!head) return null;
    }
    const names = new Set();
    for (const statement of [...head, ...this.prelude, ...statements]) {
      if (statement.kind !== 'const') continue;
      if (names.has(statement.name)) {
        this.bag.at(this.anchor ?? this.project.entryFile, Code.BOOTSTRAP, `\`${statement.name}\` is declared twice in the code nest-ultrafast reads as one function (the entry file's and the bootstrap's \`const\`s): rename one of them`, { help: CODE_HELP });
        return null;
      }
      names.add(statement.name);
    }
    return [...head, ...this.prelude, ...statements];
  }

  symbolOf(node) {
    return resolveSymbol(this.checker, node);
  }

  isApp(node) {
    node = unwrap(node);
    return Boolean(this.appSymbol) && ts.isIdentifier(node) && this.symbolOf(node) === this.appSymbol;
  }

  /** `app.<name>(...)`: the call, else null. */
  appCall(node, name) {
    node = unwrap(node);
    if (!ts.isCallExpression(node) || !ts.isPropertyAccessExpression(node.expression)) return null;
    return this.isApp(node.expression.expression) && node.expression.name.text === name ? node : null;
  }

  /** Whether the code reads anything only this reader reads. */
  reads(nodes) {
    let found = false;
    const visit = (node) => {
      if (found) return;
      if (ts.isIdentifier(node) && !(ts.isPropertyAccessExpression(node.parent) && node.parent.name === node)) {
        const symbol = this.symbolOf(node);
        const { loggers, providerLocals, values } = this.context;
        if (loggers.has(symbol) || providerLocals.has(symbol) || values.has(symbol) || isNestLogger(this.checker, node)) found = true;
      }
      if (this.appCall(node, 'get') || this.appCall(node, 'useLogger') || this.appCall(node, 'flushLogs')) found = true;
      ts.forEachChild(node, visit);
    };
    for (const node of nodes) visit(node);
    return found;
  }

  /** A statement of the bootstrap between `NestFactory.create()` and `app.listen()` this reader takes. */
  accepts(statement) {
    if (ts.isVariableStatement(statement)) {
      return statement.declarationList.declarations.some((d) => d.initializer && (newLogger(this.checker, d.initializer) || this.reads([d.initializer])));
    }
    if (!ts.isExpressionStatement(statement)) return false;
    const expression = unwrap(statement.expression);
    if (!ts.isCallExpression(expression) || !ts.isPropertyAccessExpression(expression.expression)) return this.reads([statement]);
    const receiver = unwrap(expression.expression.expression);
    return this.reads([statement]) || (ts.isIdentifier(receiver) && receiver.text === 'console' && CONSOLE.includes(expression.expression.name.text));
  }

  statement(node) {
    this.anchor ??= node;
    if (ts.isEmptyStatement(node)) return [];
    if (ts.isVariableStatement(node)) {
      if (!(node.declarationList.flags & ts.NodeFlags.Const)) throw new BootError(node, '`let` and `var` are not supported in the bootstrap yet');
      const out = [];
      for (const declaration of node.declarationList.declarations) {
        if (!ts.isIdentifier(declaration.name) || !declaration.initializer) {
          throw new BootError(declaration, 'only `const name = value` is supported in the bootstrap here');
        }
        const symbol = this.symbolOf(declaration.name);
        const init = unwrap(declaration.initializer);
        const created = newLogger(this.checker, init);
        if (created) {
          this.loggerContext(created);
          this.context.loggers.set(symbol, created);
          continue;
        }
        const get = this.appCall(init, 'get');
        if (get) {
          if (this.mode !== 'before') throw new BootError(get, '`app.get()` after `app.listen()` is not supported yet: call it before', CODE_HELP);
          this.context.providerLocals.set(symbol, this.appGet(get));
          continue;
        }
        const name = declaration.name.text;
        if (!/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name)) throw new BootError(declaration.name, 'a `const` of the bootstrap must have an ASCII name here');
        const value = this.expr(init);
        this.locals.set(symbol, name);
        if (this.mode === 'before') this.context.values.set(symbol, { name, init, recomputable: this.recomputable(init) });
        out.push({ kind: 'const', name, value });
      }
      return out;
    }
    if (ts.isExpressionStatement(node)) {
      const expression = unwrap(node.expression);
      return [{ kind: 'expression', value: this.expr(expression, { statement: true }) }];
    }
    throw new BootError(node, `\`${firstLine(node)}\` is not supported in the bootstrap yet`);
  }

  /**
   * Whether a value computed before `app.listen()` can be computed again after it with
   * the same result and no other effect: it reads pure values, values of the same kind
   * and `ConfigService`'s `get`/`getOrThrow` (which read the configuration nest-ultrafast
   * loads once).
   */
  recomputable(node) {
    let ok = true;
    const visit = (n) => {
      if (!ok) return;
      if (ts.isCallExpression(n) && ts.isPropertyAccessExpression(n.expression)) {
        const index = this.providerOf(n.expression.expression);
        if (index !== null) {
          if (this.context.appGets[index].ir.token.kind !== 'package') ok = false;
          n.arguments.forEach(visit);
          return;
        }
      }
      if (ts.isIdentifier(n) && !(ts.isPropertyAccessExpression(n.parent) && n.parent.name === n)) {
        const value = this.context.values.get(this.symbolOf(n));
        if (value && !value.recomputable) ok = false;
      }
      ts.forEachChild(n, visit);
    };
    visit(node);
    return ok;
  }

  /** An expression of the bootstrap's code as IR. */
  expr(node, { statement = false } = {}) {
    node = unwrap(node);
    if (this.isPureValue(node)) return this.pure(node);
    if (ts.isIdentifier(node)) return this.identifier(node);
    if (ts.isTemplateExpression(node)) {
      return {
        kind: 'template',
        quasis: [node.head.text, ...node.templateSpans.map((span) => span.literal.text)],
        values: node.templateSpans.map((span) => this.expr(span.expression)),
      };
    }
    if (ts.isBinaryExpression(node)) {
      const operator = OPERATORS.get(node.operatorToken.kind);
      if (!operator) throw new BootError(node.operatorToken, `the \`${node.operatorToken.getText()}\` operator is not supported in the bootstrap yet`);
      const [kind, op] = operator;
      return { kind, op, left: this.expr(node.left), right: this.expr(node.right) };
    }
    if (ts.isPrefixUnaryExpression(node) && UNARY.has(node.operator)) {
      return { kind: 'unary', op: UNARY.get(node.operator), operand: this.expr(node.operand) };
    }
    if (ts.isConditionalExpression(node)) {
      return { kind: 'conditional', test: this.expr(node.condition), then: this.expr(node.whenTrue), otherwise: this.expr(node.whenFalse) };
    }
    if (ts.isPropertyAccessExpression(node) && !node.questionDotToken && ts.isIdentifier(node.name)) {
      const object = unwrap(node.expression);
      if (this.providerOf(object) !== null || this.loggerOf(object) || this.isApp(object)) {
        throw new BootError(node, `reading \`${firstLine(node)}\` is not supported in the bootstrap yet: only calls of its methods are`);
      }
      return { kind: 'member', object: this.expr(object), property: node.name.text };
    }
    if (ts.isAwaitExpression(node)) {
      if (this.mode === 'after' && this.appCall(node.expression, 'getUrl')?.arguments.length === 0) return { kind: 'appUrl' };
      throw new BootError(node, '`await` is supported in the bootstrap code nest-ultrafast reads only as `await app.getUrl()` after `app.listen()`');
    }
    if (ts.isCallExpression(node)) return this.call(node, statement);
    throw new BootError(node, `\`${firstLine(node)}\` is not supported in the bootstrap yet`);
  }

  /** A pure value (see `isPure`), or an object literal of them (`{ infer: true }`). */
  isPureValue(node) {
    if (ts.isObjectLiteralExpression(node)) {
      return node.properties.every((p) => ts.isPropertyAssignment(p) && (ts.isIdentifier(p.name) || ts.isStringLiteral(p.name)) && this.isPureValue(unwrap(p.initializer)));
    }
    if (ts.isIdentifier(node) && this.locals.has(this.symbolOf(node))) return false;
    return isPure(this.context, node);
  }

  /** A pure value, through the handler compiler; its `const`s are declared first. */
  pure(node) {
    const locals = [];
    const visit = (n) => {
      if (ts.isIdentifier(n) && !(ts.isPropertyAccessExpression(n.parent) && n.parent.name === n)) {
        const symbol = this.symbolOf(n);
        if (this.locals.has(symbol)) locals.push([symbol, this.locals.get(symbol)]);
        else if (this.context.pure.has(symbol)) {
          locals.push([symbol, this.context.pure.get(symbol).declaration.name.text]);
          this.pureRefs.push(n);
        }
      }
      ts.forEachChild(n, visit);
    };
    visit(node);
    const ir = compileExpression(this.project, node, this.bag, locals);
    if (!ir) throw REPORTED;
    return ir;
  }

  identifier(node) {
    const symbol = this.symbolOf(node);
    if (this.mode === 'failure' && symbol && symbol === this.errorSymbol) {
      throw new BootError(node, "the `.catch()` handler cannot read the error here: its message and stack are Node's or Nest's text, which the binary does not reproduce (it writes its own line about the failed start)", CATCH_HELP);
    }
    if (this.locals.has(symbol)) return { kind: 'local', name: this.locals.get(symbol) };
    const value = this.context.values.get(symbol);
    if (value && this.mode === 'after') {
      if (!value.recomputable) {
        throw new BootError(node, `\`${node.text}\` is computed before \`app.listen()\` by a provider's method; reading it after \`app.listen()\` is not supported yet`);
      }
      // Computed again here, after the values it reads.
      const ir = this.expr(value.init);
      this.locals.set(symbol, value.name);
      this.prelude.push({ kind: 'const', name: value.name, value: ir });
      return { kind: 'local', name: value.name };
    }
    if (this.context.providerLocals.has(symbol) || this.context.loggers.has(symbol)) {
      throw new BootError(node, `\`${node.text}\` can only be called here (\`${node.text}.method(...)\`)`);
    }
    throw new BootError(node, `\`${node.text}\` is not a value the bootstrap code nest-ultrafast reads can use here`);
  }

  /** The index in `appGets` of a receiver: a `const` of `app.get()`, or `app.get()` itself. */
  providerOf(node) {
    node = unwrap(node);
    if (ts.isIdentifier(node)) {
      const index = this.context.providerLocals.get(this.symbolOf(node));
      return index ?? null;
    }
    const get = this.appCall(node, 'get');
    if (get) {
      if (this.mode !== 'before') throw new BootError(get, '`app.get()` after `app.listen()` is not supported yet: call it before', CODE_HELP);
      return this.appGet(get);
    }
    return null;
  }

  /** A `Logger` receiver: `{ context }` (the IR of its context) of an instance, `'static'` for `Logger`. */
  loggerOf(node) {
    node = unwrap(node);
    if (isNestLogger(this.checker, node)) return 'static';
    const created = ts.isIdentifier(node) ? this.context.loggers.get(this.symbolOf(node)) : newLogger(this.checker, node);
    return created ? { created } : null;
  }

  /** The context of `new Logger(context)` as IR (`undefined` without one). */
  loggerContext(created) {
    const [context, options, ...rest] = created.arguments ?? [];
    if (options || rest.length > 0) {
      throw new BootError(options ?? rest[0], 'the options of `new Logger(context, options)` (`timestamp`) are not supported yet', LOGGER_HELP);
    }
    if (!context) return { kind: 'undefined' };
    if (!isPure(this.context, unwrap(context))) {
      throw new BootError(context, 'the context of `new Logger(context)` must be known when the application is built here: a string, or an expression of literals and `const`s', LOGGER_HELP);
    }
    return this.pure(unwrap(context));
  }

  call(node, statement) {
    if (node.questionDotToken) throw new BootError(node, 'optional calls are not supported in the bootstrap');
    for (const arg of node.arguments) {
      if (ts.isSpreadElement(arg)) throw new BootError(arg, 'spread arguments are not supported in the bootstrap yet');
    }
    const callee = unwrap(node.expression);
    if (ts.isPropertyAccessExpression(callee) && !callee.questionDotToken) {
      const method = callee.name.text;
      const receiver = unwrap(callee.expression);
      const provider = this.providerOf(receiver);
      if (provider !== null) return this.providerCall(node, provider, method);
      const logger = this.loggerOf(receiver);
      if (logger) return this.logCall(node, logger, method, statement);
      if (ts.isIdentifier(receiver) && receiver.text === 'console' && isNodeConsole(this.checker, this.project.program, receiver)) {
        if (!CONSOLE.includes(method)) throw new BootError(callee, `\`console.${method}()\` is not supported yet`);
        return { kind: 'call', callee: `console.${method}`, args: node.arguments.map((arg) => this.expr(arg)) };
      }
      if (this.isApp(receiver)) {
        if (!statement) throw new BootError(node, `\`app.${method}()\` is supported as a statement of its own here`);
        if (method === 'useLogger') return this.useLogger(node);
        if (method === 'flushLogs' && node.arguments.length === 0) return { kind: 'flushLogs' };
        const why = APP_METHODS[method];
        throw new BootError(node, why ? `\`app.${method}()\` here: ${why}` : `\`app.${method}()\` is not supported here yet`);
      }
    }
    if (ts.isIdentifier(callee) && ['Number', 'String', 'parseInt'].includes(callee.text) && isDefaultLibrary(this.project.program, this.symbolOf(callee))) {
      const [value, radix, ...rest] = node.arguments;
      if (!value || rest.length > 0 || (radix && (callee.text !== 'parseInt' || !ts.isNumericLiteral(unwrap(radix)) || Number(unwrap(radix).text) !== 10))) {
        throw new BootError(node, `\`${callee.text}()\` takes one value here (and \`parseInt()\` the radix 10)`);
      }
      return { kind: 'call', callee: callee.text, args: node.arguments.map((arg) => this.expr(arg)) };
    }
    throw new BootError(node, `calling \`${firstLine(callee)}\` is not supported in the bootstrap yet`);
  }

  /** `app.get(Token)`: its index in `appGets`. */
  appGet(call) {
    const [tokenNode, ...rest] = call.arguments;
    if (!tokenNode || rest.length > 0) {
      throw new BootError(rest[0] ?? call, '`app.get()` takes exactly a token here (no options such as `{ strict: true }`)');
    }
    let token = unwrap(tokenNode);
    // `app.get(ConfigService<AllConfigType>)`
    if (ts.isExpressionWithTypeArguments(token)) token = unwrap(token.expression);
    const name = firstLine(token);
    if (isNestLogger(this.checker, token)) {
      throw new BootError(call, 'Nest could not find Logger element (this provider does not exist in the current context): `app.get(Logger)` throws in Nest unless a module provides `Logger` of @nestjs/common, which nest-ultrafast does not support yet; `new Logger(context)` is supported', LOGGER_HELP);
    }
    const packaged = readPackageToken(this.checker, this.bag, token);
    if (packaged === null) throw REPORTED;
    const source = this.bag.source(call);
    if (packaged) {
      const methods = packageTypeMethods(this.checker, token)?.methods ?? [];
      return this.context.appGets.push({ ir: { token: packaged, name, source }, declaration: null, methods }) - 1;
    }
    const declaration = classDeclarationOf(this.checker, token);
    if (!declaration || !declaration.name) {
      throw new BootError(tokenNode, '`app.get()` takes a class here: `ConfigService`, or a class provider of the application');
    }
    if (isFromPackage(declaration)) {
      throw new BootError(tokenNode, `\`app.get(${name})\`: \`${name}\` is a class of a package nest-ultrafast does not support in \`app.get()\` (it supports \`ConfigService\` of @nestjs/config)`);
    }
    return this.context.appGets.push({ ir: { token: { kind: 'class', id: null, name: declaration.name.text }, name, source }, declaration, call, methods: null }) - 1;
  }

  /** `provider.method(args)`, by name. */
  providerCall(node, index, method) {
    const get = this.context.appGets[index];
    if (get.methods) {
      if (!get.methods.includes(method)) {
        throw new BootError(node.expression, `\`${method}()\` of \`${get.ir.token.name}\` is not supported yet`, `nest-ultrafast supports ${get.methods.map((m) => `\`${m}()\``).join(', ')} of \`${get.ir.token.name}\``, Code.PACKAGE);
      }
    } else {
      const declared = findMethod(get.declaration, method);
      if (!declared) throw new BootError(node.expression, `\`${method}\` is not a method of \`${get.ir.token.name}\` that the bootstrap can call here`);
      const type = this.checker.getTypeAtLocation(node);
      if (isAsync(declared) || ['Promise', 'PromiseLike', 'Observable'].includes(type.getSymbol()?.name)) {
        throw new BootError(node, `\`${get.ir.token.name}.${method}()\` returns a promise or an Observable: awaiting a provider's method in the bootstrap is not supported yet`);
      }
    }
    return {
      kind: 'methodCall',
      receiver: { kind: 'provider', index },
      class: null,
      method,
      args: node.arguments.map((arg) => this.expr(arg)),
    };
  }

  /** A line of `Logger`: `logger.log(...)`, `Logger.warn(...)`, `Logger.flush()`. */
  logCall(node, logger, method, statement) {
    if (this.mode === 'before' && !this.appSymbol) throw new BootError(node, "a `Logger`'s line before `NestFactory.create()` is not supported yet", LOGGER_HELP);
    if (logger === 'static' && method === 'flush' && node.arguments.length === 0) return { kind: 'flushLogs' };
    if (!LOG_LEVELS.includes(method)) {
      throw new BootError(node.expression, `\`${firstLine(node.expression)}()\` of \`Logger\` is not supported yet`, LOGGER_HELP);
    }
    if (!statement) throw new BootError(node, "a `Logger`'s line is supported as a statement of its own here", LOGGER_HELP);
    for (const arg of node.arguments) {
      const type = this.checker.getTypeAtLocation(arg);
      const primitive = (t) => (t.flags & (ts.TypeFlags.StringLike | ts.TypeFlags.NumberLike | ts.TypeFlags.BooleanLike | ts.TypeFlags.Undefined | ts.TypeFlags.Null | ts.TypeFlags.Any | ts.TypeFlags.Unknown)) !== 0;
      if (!(type.isUnion() ? type.types.every(primitive) : primitive(type))) {
        throw new BootError(arg, "printing an object or an error with Nest's logger is not supported yet: `ConsoleLogger` prints it as JSON or with its stack", LOGGER_HELP);
      }
    }
    const args = node.arguments.map((arg) => this.expr(arg));
    if (logger === 'static') return { kind: 'log', level: method, args };
    return { kind: 'log', level: method, logger: this.loggerContext(logger.created), args };
  }

  /** `app.useLogger(false | levels | new Logger(context) | logger)` */
  useLogger(node) {
    const [arg, ...rest] = node.arguments;
    const help = '`app.useLogger()` takes `false`, an array of log levels or a `Logger` of @nestjs/common (`new Logger(context)`, or a `const` of one) here; a logger of the application or of another package runs code nest-ultrafast does not translate yet, and the binary writes Nest\'s own lines in its own form (docs/diagnostics.md#known-differences)';
    if (!arg || rest.length > 0) throw new BootError(node, '`app.useLogger()` takes one logger here', help);
    const value = unwrap(arg);
    if (value.kind === ts.SyntaxKind.FalseKeyword) return { kind: 'useLogger', setting: { kind: 'disabled' } };
    if (ts.isArrayLiteralExpression(value)) {
      const levels = logLevels(value, this.bag, help);
      if (!levels) throw REPORTED;
      return { kind: 'useLogger', setting: { kind: 'levels', levels } };
    }
    const logger = this.loggerOf(value);
    if (logger && logger !== 'static') {
      return { kind: 'useLogger', setting: { kind: 'logger' }, context: this.loggerContext(logger.created) };
    }
    const get = this.appCall(value, 'get');
    if (get) this.appGet(get);
    throw new BootError(arg, '`app.useLogger()` is supported with `false`, an array of log levels or a `Logger` of @nestjs/common here', help);
  }
}


const ENTRY_HELP =
  "the entry file runs as code: declarations (functions, `const`s, classes), statements such as `dotenv`-free setup calls and `if (require.main === module) { ... }`, and one call of the bootstrap function (`bootstrap();`, `void bootstrap();`, `await bootstrap();`, `bootstrap().then(() => { ... })` or `.catch(handler)`), with nothing after it: Node runs what follows while the bootstrap waits";
const AFTER_CALL = 'a statement after the call of the bootstrap function is not supported: Node runs it while the bootstrap waits, at its first `await`';
/** The same for the entry file's statement `invoked`: Node waits at a top-level `await`. */
const afterCall = (invoked) => (ts.isExpressionStatement(invoked) && ts.isAwaitExpression(invoked.expression) ? 'a statement after the awaited call of the bootstrap function is not supported yet' : AFTER_CALL);
const APP_HELP =
  'the application `NestFactory.create()` returns is a value: functions may take it and return it, and its methods `useGlobalPipes/Guards/Interceptors(new X())`, `enableCors(options)` (options computed at startup too), `setGlobalPrefix(prefix)` (known when the application is built), `enableShutdownHooks(signals)`, `get(Token)`, `useLogger(...)`, `flushLogs()`, `listen(port, host, callback)` and `getUrl()` run where the code calls them';
const CONTEXT_HELP =
  'the standalone application context `NestFactory.createApplicationContext()` returns is a value: functions may take it and return it, and its methods `get(Token)` (a class provider, `ConfigService`, or a string token\'s `useValue`/`useFactory`; also with `{ strict: true }`), `select(Module)` (a module class, or the `const` holding a dynamic module the modules import) and `get()`/`select()` on what it returns, `await app.resolve(Token)`, `await app.init()`, `await app.close()` or `return app.close()`, `useLogger(...)` and `flushLogs()` run where the code calls them';
const USE_HELP =
  '`app.use([path, ]middleware)` mounts one middleware here: a function of the application (`(req, res, next) => { ... }`, or one declared at the top level of a file), `helmet(options)` (options known when the application is built), `cookieParser(secret)`, or a body parser of express or body-parser (`json(options)`, `urlencoded`, `text`, `raw`); the path is a plain path or a list of them';
/** Middleware of npm packages that stays refused, and why. */
const PACKAGE_MIDDLEWARE = {
  compression: "compression's gzip/deflate/br bytes come from Node's zlib, which a binary does not reproduce byte for byte",
  'express-rate-limit': "express-rate-limit keeps per-client counters and writes its `RateLimit-*` headers, which nest-ultrafast does not reproduce yet",
  morgan: "morgan writes its own access-log lines, which nest-ultrafast does not reproduce yet",
  'pino-http': "pino-http writes pino's JSON log lines (time, pid, hostname), which nest-ultrafast does not reproduce yet",
  'nestjs-pino': "nestjs-pino writes pino's JSON log lines (time, pid, hostname), which nest-ultrafast does not reproduce yet",
};
/** helmet: the majors whose middleware the build runs to get its headers. */
const HELMET = { specifier: 'helmet', versions: ['>=8.0.0 <9.0.0'] };
/** cookie-parser and what it runs, which the runtime ports. */
const COOKIE_PARSER = {
  specifier: 'cookie-parser',
  versions: ['>=1.4.7 <2.0.0'],
  runtime: [
    ['cookie', '>=0.7.2 <0.8.0', 'cookie-parser'],
    ['cookie-signature', '>=1.0.6 <1.1.0', 'cookie-parser'],
  ],
};

/** Why a method of the application is not supported, for the slices of M15 that add them. */
const LATER = {
  getHttpAdapter: 'the HTTP adapter is supported as `app.getHttpAdapter().getInstance()`, the Express instance, for its settings (`set`, `enable`, `disable`); nest-ultrafast reproduces what Nest does with it, not the adapter itself',
  getHttpServer: 'the HTTP server (`app.getHttpServer()`) is not exposed',
};

/**
 * The bootstrap as application code (M15): the entry file's statements become one
 * async function, and `NestFactory.create()` and the methods of the application, in
 * whatever function they are, are runtime operations (`setBoot`). Null after
 * diagnostics.
 */
function readBootstrapCode(project, bag) {
  const { checker, entryFile, program } = project;
  const context = { project, pure: new Map(), functions: new Map(), loggers: new Map(), appGets: [], providerLocals: new Map(), values: new Map() };
  const state = {
    createNode: null,
    rootModule: null,
    instrument: null,
    logger: null,
    bufferLogs: false,
    abortOnError: true,
    forceCloseConnections: false,
    globals: [],
    sites: [],
    siteOf: new Map(),
    globalPrefix: null,
    // The installed `@nestjs/core`, from `NestFactory.create()`.
    coreDir: null,
    shutdownHooks: [],
    appGets: context.appGets,
    getOf: new Map(),
    rawBody: false,
    bodyParser: true,
    staticAssets: [],
    staticOf: new Map(),
    // `app.setBaseViewsDir()` (the directories of each call, as the build finds them) and
    // `app.setViewEngine()` (packages/hbs.mjs `checkViews`).
    views: { dirs: [], engine: false },
    expressChecked: new Set(),
    appLogger: null,
    // The calls whose refusal at startup stands for a throw a `try` could catch
    // (`checkCaughtRefusals`).
    throwing: [],
    // `app.setGlobalPrefix()` calls: their site indices and the call nodes, in source order.
    prefixSites: [],
    // `SwaggerModule` calls (`swaggerReader`).
    swagger: { configs: [], configOf: new Map(), documents: [], documentOf: new Map(), setups: [], setupOf: new Map() },
    // `NestFactory.createApplicationContext()` (M19): a standalone application context.
    context: false,
    // `new FastifyAdapter()` (M23): the IR's `fastify`.
    fastify: null,
    // Its static mounts and its view engine (packages/fastify-plugins.mjs).
    fastifyMounts: [],
    // `app.useWebSocketAdapter(new WsAdapter(app))` (M24): `{ node, io, dir }`.
    webSocketAdapter: null,
    usesWebSocketAdapter: false,
    fastifyViews: null,
    fastifyViewsNode: null,
    // Its `app.select(module)` calls: `{ node, key, name, ir }`, `ir` the boot call the
    // module graph completes (`resolveContext`).
    selects: [],
    selectOf: new Map(),
    // Calls only a standalone application context has (`select`, `close`, ...), and
    // calls it does not support (`enableShutdownHooks()`): checked once the code is read.
    contextCalls: [],
    httpCalls: [],
  };
  setBoot(bootRegistry(project, bag, state));
  const statements = [];
  const invocations = new Map();
  let startFailure = null;
  let executable = false;
  // A top-level `const` with an `await` was read: from there on, the `const`s that compute
  // something are the entry function's, in order with its statements.
  let awaited = false;
  let invoked = null;
  const reportedBefore = bag.items.length;
  const fail = (node, message, help = ENTRY_HELP) => bag.at(node, Code.BOOTSTRAP, message, { help });
  for (const statement of entryFile.statements) {
    if (ts.isImportDeclaration(statement) || ts.isImportEqualsDeclaration(statement) || ts.isExportDeclaration(statement)) continue;
    if ((ts.getModifiers(statement) ?? []).some((m) => m.kind === ts.SyntaxKind.DeclareKeyword)) continue;
    if (ts.isTypeAliasDeclaration(statement) || ts.isInterfaceDeclaration(statement) || ts.isFunctionDeclaration(statement)) continue;
    if (ts.isClassDeclaration(statement)) {
      if ((ts.getDecorators(statement) ?? []).length > 0) fail(statement, 'a decorated class in the entry file is not supported yet');
      continue;
    }
    if (ts.isVariableStatement(statement)) {
      if (!(statement.declarationList.flags & ts.NodeFlags.Const)) {
        fail(statement, 'a top-level `let` or `var` in the entry file is not supported yet');
        continue;
      }
      const values = statement.declarationList.declarations.filter((d) => {
        const init = d.initializer && unwrap(d.initializer);
        return !(init && (ts.isArrowFunction(init) || ts.isFunctionExpression(init)));
      });
      // `const app = await NestFactory.create(...)`: a statement of the entry function, and
      // so is each `const` after it whose value its place could change.
      awaited ||= values.some((d) => (d.initializer && awaitIn(d.initializer)) || awaitIn(d.name));
      const impure = values.some((d) => {
        // A `Logger` is its context, wherever it is made.
        const logger = awaited && d.initializer && newLogger(checker, unwrap(d.initializer));
        return logger ? !(logger.arguments ?? []).every((arg) => isPure(context, arg)) : !d.initializer || !isPure(context, d.initializer);
      });
      if (awaited && impure) {
        if (invoked) {
          fail(statement, afterCall(invoked));
          continue;
        }
        statements.push(statement);
        executable = true;
        continue;
      }
      // Module-level values: computed as the files load, before the entry file's
      // statements; a value computed after one of them would see what it did.
      if (executable && impure) {
        fail(statement, 'a module-level `const` of the entry file computed after other top-level code is not supported yet: nest-ultrafast computes module-level values before the entry file\'s statements run');
      }
      continue;
    }
    if (invoked) {
      fail(statement, afterCall(invoked));
      continue;
    }
    const found = entryInvocations(project, statement, bag, context);
    if (found === null) continue;
    // `if (c) bootstrap(); else bootstrap().catch(h)`: the binary has one handler for
    // the failed start, so every call must have the same one, or none.
    const handlers = new Set(found.map((invocation) => invocation.handler ?? null));
    if (handlers.size > 1) {
      fail(statement, 'calls of the bootstrap function with different `.catch()` handlers (or one without) are not supported yet: nest-ultrafast runs one handler for a failed start, whichever call failed');
    }
    for (const invocation of found) {
      invocations.set(invocation.statement, invocation);
      if (invocation.handler) startFailure = readCatchHandler(context, invocation.handler, bag) ?? startFailure;
    }
    if (found.length > 0) invoked = statement;
    statements.push(statement);
    executable = true;
  }
  // Without a call of a bootstrap function, the entry file's statements are the bootstrap.
  project.entryStatements = new Set(statements);
  const entry = compileEntry(project, entryFile, statements, bag, { invocations });
  // `bootstrap()` and what it calls: their `NestFactory.create()` and `app` calls.
  compileHelpersNow(project, bag);
  checkCaughtRefusals(project, bag, state.throwing.filter((site) => !site.zoned || !state.abortOnError), compiledHelpers());
  // Calls on a value typed `INestApplicationContext`, which only one kind of application
  // supports, now that the code shows which one it makes.
  if (state.rootModule) {
    for (const { node, method } of state.context ? state.httpCalls : state.contextCalls) {
      const message = state.context
        ? `\`app.${method}()\` on a standalone application context is not supported yet: ${method === 'enableShutdownHooks' ? 'the binary listens for shutdown signals while an HTTP application serves' : 'nest-ultrafast reproduces it for an HTTP application'}`
        : `\`${method}()\` on Nest's HTTP application is not supported yet: nest-ultrafast reproduces it for a standalone application context (\`NestFactory.createApplicationContext()\`)`;
      bag.at(node, Code.BOOTSTRAP, message, { help: state.context ? CONTEXT_HELP : APP_HELP });
    }
  }
  // With the root module known, the modules are read even after diagnostics here, so
  // that theirs are reported too (no IR is written then).
  if (!state.rootModule) {
    // A refused `NestFactory.create()` has its own diagnostic.
    if (state.createNode) return null;
    const made = applicationCall(project);
    if (!made) fail(invoked ?? entryFile, 'the bootstrap code never calls `NestFactory.create()`', APP_HELP);
    else if (!reportedInStatement(bag, made, reportedBefore)) {
      fail(made, `this \`NestFactory.${made.expression.name.text}()\` is not in the bootstrap nest-ultrafast reads: the entry file's top-level statements and the functions of the application they call`, APP_HELP);
    }
    return null;
  }
  return {
    rootModule: state.rootModule,
    port: { kind: 'fixed', value: 0 },
    source: bag.source(invoked ?? statements[0] ?? entryFile),
    globals: state.globals,
    afterListen: [],
    globalPrefix: state.globalPrefix,
    shutdownHooks: state.shutdownHooks,
    instrument: state.instrument,
    ...(state.logger ? { logger: state.logger } : {}),
    ...(state.bufferLogs ? { bufferLogs: true } : {}),
    ...(state.abortOnError ? {} : { abortOnError: false }),
    ...(state.forceCloseConnections ? { forceCloseConnections: true } : {}),
    ...(startFailure ? { startFailure: { status: startFailure.status } } : {}),
    ...(startFailure?.handler.length > 0 ? { failureHandler: startFailure.handler } : {}),
    appGets: state.appGets,
    entry: entry?.id ?? '#entry',
    sites: state.sites,
    rawBody: state.rawBody,
    bodyParser: state.bodyParser,
    staticAssets: state.staticAssets,
    views: onFastify() ? state.fastifyViews : state.views,
    ...(serveFiles(state) ? { serveFiles: true } : {}),
    releases: releasesOf(state.coreDir, state.fastifyViews?.handlebarsDir),
    ...(state.context ? { context: true, selects: state.selects } : {}),
    ...(state.fastify ? { fastify: state.fastify } : {}),
    webSocketAdapter: state.webSocketAdapter,
    usesWebSocketAdapter: state.usesWebSocketAdapter,
    coreDir: state.coreDir,
    ...(state.appLogger ? { appLogger: state.appLogger } : {}),
    ...(state.swagger.setups.length > 0 || state.swagger.documents.length > 0 ? { swagger: swaggerRequest(project, bag, state) } : {}),
  };
}

/** The first `NestFactory.create()` or `createApplicationContext()` in the files Node loads, or null. */
function applicationCall(project) {
  const { checker, program } = project;
  const find = (node) => {
    if (
      ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && ['create', 'createApplicationContext'].includes(node.expression.name.text) &&
      packageExport(checker, unwrap(node.expression.expression), ['@nestjs/core'])?.name === 'NestFactory'
    ) return node;
    return ts.forEachChild(node, find) ?? null;
  };
  for (const file of program.getSourceFiles()) {
    if (file.isDeclarationFile || !project.loads?.bodyStart.has(file)) continue;
    const found = find(file);
    if (found) return found;
  }
  return null;
}

/** Whether a diagnostic of `bag` from index `from` on is in the top-level statement that holds `node`. */
function reportedInStatement(bag, node, from) {
  const file = node.getSourceFile();
  const statement = ts.findAncestor(node, (n) => n.parent === file);
  const start = file.getLineAndCharacterOfPosition(statement.getStart(file)).line + 1;
  const end = file.getLineAndCharacterOfPosition(statement.getEnd()).line + 1;
  return bag.items.slice(from).some((d) => d.file === bag.relative(file.fileName) && d.line >= start && d.line <= end);
}

/**
 * Whether the application's static mounts (`app.useStaticAssets()`, and the one of each
 * `SwaggerModule.setup()`) go through `serveFiles()`: `@nestjs/platform-express` 12.7.0
 * or later, loaded from `@nestjs/core` as Nest loads it (versions.mjs `MODELLED_IN`).
 */
function serveFiles(state) {
  if (state.staticAssets.length === 0 && state.swagger.setups.length === 0) return false;
  const { specifier, version } = MODELLED_IN.serveFiles;
  const dir = state.coreDir && resolvePackageDir(state.coreDir, specifier);
  return !installedBefore(dir, version);
}

/**
 * The calls of the bootstrap function in a statement of the entry file (`bootstrap();`
 * or inside `if (require.main === module) { ... }`): `[{ statement, call, then, handler }]`,
 * where `call` is the call of an async function of the application. Each must be the
 * last statement of its block. Null after a diagnostic.
 */
function entryInvocations(project, statement, bag, context) {
  const { checker } = project;
  const found = [];
  let ok = true;
  const visitBlock = (list) => {
    list.forEach((child, index) => {
      const before = found.length;
      visit(child);
      if (found.length > before && index < list.length - 1) {
        bag.at(list[index + 1], Code.BOOTSTRAP, AFTER_CALL, { help: ENTRY_HELP });
        ok = false;
      }
    });
  };
  const visit = (node) => {
    if (ts.isBlock(node)) return visitBlock(node.statements);
    if (ts.isIfStatement(node)) {
      visit(node.thenStatement);
      if (node.elseStatement) visit(node.elseStatement);
      return;
    }
    if (!ts.isExpressionStatement(node)) return;
    const invocation = invocationOf(checker, node.expression);
    if (!invocation) return;
    if (invocation.problem) {
      bag.at(invocation.at, Code.BOOTSTRAP, invocation.problem, { help: ENTRY_HELP });
      ok = false;
      // Still read the function it calls, for its own diagnostics.
      if (invocation.call) found.push({ statement: node, call: invocation.call, then: null, handler: null });
      return;
    }
    found.push({ statement: node, ...invocation });
  };
  visit(statement);
  void context;
  void ok;
  return found;
}

/**
 * `f(...)`, `void f(...)`, `await f(...)`, `f(...).then(() => { ... })`,
 * `f(...).catch(handler)` and `f(...).then(...).catch(handler)` where `f(...)` returns a
 * promise: `{ call, then, handler }` (`then`: the handler's statements), `{ problem, at }`
 * for another chain, null for no such call.
 */
function invocationOf(checker, expression) {
  let node = unwrap(ts.isVoidExpression(expression) || ts.isAwaitExpression(expression) ? expression.expression : expression);
  const chain = [];
  while (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && ['then', 'catch', 'finally'].includes(node.expression.name.text)) {
    chain.unshift({ name: node.expression.name.text, args: node.arguments, at: node.expression.name });
    node = unwrap(node.expression.expression);
  }
  if (!ts.isCallExpression(node) || !isPromiseLike(checker, node)) return null;
  const callee = unwrap(node.expression);
  if (!ts.isIdentifier(callee)) return chain.length > 0 ? { problem: 'only a call of a function of this application can be the bootstrap here', at: node, call: null } : null;
  let then = null;
  let handler = null;
  for (const [index, link] of chain.entries()) {
    const fn = link.args.length === 1 ? unwrap(link.args[0]) : null;
    if (link.name === 'catch' && index === chain.length - 1 && fn) {
      handler = link.args[0];
    } else if (link.name === 'then' && index === 0 && fn && (ts.isArrowFunction(fn) || ts.isFunctionExpression(fn)) && fn.parameters.length === 0 && !fn.asteriskToken) {
      then = ts.isBlock(fn.body) ? [...fn.body.statements] : [ts.factory.createExpressionStatement(fn.body)];
      if (!ts.isBlock(fn.body)) return { problem: '`.then()` takes a function with a block body here (`() => { ... }`)', at: link.at, call: node };
      if ((ts.getModifiers(fn) ?? []).some((m) => m.kind === ts.SyntaxKind.AsyncKeyword)) return { problem: 'an async `.then()` handler is not supported yet', at: link.at, call: node };
    } else {
      return { problem: `\`.${link.name}()\` is supported here as \`.then(() => { ... })\` without parameters and \`.catch(handler)\` last`, at: link.at, call: node };
    }
  }
  return { call: node, then, handler };
}

function isPromiseLike(checker, node) {
  const symbol = checker.getTypeAtLocation(node).getSymbol();
  return ['Promise', 'PromiseLike'].includes(symbol?.name);
}

const EXPRESS_HELP =
  "nest-ultrafast reproduces the Express settings `trust proxy` (`true`, a hop count, an address list), `x-powered-by`, `etag` (`true`, `false`, 'weak', 'strong') and `query parser` (`true`, `false`, 'simple') set with `app.set(name, value)`, `app.enable(name)` or `app.disable(name)`, also on `app.getHttpAdapter().getInstance()`";
const BODY_HELP =
  "`app.useBodyParser(type, options)` takes 'json', 'urlencoded', 'text' or 'raw', and `app.use([path, ]parser)` a parser of express or body-parser (`json()`, `urlencoded()`, `text()`, `raw()`); their options `limit`, `inflate`, `strict`, `extended`, `parameterLimit`, `depth` and `defaultCharset` are read where the code computes them";
const STATIC_HELP =
  '`app.useStaticAssets(path, { prefix, ...options })` takes a path known when the application is built (a string, or `join`/`resolve` of `__dirname` or `process.cwd()`), a plain `prefix`, and the options of `express.static` (`fallthrough`, `redirect`, `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge` in milliseconds, `immutable`, `acceptRanges`)';
/** The settings `settings.rs` reproduces, by Express's name. */
const EXPRESS_SETTINGS = { 'trust proxy': 'trustProxy', 'x-powered-by': 'xPoweredBy', etag: 'etag', 'query parser': 'queryParser' };
/** Why other settings Express reads are not reproduced. */
const SETTING_WHY = {
  'case sensitive routing': 'routes are matched as Nest registers them by default, which the binary fixes when it is built',
  'strict routing': 'routes are matched as Nest registers them by default, which the binary fixes when it is built',
  'json spaces': "`res.json()`'s formatting is Express's default in the binary",
  'json replacer': "`res.json()`'s formatting is Express's default in the binary",
  'json escape': "`res.json()`'s formatting is Express's default in the binary",
  'jsonp callback name': '`res.jsonp()` is not supported',
  'subdomain offset': '`req.subdomains` is not supported',
  env: "Express's `env` changes its own error pages, which Nest's handlers replace, and nothing else the binary reproduces; it is not supported",
  views: 'the views directory is set with `app.setBaseViewsDir()` here',
  'view engine': 'the view engine is set with `app.setViewEngine()` here',
  'view cache': 'views are kept as Express keeps them by default: only under `NODE_ENV=production`',
};
const BODY_PARSERS = ['json', 'urlencoded', 'text', 'raw'];
/** What the body parsers of Express 5 and the `trust proxy` setting run: ported in the runtime (body.rs, settings.rs). */
const EXPRESS_LAYER = [
  ['body-parser', '>=2.4.0 <3.0.0', 'express'],
  ['bytes', '>=3.1.2 <4.0.0', 'body-parser'],
  ['raw-body', '>=3.0.2 <4.0.0', 'body-parser'],
  ['qs', '>=6.17.2 <7.0.0', 'body-parser'],
  ['proxy-addr', '>=2.0.8 <3.0.0', 'express'],
  ['forwarded', '>=0.2.0 <0.3.0', 'proxy-addr'],
  ['ipaddr.js', '>=1.9.1 <2.0.0', 'proxy-addr'],
];
/** What `express.static` runs: serve-static over send (runtime packages/serve_static). */
const EXPRESS_STATIC = [
  ['serve-static', '>=2.2.1 <3.0.0', 'express'],
  ['send', '>=1.2.1 <2.0.0', 'serve-static'],
  ['mime-types', '3.0.2', 'send'],
  ['mime-db', '1.54.0', 'mime-types'],
];

/**
 * What `NestFactory.create()` and the methods of the application compile to (the
 * handler compiler asks, `bootCall`), recording what the build fixes in `state`.
 */
function bootRegistry(project, bag, state) {
  const { checker } = project;
  const refuse = (node, message, help = APP_HELP, code = Code.BOOTSTRAP) => new Unsupported(node, message, help, code);
  const site = (node, call) => {
    if (!state.siteOf.has(node)) {
      const at = bag.source(node);
      state.siteOf.set(node, state.sites.length);
      state.sites.push({ call, at: `${at.file}:${at.line}:${at.column}` });
    }
    return state.siteOf.get(node);
  };
  /** `{ strict }` of `get(token, options)`: whether it is `true`. */
  const getOptions = (node) => {
    const options = unwrap(node);
    if (!ts.isObjectLiteralExpression(options)) throw refuse(node, '`app.get()`\'s options must be written here: `{ strict: true }` or `{ strict: false }`', CONTEXT_HELP);
    let strict = false;
    for (const property of options.properties) {
      const key = ts.isPropertyAssignment(property) && (ts.isIdentifier(property.name) || ts.isStringLiteral(property.name)) ? property.name.text : null;
      if (key === 'each') throw refuse(property, '`{ each: true }` of `app.get()` is not supported yet: Nest then returns every instance of the token, as an array', CONTEXT_HELP);
      if (key !== 'strict') throw refuse(property, '`app.get()` takes `{ strict: true }` or `{ strict: false }` here', CONTEXT_HELP);
      const value = unwrap(property.initializer).kind;
      if (value !== ts.SyntaxKind.TrueKeyword && value !== ts.SyntaxKind.FalseKeyword) throw refuse(property.initializer, '`strict` of `app.get()` must be `true` or `false` written here', CONTEXT_HELP);
      strict = value === ts.SyntaxKind.TrueKeyword;
    }
    return strict;
  };
  /**
   * Which context `node` is, where the code shows it: `{ root: true }` for the one
   * `NestFactory.createApplicationContext()` returned, `{ select }` (a record of
   * `state.selects`) for one `app.select()` returned; null otherwise.
   */
  const contextOf = (node, seen = new Set()) => {
    node = unwrap(node);
    if (ts.isAwaitExpression(node)) node = unwrap(node.expression);
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)) {
      const name = node.expression.name.text;
      const on = unwrap(node.expression.expression);
      if (name === 'createApplicationContext' && packageExport(checker, on, ['@nestjs/core'])?.name === 'NestFactory') return { root: true };
      if (name === 'select' && isContextType(checker, on)) return { select: selectOf(node) };
      if (name === 'init' && isContextType(checker, on)) return contextOf(on, seen);
      return null;
    }
    if (ts.isIdentifier(node)) {
      const declaration = resolveSymbol(checker, node)?.valueDeclaration;
      if (!declaration || seen.has(declaration) || !ts.isVariableDeclaration(declaration) || !(declaration.parent.flags & ts.NodeFlags.Const) || !declaration.initializer) return null;
      seen.add(declaration);
      return contextOf(declaration.initializer, seen);
    }
    return null;
  };
  /** `app.select(module)`: its record in `state.selects`. */
  const selectOf = (call) => {
    if (state.selectOf.has(call)) return state.selectOf.get(call);
    const [moduleNode, options, ...more] = call.arguments;
    if (!moduleNode || more.length > 0) throw refuse(more[0] ?? call, '`app.select()` takes a module here', CONTEXT_HELP);
    if (options) {
      throw refuse(options, "the options of `app.select(module, options)` are not supported yet: `{ abortOnError }` there exists from @nestjs/core 12.3.0 on (before, Nest ignores it) and wraps the selected context in its own `ExceptionsZone`", CONTEXT_HELP);
    }
    const target = unwrap(moduleNode);
    const declaration = classDeclarationOf(checker, target);
    let record;
    if (declaration?.name) {
      // A module class: Nest finds the module only if this class itself is imported
      // (or is the root module); a dynamic module of it has a token of its own.
      record = { node: call, key: declaration, name: declaration.name.text, dynamic: false, ir: { kind: 'select' } };
    } else {
      const constant = ts.isIdentifier(target) ? resolveSymbol(checker, target)?.declarations?.[0] : null;
      const init = constant && ts.isVariableDeclaration(constant) && constant.parent.flags & ts.NodeFlags.Const && constant.initializer ? unwrap(constant.initializer) : null;
      if (!init || !ts.isCallExpression(init)) {
        throw refuse(moduleNode, '`app.select()` takes a module class or the `const` holding a dynamic module the modules import (`imports: [dynamicModule]`) here: Nest finds a dynamic module by the object the `imports` hold, so one made in the call is never found', CONTEXT_HELP);
      }
      record = { node: call, key: init, name: target.text, dynamic: true, ir: { kind: 'select' } };
    }
    state.selectOf.set(call, record);
    state.selects.push(record);
    return record;
  };
  const appGet = (call) => {
    if (state.getOf.has(call)) return state.getOf.get(call);
    const [tokenNode, optionsNode, ...rest] = call.arguments;
    const method = call.expression.name.text;
    const receiver = unwrap(call.expression.expression);
    // `get(token, { strict })` of a standalone application context (M19).
    const contextGet = method === 'get' && isContextType(checker, receiver);
    if (!tokenNode || rest.length > 0 || (optionsNode && !contextGet)) {
      throw refuse(rest[0] ?? optionsNode ?? call, `\`app.${method}()\` takes exactly a token here (no context id, no options such as \`{ strict: true }\`)`);
    }
    const strict = optionsNode ? getOptions(optionsNode) : false;
    let token = unwrap(tokenNode);
    if (ts.isExpressionWithTypeArguments(token)) token = unwrap(token.expression);
    const name = firstLine(token);
    if (isNestLogger(checker, token)) {
      throw refuse(call, 'Nest could not find Logger element (this provider does not exist in the current context): `app.get(Logger)` throws in Nest unless a module provides `Logger` of @nestjs/common', LOGGER_HELP);
    }
    // The context's module, the only one `{ strict: true }` searches.
    let strictContext = null;
    if (strict) {
      strictContext = contextOf(receiver);
      if (!strictContext) {
        throw refuse(optionsNode, '`app.get(token, { strict: true })` is supported where the build can tell which context it is called on: the one `NestFactory.createApplicationContext()` returned, or `app.select(Module)`, directly or through a `const`', CONTEXT_HELP);
      }
    }
    const source = bag.source(call);
    // A string token (`'MyProvider'`, or a `const` of one): the code reads what it
    // provides as a value.
    const text = contextGet && !classDeclarationOf(checker, token) ? constantString(checker, token) : null;
    if (text !== null) {
      const got = { index: state.appGets.push({ ir: { token: { kind: 'string', value: text }, name, source }, declaration: null, call, methods: null, value: true, strict: strictContext }) - 1, packageType: null, value: true };
      state.getOf.set(call, got);
      return got;
    }
    const packaged = readPackageToken(checker, bag, token);
    if (packaged === null) throw BOOT_REPORTED;
    let got;
    if (packaged) {
      const packageType = packageTypeMethods(checker, token) ?? null;
      const index = state.appGets.push({ ir: { token: packaged, name, source }, declaration: null, methods: packageType?.methods ?? [], strict: strictContext }) - 1;
      got = { index, packageType };
    } else {
      const declaration = classDeclarationOf(checker, token);
      const help = contextGet ? CONTEXT_HELP : APP_HELP;
      if (!declaration || !declaration.name) throw refuse(tokenNode, contextGet ? '`app.get()` takes a class here, or a string token (a string, or a `const` of one)' : `\`app.${method}()\` takes a class here: \`ConfigService\`, or a class provider of the application`, help);
      if (isModuleClass(checker, declaration)) {
        throw refuse(tokenNode, `\`app.${method}(${name})\` of a module class is not supported: Nest returns the module's own instance, which nest-ultrafast does not make`, help);
      }
      if (isFromPackage(declaration)) {
        throw refuse(tokenNode, `\`app.${method}(${name})\`: \`${name}\` is a class of a package nest-ultrafast does not support in \`app.${method}()\` (it supports \`ConfigService\` of @nestjs/config)`);
      }
      // `resolve()` of a provider with a scope makes an instance per context: only the
      // default scope (`resolvePerContext()` then returns `get()`) is supported.
      if (method === 'resolve' && scopedProvider(declaration)) {
        throw refuse(tokenNode, `\`app.resolve(${name})\` of a provider with a \`scope\` (transient or request) is not supported: Nest creates a new instance for it`);
      }
      const index = state.appGets.push({ ir: { token: { kind: 'class', id: null, name: declaration.name.text }, name, source }, declaration, call, methods: null, strict: strictContext }) - 1;
      got = { index, packageType: null };
    }
    state.getOf.set(call, got);
    return got;
  };
  // M15 B2: Express's settings, body parsers and static files.
  /** The versions of what Express runs for these, from `from` (a file): checked once per package. */
  const checkExpress = (node, pkg, list, from = null) => {
    let dir;
    try {
      // Nest's own Express (`from` null), or the package a file of the application
      // imports. @nestjs/platform-express is found by a `node_modules` walk: before
      // 12.2.0 its `exports` do not list `./package.json` (versions.mjs `loadedPackageDir`).
      const platform = from ? null : loadedPackageDir(path.dirname(project.entryFile.fileName), '@nestjs/platform-express');
      if (!from && !platform) throw new Error('@nestjs/platform-express is not installed');
      const start = from ?? path.join(platform, 'package.json');
      dir = path.dirname(createRequire(start).resolve(`${pkg}/package.json`));
    } catch {
      throw refuse(node, `\`${pkg}\` is not installed where Node would load it from`, NEST_HELP);
    }
    const key = `${dir}:${list === EXPRESS_STATIC ? 'static' : 'layer'}`;
    if (state.expressChecked.has(key)) return;
    state.expressChecked.add(key);
    const runtime = pkg === 'body-parser' ? list.filter(([name]) => !['body-parser', 'proxy-addr', 'forwarded', 'ipaddr.js'].includes(name)) : list;
    const problem = checkVersions({ specifier: pkg, versions: [pkg === 'express' ? '>=5.2.1 <6.0.0' : '>=2.4.0 <3.0.0'], runtime }, dir);
    if (problem) throw refuse(node, problem, NEST_HELP);
  };
  /** `app.getHttpAdapter()`: the application it is called on, else null. */
  const adapterOfApp = (node) => {
    node = unwrap(node);
    if (!ts.isCallExpression(node) || !ts.isPropertyAccessExpression(node.expression) || node.expression.name.text !== 'getHttpAdapter' || node.arguments.length > 0) return null;
    const app = unwrap(node.expression.expression);
    return isNestApplication(checker, app) ? app : null;
  };
  /** `app.getHttpAdapter().getInstance()`: the application, else null. */
  const instanceCall = (node) => {
    node = unwrap(node);
    if (!ts.isCallExpression(node) || !ts.isPropertyAccessExpression(node.expression) || node.expression.name.text !== 'getInstance') return null;
    return adapterOfApp(node.expression.expression);
  };
  /** A function's parameter that takes the Express instance (`server: Express`). */
  const expressParameter = (call, index) => {
    const declaration = checker.getResolvedSignature(call)?.getDeclaration();
    const parameter = declaration?.parameters?.[index];
    return Boolean(parameter && isExpressApplication(checker, parameter.name));
  };
  const INSTANCE_USES = 'the Express instance (`app.getHttpAdapter().getInstance()`) is supported as the receiver of `set()`, `enable()` and `disable()`, in a `const` used so, and as an argument for a parameter typed `Express`';
  /** Every use of `symbol` in `scope` is one the binary reproduces (`instance.set(...)`, an argument for an `Express` parameter). */
  const checkUses = (symbol, scope, declared) => {
    if (state.expressChecked.has(symbol)) return;
    state.expressChecked.add(symbol);
    const visit = (n) => {
      if (ts.isIdentifier(n) && n !== declared && resolveSymbol(checker, n) === symbol) {
        let use = n;
        while (ts.isParenthesizedExpression(use.parent) || ts.isAsExpression(use.parent) || ts.isNonNullExpression(use.parent)) use = use.parent;
        const parent = use.parent;
        const called = ts.isPropertyAccessExpression(parent) && parent.expression === use && ts.isCallExpression(parent.parent) && parent.parent.expression === parent;
        const passed = ts.isCallExpression(parent) && parent.arguments.includes(use) && expressParameter(parent, parent.arguments.indexOf(use));
        if (!called && !passed) throw refuse(n, INSTANCE_USES, EXPRESS_HELP);
      }
      ts.forEachChild(n, visit);
    };
    visit(scope);
  };
  /** Whether `node` is the Express instance; checks the uses of the name it is read from. */
  const isInstance = (node) => {
    node = unwrap(node);
    if (instanceCall(node)) return true;
    if (!ts.isIdentifier(node)) return false;
    const symbol = resolveSymbol(checker, node);
    const declaration = symbol?.valueDeclaration;
    if (!declaration) return false;
    if (ts.isVariableDeclaration(declaration) && declaration.initializer && instanceCall(declaration.initializer)) return true;
    if (ts.isParameter(declaration) && isExpressApplication(checker, declaration.name)) {
      checkUses(symbol, declaration.parent, declaration.name);
      return true;
    }
    return false;
  };
  /**
   * A call whose refusal at startup stands for what Node throws there: under
   * `abortOnError: false` for a method of Nest's application (`zoned`), always for one
   * of the Express instance or for code that runs before the method.
   */
  const throwing = (node, what, zoned, why) => {
    if (!state.throwing.some((site) => site.node === node)) {
      const at = bag.source(node);
      state.throwing.push({ node, what, zoned, why, at: `${at.file}:${at.line}:${at.column}` });
    }
  };
  /** `app.set(name, value)`, `app.enable(name)`, `app.disable(name)` on `app` (IR); `express`: on the Express instance. */
  const setting = (compiler, node, method, app, express) => {
    const args = node.arguments;
    const [nameNode, valueNode] = args;
    if (!nameNode) throw refuse(node, `\`${method}()\` takes the name of a setting`, EXPRESS_HELP);
    const name = constantString(checker, nameNode);
    if (name === null) throw refuse(nameNode, `the name of an Express setting must be known when the application is built here`, EXPRESS_HELP);
    if (method === 'set' && args.length === 1) throw refuse(node, `\`set('${name}')\` reads the setting: reading Express settings is not supported`, EXPRESS_HELP);
    if (args.length > (method === 'set' ? 2 : 1)) throw refuse(args[method === 'set' ? 2 : 1], `\`${method}()\` takes ${method === 'set' ? 'a name and a value' : 'the name of a setting'}`, EXPRESS_HELP);
    const id = EXPRESS_SETTINGS[name];
    if (!id) throw refuse(nameNode, `the Express setting '${name}' is not reproduced: ${SETTING_WHY[name] ?? 'Express reads only its own settings, and nest-ultrafast reproduces `trust proxy`, `x-powered-by`, `etag` and `query parser`'}`, EXPRESS_HELP);
    let value;
    if (method === 'set') {
      const raw = unwrap(valueNode);
      if (ts.isArrowFunction(raw) || ts.isFunctionExpression(raw)) {
        throw refuse(valueNode, `a function as the Express setting '${name}' is not supported: Express would call it for every request`, EXPRESS_HELP);
      }
      if (id === 'queryParser' && constantString(checker, valueNode) === 'extended') {
        throw refuse(valueNode, "`query parser` 'extended' is not supported yet: Express then parses `req.query` with qs (nested objects and arrays), which is not reproduced; its default 'simple' and `false` are", EXPRESS_HELP);
      }
      value = compiler.expression(valueNode);
    } else value = { kind: 'bool', value: method === 'enable' };
    checkExpress(node, 'express', EXPRESS_LAYER);
    if (method === 'set') throwing(node, express ? 'the Express instance\'s `set()`' : '`app.set()`', !express, 'Express throws for a value it refuses (a `trust proxy` address proxy-addr refuses, an unknown `etag` or `query parser` value)');
    return { kind: 'boot', call: { kind: 'set', setting: id, ...(express ? { express } : {}) }, args: [app, value] };
  };
  /** `json(options)` of express or body-parser (also `express.json`, `bodyParser.json`): `{ call, kind, pkg }`, else null. */
  const bodyParserCall = (node) => {
    node = unwrap(node);
    if (!ts.isCallExpression(node)) return null;
    const exported = packageExport(checker, unwrap(node.expression), ['@types/express', '@types/body-parser', '@types/express-serve-static-core']);
    if (!exported || !BODY_PARSERS.includes(exported.name)) return null;
    return { call: node, kind: exported.name, pkg: exported.pkg === '@types/body-parser' ? 'body-parser' : 'express' };
  };
  /** The package (a name of `PACKAGE_MIDDLEWARE`, helmet, cookie-parser) `node` is an export of, else null. */
  const middlewarePackage = (node) => {
    const symbol = resolveSymbol(checker, unwrap(node));
    const file = symbol?.declarations?.[0]?.getSourceFile().fileName.split('\\').join('/') ?? '';
    // The last `node_modules` of the path: pnpm keeps packages under `node_modules/.pnpm/<name>@<version>/node_modules/<name>`.
    const match = /.*\/node_modules\/((?:@types\/)?(?:@[^/]+\/)?[^/]+)\//.exec(file);
    return match ? match[1].replace(/^@types\//, '') : null;
  };
  /** The calls helmet's middleware makes for `helmet(options)`, run at build time: `[{ name, value }]` (`value` null: `removeHeader`). */
  const helmetChanges = (call) => {
    const [optionsNode, ...more] = call.arguments;
    if (more.length > 0) throw refuse(more[0], '`helmet()` takes one options object', USE_HELP);
    const where = optionsNode ?? call;
    let options;
    if (optionsNode) {
      options = literal(project, optionsNode);
      const paths = (v) => v instanceof FsPathValue || (v && typeof v === 'object' && Object.values(v).some(paths));
      if (options instanceof Problem) throw refuse(options.node, `the options of \`helmet()\` must be known when the application is built (helmet works its headers out from them once): ${options.message}`, USE_HELP);
      if (paths(options)) throw refuse(optionsNode, 'the options of `helmet()` must be literal values here', USE_HELP);
    }
    const from = call.getSourceFile().fileName;
    const dir = resolvePackageDir(path.dirname(from), 'helmet');
    if (!dir) throw refuse(call, '`helmet` is not installed where Node would load it from', USE_HELP);
    const problem = checkVersions(HELMET, dir);
    if (problem) throw new Unsupported(call, problem, USE_HELP, Code.PACKAGE);
    const helmet = createRequire(path.join(dir, 'package.json'))(dir);
    let middleware;
    try {
      middleware = (helmet.default ?? helmet)(options);
    } catch (error) {
      throw refuse(where, `helmet throws \`${error?.message}\` for these options (Nest's start fails there)`, USE_HELP);
    }
    // helmet's middleware sets the same headers for every request: what it does with
    // these options is what the binary does.
    const changes = [];
    let nextArg = null;
    let unsupported = null;
    const res = {
      setHeader(name, value) {
        if (typeof name !== 'string' || typeof value !== 'string') unsupported = `a header helmet sets as \`${typeof value}\``;
        changes.push({ name: String(name), value: String(value) });
      },
      removeHeader(name) {
        changes.push({ name: String(name), value: null });
      },
    };
    try {
      middleware(new Proxy({}, { get: (_, key) => { unsupported = `helmet's middleware reading \`req.${String(key)}\``; return undefined; } }), res, (err) => {
        nextArg = { err };
      });
    } catch (error) {
      unsupported = `helmet's middleware throwing \`${error?.message}\``;
    }
    if (!unsupported && (!nextArg || nextArg.err !== undefined)) unsupported = nextArg ? `helmet's middleware passing \`${nextArg.err?.message ?? nextArg.err}\` to \`next()\`` : "helmet's middleware not calling `next()`";
    if (unsupported) throw refuse(where, `these options of \`helmet()\` are not supported: ${unsupported}, where its headers would depend on the request`, USE_HELP);
    return changes;
  };
  /** `app.use([path, ]middleware)` on the application `app` (IR); `express`: on the Express instance. */
  const useCall = (compiler, node, app, express) => {
    const args = node.arguments;
    for (const arg of args) if (ts.isSpreadElement(arg)) throw refuse(arg, 'spread arguments are not supported in `app.use()`', USE_HELP);
    if (args.length < 1 || args.length > 2) throw refuse(args[2] ?? node, '`app.use()` takes one middleware, optionally after a path, here', USE_HELP);
    const middleware = args.at(-1);
    if (args.length === 2) {
      // Express takes a path (or paths) first, else every argument as a middleware.
      const type = checker.getTypeAtLocation(args[0]);
      const stringy = (t) => Boolean(t.flags & ts.TypeFlags.StringLike);
      const paths = (t) => stringy(t) || (checker.isArrayType(t) && stringy(checker.getTypeArguments(t)[0] ?? t));
      if (!(type.isUnion() ? type.types.every(paths) : paths(type))) throw refuse(args[0], '`app.use()` mounts one middleware per call here, after an optional path (a string or a list of them)', USE_HELP);
    }
    const mounts = args.length === 2 ? [compiler.expression(args[0])] : [];
    if (args.length === 2) throwing(node, express ? 'the Express instance\'s `use()`' : '`app.use()`', !express, "Express's router throws for a mount path path-to-regexp refuses");
    const boot = (call, values) => ({ kind: 'boot', call: { mounts: args.length === 2, ...call, ...(express ? { express } : {}) }, args: [app, ...mounts, ...values] });
    // `json(options)` of express or body-parser.
    const parser = bodyParserCall(middleware);
    if (parser) {
      const options = parser.call.arguments;
      if (options.length > 1 || options.some((o) => ts.isSpreadElement(o))) throw refuse(parser.call, `\`${parser.kind}()\` takes one options object here`, BODY_HELP);
      checkExpress(parser.call, parser.pkg, EXPRESS_LAYER, parser.call.getSourceFile().fileName);
      // `json(options)` runs before `app.use()`: outside Nest's `ExceptionsZone`.
      if (options.length === 1) throwing(parser.call, `\`${parser.kind}()\``, false, 'body-parser throws for options it refuses (an invalid `limit`, ...)');
      return boot({ kind: 'bodyParser', parser: parser.kind, nest: false, options: options.length === 1 }, options.length === 1 ? [compiler.expression(options[0])] : []);
    }
    // A middleware of a package: a call (`helmet()`), or a `const` holding one.
    let made = unwrap(middleware);
    if (ts.isIdentifier(made)) {
      const declaration = resolveSymbol(checker, made)?.valueDeclaration;
      if (declaration && ts.isVariableDeclaration(declaration) && declaration.initializer && ts.isCallExpression(unwrap(declaration.initializer)) && middlewarePackage(unwrap(declaration.initializer).expression)) made = unwrap(declaration.initializer);
    }
    const pkg = ts.isCallExpression(made) ? middlewarePackage(made.expression) : ts.isIdentifier(made) || ts.isPropertyAccessExpression(made) ? middlewarePackage(made) : null;
    if (pkg === 'helmet') {
      if (!ts.isCallExpression(made) || !ts.isIdentifier(unwrap(made.expression)) || made !== unwrap(middleware)) {
        throw refuse(middleware, "helmet is supported as `app.use(helmet(options))` here (the middleware of `helmet()`, called in `app.use()`; not one of its single middlewares such as `helmet.frameguard()`)", USE_HELP);
      }
      return boot({ kind: 'helmet', headers: helmetChanges(made) }, []);
    }
    if (pkg === 'cookie-parser') {
      if (!ts.isCallExpression(made) || made !== unwrap(middleware)) throw refuse(middleware, 'cookie-parser is supported as `app.use(cookieParser(secret))` here', USE_HELP);
      const [secret, options, ...more] = made.arguments;
      if (options || more.length > 0) throw refuse(options ?? more[0], "the options of `cookieParser(secret, options)` (cookie's `decode`) are not supported", USE_HELP);
      const dir = resolvePackageDir(path.dirname(made.getSourceFile().fileName), 'cookie-parser');
      if (!dir) throw refuse(made, '`cookie-parser` is not installed where Node would load it from', USE_HELP);
      const problem = checkVersions(COOKIE_PARSER, dir);
      if (problem) throw new Unsupported(made, problem, USE_HELP, Code.PACKAGE);
      return boot({ kind: 'cookieParser', secret: Boolean(secret) }, secret ? [compiler.expression(secret)] : []);
    }
    if (pkg && !pkg.startsWith('@nestjs/')) {
      const why = PACKAGE_MIDDLEWARE[pkg] ?? `\`${pkg}\`'s middleware runs code of a package nest-ultrafast does not reproduce`;
      throw new Unsupported(middleware, `\`app.use()\` of ${pkg}'s middleware is not supported: ${why}`, USE_HELP, Code.PACKAGE);
    }
    const { value, params } = compiler.middlewareValue(middleware);
    return boot({ kind: 'use', params }, [value]);
  };
  /** `app.useStaticAssets(path, options)`: its index in `state.staticAssets`. */
  const staticAssets = (node) => {
    if (state.staticOf.has(node)) return state.staticOf.get(node);
    if (onFastify()) {
      state.staticAssets.push(readFastifyStatic(project, node, state.fastifyMounts, refuse));
      state.staticOf.set(node, state.staticAssets.length - 1);
      return state.staticAssets.length - 1;
    }
    const [pathNode, optionsNode, ...more] = node.arguments;
    if (!pathNode || more.length > 0) throw refuse(more[0] ?? node, '`app.useStaticAssets()` takes a path and an options object here', STATIC_HELP);
    if (ts.isObjectLiteralExpression(unwrap(pathNode))) {
      throw refuse(pathNode, "`app.useStaticAssets(options)` with one options object is the Fastify adapter's form: nest-ultrafast reproduces Nest on Express", STATIC_HELP);
    }
    const root = literal(project, pathNode);
    if (root instanceof Problem) throw refuse(root.node, `the path of \`app.useStaticAssets()\`: ${root.message} (it must be known when the application is built)`, STATIC_HELP);
    if (!(typeof root === 'string' || root instanceof FsPathValue) || root === '') throw refuse(pathNode, 'the path of `app.useStaticAssets()` must be a non-empty string or path here', STATIC_HELP);
    const options = { rootPath: fsPath(project, root), useGlobalPrefix: false, exclude: [] };
    if (optionsNode) {
      const entries = objectEntries(project, optionsNode);
      if (entries instanceof Problem) throw refuse(entries.node, `the options of \`app.useStaticAssets()\` ${entries.message}`, STATIC_HELP);
      for (const entry of entries.filter((e) => e.key === 'prefix')) {
        const prefix = literal(project, entry.node);
        if (prefix instanceof Problem || typeof prefix !== 'string' || !(prefix === '' || /^(?:\/[A-Za-z0-9._~-]+)*\/?$/.test(prefix))) {
          throw refuse(entry.node, "`prefix` must be a plain path such as '/static' here (no path-to-regexp syntax)", STATIC_HELP);
        }
        if (prefix) options.serveRoot = prefix;
      }
      const problems = [];
      const read = readStaticOptions({ project, report: (at, message) => problems.push([at, message]) }, optionsNode, { skip: ['prefix'], label: 'options' });
      if (problems.length > 0) throw refuse(problems[0][0], problems[0][1], STATIC_HELP);
      Object.assign(options, read);
    }
    checkExpress(node, 'express', EXPRESS_STATIC);
    state.staticOf.set(node, state.staticAssets.length);
    state.staticAssets.push(options);
    return state.staticAssets.length - 1;
  };
  /** `app.setBaseViewsDir(path)`: the LIR's directories, a string as it is written, and whether they are a `list`. */
  const viewsDirs = (node) => {
    const [pathNode, ...more] = node.arguments;
    if (!pathNode || more.length > 0) throw refuse(more[0] ?? node, '`app.setBaseViewsDir()` takes a path, or an array of them', VIEW_HELP);
    const read = literal(project, pathNode);
    if (read instanceof Problem) throw refuse(read.node, `the path of \`app.setBaseViewsDir()\`: ${read.message} (it must be known when the application is built)`, VIEW_HELP);
    const roots = Array.isArray(read) ? read : [read];
    if (roots.length === 0 || !roots.every((root) => (typeof root === 'string' && root !== '') || root instanceof FsPathValue)) {
      throw refuse(pathNode, 'the path of `app.setBaseViewsDir()` must be a non-empty string or path, or an array of them, here', VIEW_HELP);
    }
    const dirs = roots.map((root) => (typeof root === 'string' ? { base: 'given', path: root } : fsPath(project, root)));
    // Paths relative to `process.cwd()` are looked up in the application's directory,
    // where it is started.
    state.views.dirs.push(dirs.map((dir) => path.resolve(project.appDir, dir.path)));
    return { dirs, list: Array.isArray(read) };
  };
  /** `app.get(X)`, `await app.get(X)` or `await app.resolve(X)`: the call. */
  const isAppGet = (node) => {
    node = unwrap(node);
    const awaited = ts.isAwaitExpression(node);
    if (awaited) node = unwrap(node.expression);
    if (!ts.isCallExpression(node) || !ts.isPropertyAccessExpression(node.expression)) return null;
    const receiver = unwrap(node.expression.expression);
    const method = node.expression.name.text;
    return (method === 'get' || (method === 'resolve' && awaited)) && isNestApplication(checker, receiver) ? node : null;
  };
  /**
   * Where the code may use what `app.get(X)` or `app.resolve(X)` returns, an instance the
   * container made: the binary calls its methods and knows which one it is, but does not
   * reach its fields, and what gets hold of it elsewhere (an argument, an array, a `let`)
   * would read them as `undefined`.
   */
  const checkInstanceUse = (call) => {
    let use = call;
    let shown = firstLine(call);
    for (;;) {
      const parent = use.parent;
      if (ts.isParenthesizedExpression(parent) || ts.isAsExpression(parent) || ts.isNonNullExpression(parent) || ts.isSatisfiesExpression(parent) || ts.isTypeAssertionExpression(parent)) use = parent;
      else if (ts.isAwaitExpression(parent)) {
        use = parent;
        shown = `(await ${shown})`;
      } else break;
    }
    const parent = use.parent;
    const only = `of an instance the container made, only methods can be called (\`${shown}.method()\`)`;
    if ((ts.isPropertyAccessExpression(parent) || ts.isElementAccessExpression(parent)) && parent.expression === use) {
      let callee = parent;
      while (ts.isParenthesizedExpression(callee.parent) || ts.isNonNullExpression(callee.parent)) callee = callee.parent;
      if (ts.isCallExpression(callee.parent) && callee.parent.expression === callee) return;
      const name = ts.isPropertyAccessExpression(parent) ? parent.name : unwrap(parent.argumentExpression);
      throw refuse(parent, `\`${ts.isStringLiteralLike(name) ? name.text : name.getText()}\` of what \`${shown}\` returns is not supported yet: ${only}`);
    }
    if (ts.isVariableDeclaration(parent)) {
      if (!ts.isIdentifier(parent.name)) throw refuse(parent.name, `taking apart what \`${shown}\` returns is not supported yet: ${only}`);
      if (parent.parent.flags & ts.NodeFlags.Const) return;
    }
    if (ts.isExpressionStatement(parent) || ts.isVoidExpression(parent) || ts.isTypeOfExpression(parent)) return;
    if (ts.isPrefixUnaryExpression(parent) && parent.operator === ts.SyntaxKind.ExclamationToken) return;
    if ((ts.isIfStatement(parent) && parent.expression === use) || (ts.isConditionalExpression(parent) && parent.condition === use)) return;
    if (ts.isBinaryExpression(parent) && [ts.SyntaxKind.EqualsEqualsEqualsToken, ts.SyntaxKind.ExclamationEqualsEqualsToken, ts.SyntaxKind.EqualsEqualsToken, ts.SyntaxKind.ExclamationEqualsToken].includes(parent.operatorToken.kind)) return;
    if (ts.isCallExpression(parent) && ts.isPropertyAccessExpression(parent.expression) && parent.expression.name.text === 'useLogger' && isNestApplication(checker, unwrap(parent.expression.expression))) return;
    throw refuse(use, `what \`${shown}\` returns is not supported here: ${only}, also through a \`const\`; the call itself can also be the logger of \`app.useLogger()\`, a condition or compared with \`===\``);
  };
  /** The application's own logger in `app.useLogger(x)`: the IR of `x`, after checking its class. */
  const appLogger = (compiler, arg, help) => {
    const value = unwrap(arg);
    if (ts.isNewExpression(value)) {
      throw refuse(arg, '`new X()` as the application\'s logger is not supported yet: nest-ultrafast creates objects of classes with methods as providers; provide the logger in a module and pass `app.get(AppLogger)`', help);
    }
    // The class `app.get(X)` / `await app.resolve(X)` reads, directly or through a `const`.
    let source = value;
    if (ts.isIdentifier(value)) {
      const initializer = resolveSymbol(checker, value)?.valueDeclaration?.initializer;
      if (initializer) source = initializer;
    }
    const got = isAppGet(source);
    const declaration = got ? state.appGets[appGet(got).index].declaration : null;
    if (!declaration || isFromPackage(declaration)) {
      throw refuse(arg, '`app.useLogger()` takes `false`, an array of log levels, a `Logger` of @nestjs/common or a provider of the application (`app.get(AppLogger)`, `await app.resolve(AppLogger)`) here', help);
    }
    for (let cls = declaration; cls; ) {
      const base = cls.heritageClauses?.find((h) => h.token === ts.SyntaxKind.ExtendsKeyword)?.types[0];
      if (!base) break;
      const baseDeclaration = classDeclarationOf(checker, base.expression);
      if (!baseDeclaration || isFromPackage(baseDeclaration)) {
        const baseName = base.expression.getText();
        throw refuse(arg, `an application logger that extends \`${baseName}\` is not supported yet: ${baseName === 'ConsoleLogger' ? "what `ConsoleLogger` prints (`super.log()`) is Nest's own line format, which the binary writes in its own form, and its protected hooks (`getTimestamp()`, `formatMessage()`, ...) are not reproduced" : 'its methods are code of a package'}`, help);
      }
      cls = baseDeclaration;
    }
    for (const member of declaration.members) {
      const name = member.name && ts.isIdentifier(member.name) ? member.name.text : null;
      if (!['log', 'error', 'warn', 'debug', 'verbose', 'fatal', 'setLogLevels'].includes(name)) continue;
      if (!ts.isMethodDeclaration(member)) throw refuse(member, `\`${name}\` of the application's logger must be a method here: Nest calls it`, help);
      if ((ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.AsyncKeyword)) {
        throw refuse(member, `an async \`${name}()\` of the application's logger is not supported: Nest does not wait for it, and a rejection would be unhandled`, help);
      }
    }
    if (ts.isIdentifier(value)) {
      const symbol = resolveSymbol(checker, value);
      const local = compiler.locals.get(symbol);
      if (local?.kind === 'injected') return { kind: 'local', name: compiler.useLocal(value, symbol).name };
    }
    return compiler.expression(arg);
  };
  /** `NestFactory.createApplicationContext(M, options)` (M19). */
  const createContext = (compiler, node) => {
    const [moduleArg, options, ...extra] = node.arguments;
    if (!moduleArg || extra.length > 0) throw refuse(extra[0] ?? node, '`NestFactory.createApplicationContext()` takes the root module and, optionally, options here', CONTEXT_OPTIONS_HELP);
    if (ts.isObjectLiteralExpression(unwrap(moduleArg))) {
      throw refuse(moduleArg, 'module metadata as the root (`createApplicationContext({ imports: [...] })`, from @nestjs/core 12.5.1) is not supported yet: the root module must be a class of the application', CONTEXT_OPTIONS_HELP);
    }
    const rootModule = classDeclarationOf(checker, moduleArg);
    if (!rootModule || isFromPackage(rootModule)) throw refuse(moduleArg, 'the root module must be a class declared in this application, known when the application is built', CONTEXT_HELP);
    state.rootModule = rootModule;
    state.context = true;
    if (options) {
      const read = readCreateOptions(project, options, bag, { context: true });
      if (!read) throw BOOT_REPORTED;
      state.logger = read.logger;
      state.bufferLogs = read.bufferLogs;
      state.abortOnError = read.abortOnError;
    }
    return { kind: 'boot', call: { kind: 'create', cors: false }, args: [] };
  };
  /**
   * A method only a standalone application context has, or supports, on a value typed
   * `INestApplicationContext`: checked against the application the code makes once it
   * is read (`contextCalls`).
   */
  const contextCall = (node, method) => {
    if (!state.contextCalls.some((c) => c.node === node)) state.contextCalls.push({ node, method });
  };
  /** A method of a context that the code shows `app.select()` returned: only `get()` and `select()`. */
  const notSelected = (node, receiver, method) => {
    if (contextOf(receiver)?.select) {
      throw refuse(node, `\`${method}()\` of a context \`app.select()\` returned is not supported yet: Nest's selected context is a context of its own (its \`init()\` runs the hooks again, its \`useLogger()\` flushes nothing); call it on the context \`NestFactory.createApplicationContext()\` returned`, CONTEXT_HELP);
    }
  };
  /** Methods of a standalone application context ([`CONTEXT_HELP`]); null for the others. */
  const contextMethod = (compiler, node, receiver, method, boot) => {
    const args = node.arguments;
    switch (method) {
      case 'select': {
        const record = selectOf(node);
        contextCall(node, method);
        return boot(record.ir, []);
      }
      case 'close': {
        if (args.length > 0) throw refuse(args[0], '`app.close(signal)` is not supported yet: the shutdown hooks get the signal (`beforeApplicationShutdown(signal)`), and only the one of a received signal is reproduced', CONTEXT_HELP);
        notSelected(node, receiver, method);
        let use = node;
        while (ts.isParenthesizedExpression(use.parent)) use = use.parent;
        let awaited = false;
        if (ts.isAwaitExpression(use.parent)) {
          awaited = true;
          use = use.parent;
          while (ts.isParenthesizedExpression(use.parent)) use = use.parent;
        }
        const parent = use.parent;
        const statement = awaited && ts.isExpressionStatement(parent);
        const returned = ts.isReturnStatement(parent) || (ts.isArrowFunction(parent) && parent.body === use);
        if (!statement && !returned) {
          throw refuse(node, '`app.close()` is supported as `await app.close();` or `return app.close();` here: the binary runs the shutdown hooks when it is called, Node a few microtasks later, which code running in between would see', CONTEXT_HELP);
        }
        contextCall(node, method);
        return boot({ kind: 'close' }, []);
      }
      case 'init':
        if (args.length > 0) throw refuse(args[0], '`app.init()` takes no arguments', CONTEXT_HELP);
        notSelected(node, receiver, method);
        contextCall(node, method);
        return boot({ kind: 'init' }, []);
      case 'useLogger':
      case 'flushLogs':
        notSelected(node, receiver, method);
        return null;
      case 'enableShutdownHooks':
        if (!state.httpCalls.some((c) => c.node === node)) state.httpCalls.push({ node, method });
        return null;
      default:
        return null;
    }
  };
  const swagger = swaggerReader(project, bag, state, refuse);
  return {
    entryFile: project.entryFile,
    swaggerCall: swagger.call,
    /** `const adapter = new WsAdapter(app, options)`: the value is the options. */
    adapterConst: (compiler, node) => {
      const options = heldAdapterOptions(checker, node, refuse);
      return options === null ? { kind: 'undefined' } : options && compiler.expression(options);
    },
    create(compiler, node) {
      const context = node.expression.name.text === 'createApplicationContext';
      if (state.createNode && state.createNode !== node) {
        throw refuse(node, `a second \`NestFactory.${context ? 'createApplicationContext' : 'create'}()\` is not supported: the binary runs one application, whose modules it reads from the root module when it is built`);
      }
      state.createNode = node;
      const receiver = unwrap(node.expression.expression);
      const coreDir = packageDirOf(resolveSymbol(checker, receiver).declarations[0].getSourceFile().fileName, '@nestjs/core');
      state.coreDir = coreDir;
      const versionProblem = checkVersions(onFastify() ? NEST_CORE_FASTIFY : NEST_CORE, coreDir);
      // Reported, and the rest still read (its own diagnostics count too).
      if (versionProblem) bag.at(node, Code.PACKAGE, versionProblem, { help: onFastify() ? NEST_FASTIFY_HELP : NEST_HELP });
      if (context) return createContext(compiler, node);
      let [moduleArg, second, third, ...extra] = node.arguments;
      let options = second;
      if (second && isExpressAdapter(checker, second)) {
        options = third;
        third = undefined;
      } else if (second && isFastifyAdapter(checker, second)) {
        state.fastify = readFastifyAdapter(checker, second, coreDir, refuse, (at, problem) => bag.at(at, Code.PACKAGE, problem, { help: NEST_FASTIFY_HELP }));
        options = third;
        third = undefined;
      }
      // An adapter the build does not know: the modules are read all the same, when they
      // run on Express or Fastify.
      let adapterProblem = null;
      if (options === second && second && choosesAdapter(checker, second)) {
        adapterProblem = refuse(second, 'the HTTP adapter of `NestFactory.create()` must be `new ExpressAdapter()` or `new FastifyAdapter()` written as the argument here, not chosen when the application starts: the binary is built for one adapter', OPTIONS_HELP);
      } else if (moduleArg && ((options && isAdapterValue(checker, options)) || third)) {
        adapterProblem = refuse(node, 'an HTTP adapter other than `new ExpressAdapter()` or `new FastifyAdapter()` written here (`NestFactory.create(AppModule, adapter, options)`) is not supported', OPTIONS_HELP);
      }
      if (!moduleArg || (extra.length > 0 && !adapterProblem)) {
        throw refuse(node, '`NestFactory.create()` takes the root module and, optionally, `new ExpressAdapter()` or `new FastifyAdapter()` and options here', OPTIONS_HELP);
      }
      const rootModule = classDeclarationOf(checker, moduleArg);
      if (!rootModule || isFromPackage(rootModule)) throw adapterProblem ?? refuse(moduleArg, 'the root module must be a class declared in this application, known when the application is built');
      if (!adapterProblem || adapterKind(checker, second)) state.rootModule = rootModule;
      if (adapterProblem) throw adapterProblem;
      let corsNode = null;
      if (options) {
        const read = readCreateOptions(project, options, bag, { dynamicCors: true });
        if (!read) throw BOOT_REPORTED;
        if (state.fastify) checkFastifyOptions(options, read, refuse);
        state.instrument = read.instrument;
        state.logger = read.logger;
        state.bufferLogs = read.bufferLogs;
        state.abortOnError = read.abortOnError;
        state.forceCloseConnections = read.forceCloseConnections;
        state.rawBody = read.rawBody ?? false;
        state.bodyParser = read.bodyParser ?? true;
        corsNode = read.corsNode;
      }
      return { kind: 'boot', call: { kind: 'create', cors: Boolean(corsNode) }, args: corsNode ? [compiler.expression(corsNode)] : [] };
    },
    /**
     * A call on `app.getHttpAdapter().getInstance()` (the Express instance, which is
     * the application's value here) or `getInstance()` itself; null for other calls.
     */
    expressCall(compiler, node, receiver, method) {
      const app = method === 'getInstance' ? adapterOfApp(receiver) : null;
      if (onFastify() && (app || adapterOfApp(receiver))) checkFastifyCall(node, 'getHttpAdapter', refuse);
      if (app) {
        if (node.arguments.length > 0) throw refuse(node.arguments[0], '`getInstance()` takes no arguments', EXPRESS_HELP);
        // Where the instance goes: a call's receiver, a `const`, or an `Express` parameter.
        let use = node;
        while (ts.isParenthesizedExpression(use.parent) || ts.isAsExpression(use.parent) || ts.isNonNullExpression(use.parent)) use = use.parent;
        const parent = use.parent;
        const called = ts.isPropertyAccessExpression(parent) && parent.expression === use && ts.isCallExpression(parent.parent) && parent.parent.expression === parent;
        const passed = ts.isCallExpression(parent) && parent.arguments.includes(use) && expressParameter(parent, parent.arguments.indexOf(use));
        const constant = ts.isVariableDeclaration(parent) && parent.initializer === use && ts.isIdentifier(parent.name) && parent.parent.flags & ts.NodeFlags.Const;
        if (constant) {
          const scope = ts.findAncestor(parent, (n) => ts.isBlock(n) || ts.isSourceFile(n));
          checkUses(resolveSymbol(checker, parent.name), scope, parent.name);
        } else if (!called && !passed) {
          throw refuse(node, INSTANCE_USES, EXPRESS_HELP);
        }
        return compiler.expression(app);
      }
      if (!isInstance(receiver)) {
        if (adapterOfApp(receiver)) {
          throw refuse(node, `the HTTP adapter's \`${method}()\` is not supported: nest-ultrafast reproduces \`app.getHttpAdapter().getInstance()\` and the Express instance's settings`, EXPRESS_HELP);
        }
        return null;
      }
      if (onFastify()) checkFastifyCall(node, 'getHttpAdapter', refuse);
      if (['set', 'enable', 'disable'].includes(method)) return setting(compiler, node, method, compiler.expression(receiver), true);
      if (method === 'use') return useCall(compiler, node, compiler.expression(receiver), true);
      throw refuse(node, `the Express instance's \`${method}()\` is not supported: nest-ultrafast reproduces its settings (\`set\`, \`enable\`, \`disable\`) and \`use()\``, EXPRESS_HELP);
    },
    gotProvider(compiler, initializer) {
      const call = isAppGet(initializer);
      if (!call) return null;
      const { packageType, value } = appGet(call);
      // A string token's provider is a value the code reads as any other.
      if (value) return null;
      return { target: null, classId: null, packageType };
    },
    appCall(compiler, node, receiver, method) {
      const app = () => compiler.expression(receiver);
      const args = node.arguments;
      for (const arg of args) if (ts.isSpreadElement(arg)) throw refuse(arg, 'spread arguments are not supported in a call of the application');
      const boot = (call, values) => ({ kind: 'boot', call, args: [app(), ...values] });
      if (isContextType(checker, receiver)) {
        const read = contextMethod(compiler, node, receiver, method, boot);
        if (read) return read;
      }
      if (onFastify()) checkFastifyCall(node, method, refuse);
      if (GLOBALS[method]) {
        for (const arg of args) {
          if (!ts.isNewExpression(unwrap(arg))) throw refuse(arg, `\`app.${method}()\` takes \`new X(...)\` here: what it registers is fixed when the application is built`);
        }
        const index = site(node, `app.${method}()`);
        if (!state.globals.some((g) => g.site === node)) for (const arg of args) state.globals.push({ kind: GLOBALS[method], node: arg, site: node });
        return boot({ kind: 'site', site: index }, []);
      }
      switch (method) {
        case 'setGlobalPrefix': {
          const read = readGlobalPrefix(checker, node, bag, state.coreDir);
          if (!read) throw BOOT_REPORTED;
          state.globalPrefix = { prefix: read.prefix, exclude: read.exclude ?? state.globalPrefix?.exclude ?? [] };
          const index = site(node, 'app.setGlobalPrefix()');
          if (!state.prefixSites.some((p) => p.node === node)) state.prefixSites.push({ node, index });
          return boot({ kind: 'site', site: index }, []);
        }
        case 'enableShutdownHooks': {
          const signals = readSignals(node, bag);
          if (!signals) throw BOOT_REPORTED;
          if (!state.siteOf.has(node)) state.shutdownHooks.push(signals.list);
          return boot({ kind: 'site', site: site(node, 'app.enableShutdownHooks()') }, []);
        }
        case 'useWebSocketAdapter': {
          state.usesWebSocketAdapter = true;
          const adapter = readAdapterCall(checker, node, refuse, (arg) => isNestApplication(checker, unwrap(arg)));
          state.webSocketAdapter ??= { node, io: adapter.io, dir: adapter.dir };
          // The options that `const adapter = new WsAdapter(app, options)` computed.
          if (adapter.held && adapter.options) return boot({ kind: 'webSocketAdapter', options: true }, [compiler.expression(args[0])]);
          return boot({ kind: 'webSocketAdapter', options: adapter.options !== null }, adapter.options ? [compiler.expression(adapter.options)] : []);
        }
        case 'enableCors': {
          if (args.length > 1) throw refuse(args[1], '`app.enableCors()` takes one options object here', CORS_HELP);
          const options = args[0] && unwrap(args[0]);
          if (options && (ts.isArrowFunction(options) || ts.isFunctionExpression(options))) throw refuse(options, 'an options function of `app.enableCors()` is not supported yet', CORS_HELP);
          const originFunction = options && ts.isObjectLiteralExpression(options) && options.properties.find((p) => ts.isPropertyAssignment(p) && p.name.getText() === 'origin' && (ts.isArrowFunction(unwrap(p.initializer)) || ts.isFunctionExpression(unwrap(p.initializer))));
          if (originFunction) throw refuse(originFunction, 'an `origin` function of the CORS options is not supported yet: the `cors` middleware calls it per request with a callback', CORS_HELP);
          return boot({ kind: 'enableCors', options: args.length === 1 }, args.length === 1 ? [compiler.expression(args[0])] : []);
        }
        case 'get':
        case 'resolve': {
          const { index, value } = appGet(node);
          // The application first: what is wrong with it is said before.
          const call = boot({ kind: method, provider: index }, []);
          if (!value) checkInstanceUse(node);
          return call;
        }
        case 'listen': {
          let parent = node.parent;
          while (parent && (ts.isParenthesizedExpression(parent) || ts.isAwaitExpression(parent) || ts.isVoidExpression(parent))) parent = parent.parent;
          if (!parent || !ts.isExpressionStatement(parent)) {
            throw refuse(node, 'what `app.listen()` resolves to (the HTTP server) is not supported: call it as a statement (`await app.listen(port)`)', PORT_HELP);
          }
          const [port, ...rest] = args;
          if (!port) throw refuse(node, '`app.listen()` takes a port here', PORT_HELP);
          const last = rest.at(-1) && unwrap(rest.at(-1));
          const callback = last && (ts.isArrowFunction(last) || ts.isFunctionExpression(last)) ? rest.pop() : null;
          if (rest.length > 1) throw refuse(rest[1], '`app.listen()` takes a port, a host and a callback here', PORT_HELP);
          if (onFastify() && isListenOptions(checker, port)) throw refuse(port, 'an options object of `app.listen()` is not supported on Fastify yet: it takes a port and a host here', PORT_HELP);
          if (onFastify() && rest[0]) checkFastifyHost(rest[0], constantString(checker, rest[0]), refuse);
          const values = [compiler.expression(port)];
          if (rest[0]) values.push(compiler.expression(rest[0]));
          if (callback) values.push(compiler.functionValue(callback, { maxParams: 0, what: 'the callback of `app.listen()`' }));
          return boot({ kind: 'listen', host: Boolean(rest[0]), callback: Boolean(callback) }, values);
        }
        case 'getUrl':
          if (args.length > 0) throw refuse(args[0], '`app.getUrl()` takes no arguments');
          return boot({ kind: 'url' }, []);
        case 'useLogger': {
          const help = "`app.useLogger()` takes `false`, an array of log levels, `new Logger(context)` of @nestjs/common, or a provider of the application (`app.get(AppLogger)`, `await app.resolve(AppLogger)`) whose `log`, `error`, `warn` (and `debug`, `verbose`, `fatal`, `setLogLevels`, if it has them) methods Nest then calls for every line, its own included";
          const [arg, ...more] = args;
          if (!arg || more.length > 0) throw refuse(node, '`app.useLogger()` takes one logger here', help);
          const value = unwrap(arg);
          if (value.kind === ts.SyntaxKind.FalseKeyword) return { kind: 'useLogger', setting: { kind: 'disabled' } };
          if (ts.isArrayLiteralExpression(value)) {
            const levels = logLevels(value, bag, help);
            if (!levels) throw BOOT_REPORTED;
            return { kind: 'useLogger', setting: { kind: 'levels', levels } };
          }
          const created = newLogger(checker, value);
          if (created) {
            const [ctx, opts] = created.arguments ?? [];
            if (opts) throw refuse(opts, 'the options of `new Logger(context, options)` (`timestamp`) are not supported yet', LOGGER_HELP);
            return { kind: 'useLogger', setting: { kind: 'logger' }, context: ctx ? compiler.expression(ctx) : { kind: 'undefined' } };
          }
          const logger = appLogger(compiler, arg, help);
          if (!state.appLogger) state.appLogger = node;
          return { kind: 'useLogger', setting: { kind: 'app' }, context: logger };
        }
        case 'flushLogs':
          if (args.length > 0) throw refuse(args[0], '`app.flushLogs()` takes no arguments');
          return { kind: 'flushLogs' };
        case 'set':
        case 'enable':
        case 'disable':
          return setting(compiler, node, method, app(), false);
        case 'useBodyParser': {
          const [typeNode, optionsNode, ...more] = args;
          const type = typeNode ? constantString(checker, typeNode) : null;
          if (!BODY_PARSERS.includes(type)) {
            throw refuse(typeNode ?? node, "`app.useBodyParser()` takes 'json', 'urlencoded', 'text' or 'raw' here (known when the application is built): Express has no other parser", BODY_HELP);
          }
          if (more.length > 0) throw refuse(more[0], '`app.useBodyParser()` takes a parser type and its options', BODY_HELP);
          checkExpress(node, 'express', EXPRESS_LAYER);
          if (optionsNode) throwing(node, '`app.useBodyParser()`', true, 'body-parser throws for options it refuses (an invalid `limit`, ...)');
          return boot({ kind: 'bodyParser', parser: type, nest: true, mounts: false, options: Boolean(optionsNode) }, optionsNode ? [compiler.expression(optionsNode)] : []);
        }
        case 'use':
          return useCall(compiler, node, app(), false);
        case 'useStaticAssets':
          return boot({ kind: 'static', index: staticAssets(node) }, []);
        case 'setBaseViewsDir':
          return boot({ kind: 'views', ...viewsDirs(node) }, []);
        case 'setViewEngine': {
          if (onFastify()) {
            if (state.fastifyViewsNode && state.fastifyViewsNode !== node) {
              throw refuse(node, "a second `app.setViewEngine()` is not supported on Fastify: @fastify/view decorates the reply once (`The decorator 'view' has already been added!`)", FASTIFY_VIEW_HELP);
            }
            state.fastifyViewsNode = node;
            state.fastifyViews ??= readFastifyViews(project, node, refuse);
            return boot({ kind: 'fastifyViews', templates: state.fastifyViews.templates }, []);
          }
          const [engineNode, ...more] = args;
          const engine = engineNode && more.length === 0 ? constantString(checker, engineNode) : null;
          if (engine !== 'hbs') {
            throw refuse(more[0] ?? engineNode ?? node, `\`app.setViewEngine()\` takes 'hbs' here${engine === null ? ' (known when the application is built)' : `: the view engine \`${engine}\` is not supported`}`, VIEW_HELP);
          }
          const problem = hbsProblem(project);
          if (problem) throw new Unsupported(node, problem, VIEW_HELP, Code.PACKAGE);
          state.views.engine = true;
          return boot({ kind: 'viewEngine' }, []);
        }
        default: {
          const why = LATER[method] ?? APP_METHODS[method];
          throw refuse(node, why ? `\`app.${method}()\`: ${why}` : `\`app.${method}()\` is not supported yet`);
        }
      }
    },
  };
}

/** A plain path: what the binary's route and mount matching reproduces. */
const PLAIN_PATH = /^\/?(?:[A-Za-z0-9._~-]+\/)*[A-Za-z0-9._~-]+\/?$/;

/**
 * `new DocumentBuilder()....build()`, `SwaggerModule.createDocument()` and
 * `SwaggerModule.setup()` in the bootstrap's code (M16): what the build reads of them
 * (constants), recorded in `state.swagger` for the build-time run
 * (./swagger-capture.mjs), and the IR they compile to. `call(compiler, node)` is asked
 * for every call of the bootstrap's code; null for one that is none of these.
 */
function swaggerReader(project, bag, state, refuse) {
  const { checker } = project;
  const s = state.swagger;
  const fail = (node, message) => refuse(node, message, SWAGGER_HELP);
  const at = (node) => {
    const source = bag.source(node);
    return `${source.file}:${source.line}:${source.column}`;
  };
  const swaggerName = (node) => packageExport(checker, unwrap(node), ['@nestjs/swagger'])?.name ?? null;
  /** The value of an argument, known when the application is built: literals, and classes of the application. */
  const value = (node, what) => {
    const n = unwrap(node);
    if (ts.isArrowFunction(n) || ts.isFunctionExpression(n) || ts.isMethodDeclaration(n)) {
      throw fail(n, `${what}: a function is not supported here (nest-ultrafast does not carry the application's functions into the build-time run of @nestjs/swagger yet)`);
    }
    if (ts.isArrayLiteralExpression(n)) {
      return n.elements.map((element) => {
        if (ts.isSpreadElement(element) || ts.isOmittedExpression(element)) throw fail(element, `${what}: spread elements and holes are not supported here`);
        return value(element, what);
      });
    }
    if (ts.isObjectLiteralExpression(n)) {
      const out = {};
      for (const property of n.properties) {
        if (ts.isMethodDeclaration(property) || ts.isGetAccessorDeclaration(property) || ts.isSetAccessorDeclaration(property)) {
          throw fail(property, `${what}: a function is not supported here (nest-ultrafast does not carry the application's functions into the build-time run of @nestjs/swagger yet)`);
        }
        if (!ts.isPropertyAssignment(property) && !ts.isShorthandPropertyAssignment(property)) throw fail(property, `${what}: spread properties are not supported here`);
        const key = ts.isIdentifier(property.name) || ts.isStringLiteral(property.name) ? property.name.text : null;
        if (key === null || key === '__proto__') throw fail(property.name, `${what}: computed keys are not supported here`);
        out[key] = value(ts.isPropertyAssignment(property) ? property.initializer : property.name, what);
      }
      return out;
    }
    if (ts.isIdentifier(n)) {
      const declaration = classDeclarationOf(checker, n);
      if (declaration && !isFromPackage(declaration)) return classRef(n, declaration, what);
    }
    const read = literal(project, n);
    if (read instanceof Problem) throw fail(read.node, `${what} must be known when the application is built (the document is computed then): ${read.message}`);
    if (read instanceof FsPathValue || (read && typeof read === 'object' && JSON.stringify(read) === undefined)) throw fail(n, `${what}: a path computed when the application starts is not supported here`);
    return read;
  };
  const classRef = (node, declaration, what) => {
    const name = exportedName(checker, declaration);
    if (name === null) throw fail(node, `${what}: the class \`${declaration.name?.text ?? 'default'}\` is not exported by its file, where the build-time run of @nestjs/swagger reads it`);
    return new ClassRef(declaration.getSourceFile().fileName, name);
  };
  /** Every use of the `const` declared by `declaration` is the argument `index` of `SwaggerModule.<method>()`. */
  const checkUses = (declaration, method, index, what) => {
    if (!ts.isIdentifier(declaration.name)) throw fail(declaration.name, `${what} must be bound to one name here`);
    if (!(declaration.parent.flags & ts.NodeFlags.Const)) throw fail(declaration, `${what} must be a \`const\` here`);
    const symbol = resolveSymbol(checker, declaration.name);
    const scope = ts.findAncestor(declaration, (n) => ts.isBlock(n) || ts.isSourceFile(n));
    const visit = (n) => {
      if (ts.isIdentifier(n) && n !== declaration.name && resolveSymbol(checker, n) === symbol) {
        let use = n;
        while (ts.isParenthesizedExpression(use.parent) || ts.isAsExpression(use.parent) || ts.isNonNullExpression(use.parent)) use = use.parent;
        const call = use.parent;
        const ok = ts.isCallExpression(call) && call.arguments[index] === use && ts.isPropertyAccessExpression(unwrap(call.expression)) &&
          unwrap(call.expression).name.text === method && swaggerName(unwrap(call.expression).expression) === 'SwaggerModule';
        if (!ok) throw fail(n, `${what} is computed when the application is built: the application's code may only pass it to \`SwaggerModule.${method}()\` here (reading or changing it is not supported)`);
      }
      ts.forEachChild(n, visit);
    };
    visit(scope);
  };
  /** The `const` a name stands for, if any: its declaration. */
  const constOf = (node) => {
    const n = unwrap(node);
    if (!ts.isIdentifier(n)) return null;
    const declaration = resolveSymbol(checker, n)?.valueDeclaration;
    return declaration && ts.isVariableDeclaration(declaration) && declaration.initializer ? declaration : null;
  };
  /** `new DocumentBuilder()....build()`: its index in `s.configs`. */
  const config = (node) => {
    const declaration = constOf(node);
    if (declaration) checkUses(declaration, 'createDocument', 1, 'the configuration `DocumentBuilder.build()` returns');
    const chain = unwrap(declaration ? declaration.initializer : node);
    if (s.configOf.has(chain)) {
      // A chain refused once is reported once (it is read as a statement and again as
      // the argument of `createDocument()`).
      if (s.configOf.get(chain) === null) throw BOOT_REPORTED;
      return s.configOf.get(chain);
    }
    s.configOf.set(chain, null);
    const calls = [];
    let n = chain;
    while (ts.isCallExpression(n) && ts.isPropertyAccessExpression(unwrap(n.expression))) {
      const callee = unwrap(n.expression);
      for (const arg of n.arguments) if (ts.isSpreadElement(arg)) throw fail(arg, 'spread arguments are not supported in a `DocumentBuilder` chain');
      calls.unshift({ method: callee.name.text, node: n });
      n = unwrap(callee.expression);
    }
    const isBuilder = ts.isNewExpression(n) && swaggerName(n.expression) === 'DocumentBuilder' && (n.arguments ?? []).length === 0;
    if (!isBuilder || calls.length === 0 || calls.at(-1).method !== 'build' || calls.slice(0, -1).some((c) => c.method === 'build')) {
      throw fail(chain, 'the configuration of `SwaggerModule.createDocument()` must be one chain `new DocumentBuilder().setTitle(...)....build()` here');
    }
    if (calls.at(-1).node.arguments.length > 0) throw fail(calls.at(-1).node, '`build()` takes no arguments');
    const read = calls.slice(0, -1).map(({ method, node: call }) => [method, call.arguments.map((arg) => value(arg, `the arguments of \`DocumentBuilder.${method}()\``))]);
    s.configOf.set(chain, s.configs.length);
    s.configs.push({ calls: read, node: chain });
    return s.configs.length - 1;
  };
  /** `SwaggerModule.createDocument(app, config, options)`: its index in `s.documents`. */
  const document = (call) => {
    if (s.documentOf.has(call)) return s.documentOf.get(call);
    const [app, configNode, options, ...more] = call.arguments;
    if (!app || !configNode || more.length > 0) throw fail(call, '`SwaggerModule.createDocument()` takes the application, the configuration and optionally options here');
    for (const arg of call.arguments) if (ts.isSpreadElement(arg)) throw fail(arg, 'spread arguments are not supported in `SwaggerModule.createDocument()`');
    if (!isNestApplication(checker, app)) throw fail(app, 'the first argument of `SwaggerModule.createDocument()` must be the application `NestFactory.create()` returned');
    const index = s.documents.length;
    s.documentOf.set(call, index);
    s.documents.push({ config: config(configNode), options: options ? value(options, 'the options of `SwaggerModule.createDocument()`') : undefined, node: call });
    return index;
  };
  /** The document argument of `setup()`: `{ index, factory }`. */
  const documentArgument = (node) => {
    const declaration = constOf(node);
    if (declaration) checkUses(declaration, 'setup', 2, 'the OpenAPI document `SwaggerModule.createDocument()` returns');
    let n = unwrap(declaration ? declaration.initializer : node);
    let factory = false;
    if (ts.isArrowFunction(n) && n.parameters.length === 0) {
      factory = true;
      n = ts.isBlock(n.body) ? (n.body.statements.length === 1 && ts.isReturnStatement(n.body.statements[0]) ? unwrap(n.body.statements[0].expression ?? n.body) : n.body) : unwrap(n.body);
    }
    const isCreate = ts.isCallExpression(n) && ts.isPropertyAccessExpression(unwrap(n.expression)) && unwrap(n.expression).name.text === 'createDocument' && swaggerName(unwrap(n.expression).expression) === 'SwaggerModule';
    if (!isCreate) throw fail(node, 'the document of `SwaggerModule.setup()` must be what `SwaggerModule.createDocument()` returns (a `const` of it, the call itself or `() => SwaggerModule.createDocument(...)`) here');
    return { index: document(n), factory };
  };
  /** `app.listen(...)` of Nest's application. */
  const isListen = (node) => ts.isCallExpression(node) && ts.isPropertyAccessExpression(unwrap(node.expression)) &&
    unwrap(node.expression).name.text === 'listen' && isNestApplication(checker, unwrap(node.expression).expression);
  /** The first `app.listen()` call in `node`, outside the functions it defines. */
  const listenIn = (node) => {
    if (isListen(node)) return node;
    if (ts.isFunctionLike(node)) return null;
    return ts.forEachChild(node, listenIn) ?? null;
  };
  /** The application's calls of the function `fn` (by its declaration). */
  const callsOf = (fn) => {
    const named = ts.isFunctionDeclaration(fn) || ts.isMethodDeclaration(fn) ? fn
      : ts.isVariableDeclaration(fn.parent) && fn.parent.initializer === fn ? fn.parent : null;
    if (!named?.name) return [];
    const target = resolveSymbol(checker, named.name);
    const out = [];
    const visit = (n) => {
      if (ts.isCallExpression(n) && resolveSymbol(checker, unwrap(n.expression)) === target) out.push(n);
      ts.forEachChild(n, visit);
    };
    for (const file of project.program.getSourceFiles()) {
      if (!file.isDeclarationFile && !file.fileName.split('\\').join('/').includes('/node_modules/')) visit(file);
    }
    return out;
  };
  /**
   * An `app.listen()` call that runs before `node` does: in a statement before it in a
   * block around it, or the call whose callback holds it; through the calls of the
   * application's functions that hold it (any of them). Null when none is seen.
   */
  const listenBefore = (node, seen = new Set()) => {
    for (let n = node; n.parent; n = n.parent) {
      const parent = n.parent;
      // A named function runs where it is called; a function expression (a callback)
      // runs after the code that makes it, so the search goes on around it.
      if (ts.isFunctionDeclaration(n) || ts.isMethodDeclaration(n) ||
        ((ts.isArrowFunction(n) || ts.isFunctionExpression(n)) && ts.isVariableDeclaration(parent) && parent.initializer === n)) {
        if (seen.has(n)) return null;
        seen.add(n);
        for (const call of callsOf(n)) {
          const listen = listenBefore(call, seen);
          if (listen) return listen;
        }
        return null;
      }
      if (isListen(parent) && parent.arguments.includes(n)) return parent;
      if (ts.isBlock(parent) || ts.isSourceFile(parent) || ts.isModuleBlock(parent) || ts.isCaseClause(parent) || ts.isDefaultClause(parent)) {
        for (const statement of parent.statements) {
          if (statement === n) break;
          const listen = listenIn(statement);
          if (listen) return listen;
        }
      }
    }
    return null;
  };
  /** `SwaggerModule.setup(path, app, document, options)`: its index in `s.setups`. */
  const setup = (call) => {
    if (s.setupOf.has(call)) return s.setupOf.get(call);
    const listen = listenBefore(call);
    if (listen) {
      throw fail(call, `\`SwaggerModule.setup()\` after \`app.listen()\` (${at(listen)}) is not supported: Nest has mounted its router and its 404 handler by then, so Express would put what \`setup()\` registers after them; call it before \`app.listen()\``);
    }
    const [pathNode, app, documentNode, options, ...more] = call.arguments;
    if (!pathNode || !app || !documentNode || more.length > 0) throw fail(call, '`SwaggerModule.setup()` takes a path, the application, the document and optionally options here');
    for (const arg of call.arguments) if (ts.isSpreadElement(arg)) throw fail(arg, 'spread arguments are not supported in `SwaggerModule.setup()`');
    const path = constantString(checker, pathNode);
    if (path === null || !PLAIN_PATH.test(path)) throw fail(pathNode, 'the path of `SwaggerModule.setup()` must be a plain path known when the application is built here (letters, digits, `-`, `.`, `_`, `~` and `/` between segments; no route parameters)');
    if (!isNestApplication(checker, app)) throw fail(app, 'the second argument of `SwaggerModule.setup()` must be the application `NestFactory.create()` returned');
    const { index: doc, factory } = documentArgument(documentNode);
    const read = options ? value(options, 'the options of `SwaggerModule.setup()`') : undefined;
    if (read && typeof read === 'object') {
      for (const key of ['customSwaggerUiPath']) {
        if (Object.hasOwn(read, key)) throw fail(options, `\`${key}\` of \`SwaggerModule.setup()\` is not supported yet: it serves Swagger UI from another directory`);
      }
      for (const key of ['jsonDocumentUrl', 'yamlDocumentUrl']) {
        if (read[key] !== undefined && (typeof read[key] !== 'string' || !PLAIN_PATH.test(read[key]))) throw fail(options, `\`${key}\` of \`SwaggerModule.setup()\` must be a plain path here`);
      }
    }
    const index = s.setups.length;
    s.setupOf.set(call, index);
    s.setups.push({ document: doc, factory, path, options: read, node: call });
    return index;
  };
  return {
    /** The IR of a `SwaggerModule`/`DocumentBuilder` call, or null for another call. */
    call(compiler, node) {
      if (ts.isNewExpression(node)) {
        // `new DocumentBuilder()` outside a chain `config()` read.
        if (swaggerName(node.expression) !== 'DocumentBuilder') return null;
        throw fail(node, 'a `DocumentBuilder` is supported as one chain `new DocumentBuilder()....build()` here, not kept in a variable');
      }
      const callee = unwrap(node.expression);
      let base = callee;
      while (ts.isPropertyAccessExpression(base) || ts.isCallExpression(base) || ts.isNewExpression(base)) base = unwrap(base.expression);
      if (!ts.isIdentifier(base)) return null;
      const name = swaggerName(base);
      const imported = resolveSymbol(checker, base);
      if (name !== null && imported.flags & ts.SymbolFlags.ValueModule) {
        // Refused already, by name, on Fastify (fastify.mjs `readAdapter`).
        const member = base.parent.name.text;
        if (onFastify() && member === 'SwaggerModule') throw BOOT_REPORTED;
        throw fail(node, `\`${base.text}.${member}\` of a namespace import of @nestjs/swagger is not supported in the bootstrap's code: import \`${member}\` by its name`);
      }
      if (name === null) {
        // A `DocumentBuilder` kept in a variable and configured statement by statement.
        const type = checker.getTypeAtLocation(base).getSymbol();
        if (type?.name === 'DocumentBuilder' && (type.declarations ?? []).some((d) => d.getSourceFile().fileName.split('\\').join('/').includes('/node_modules/@nestjs/swagger/'))) {
          throw fail(node, 'a `DocumentBuilder` is supported as one chain `new DocumentBuilder()....build()` here, not kept in a variable');
        }
        return null;
      }
      if (name === 'DocumentBuilder') {
        config(node);
        return { kind: 'undefined' };
      }
      if (name === 'SwaggerModule' && ts.isPropertyAccessExpression(callee) && unwrap(callee.expression) === base) {
        const method = callee.name.text;
        if (method === 'createDocument') {
          const index = document(node);
          return { kind: 'boot', call: { kind: 'swaggerDocument', index }, args: [compiler.expression(node.arguments[0])] };
        }
        if (method === 'setup') {
          const index = setup(node);
          return { kind: 'boot', call: { kind: 'swagger', index }, args: [compiler.expression(node.arguments[1])] };
        }
        throw fail(node, `\`SwaggerModule.${method}()\` is not supported${method === 'loadPluginMetadata' ? ': the metadata of the swc builder is read by the build-time run only through the tsc builder\'s plugin' : ''}`);
      }
      throw fail(node, `\`${name}\` of @nestjs/swagger is not supported in the bootstrap's code`);
    },
  };
}

/**
 * What the build-time run of @nestjs/swagger needs from the bootstrap
 * (./swagger-capture.mjs): the calls in source order, the global prefix to replay, and
 * the nodes to report at.
 */
function swaggerRequest(project, bag, state) {
  const { checker } = project;
  const s = state.swagger;
  const at = (node) => {
    const source = bag.source(node);
    return `${source.file}:${source.line}:${source.column}`;
  };
  const prefixSites = state.prefixSites.map((p) => p.index);
  const last = state.prefixSites.at(-1)?.node;
  let prefix = null;
  if (last) {
    const [prefixNode, optionsNode] = last.arguments;
    const options = optionsNode ? prefixOptions(checker, optionsNode) : undefined;
    prefix = { prefix: constantString(checker, prefixNode), options };
  }
  return {
    prefix,
    configs: s.configs.map((c) => c.calls),
    documents: s.documents.map((d) => ({ config: d.config, options: d.options, node: d.node, at: at(d.node), prefixSites })),
    setups: s.setups.map((x) => ({ document: x.document, factory: x.factory, path: x.path, options: x.options, node: x.node, at: at(x.node), prefixSites })),
  };
}

/** `{ exclude: [...] }` of `app.setGlobalPrefix()` as written (read by `readGlobalPrefix` already). */
function prefixOptions(checker, node) {
  const options = unwrap(node);
  const out = {};
  for (const property of options.properties) {
    const list = unwrap(property.initializer);
    out.exclude = list.elements.map((element) => {
      const n = unwrap(element);
      const path = constantString(checker, n);
      if (path !== null) return path;
      const entry = {};
      for (const p of n.properties) {
        if (p.name.text === 'path') entry.path = constantString(checker, p.initializer);
        else entry.method = new RequestMethodRef(unwrap(p.initializer).name.text);
      }
      return entry;
    });
  }
  return out;
}

const CAUGHT_HELP =
  "call it outside the `try` (a `catch` and a `finally` see it), or keep Nest's default `abortOnError: true` for a method of the application, under which Nest's `ExceptionsZone` ends the process with status 1 at the throw, before any `catch` runs, as the binary does";

/**
 * A `try` (with a `catch` or a `finally`) around a call whose refusal at startup stands
 * for a throw of Node (`sites`, from the boot registry's `throwing`): directly, or
 * through functions of the application that reach it (`helpers`: the bootstrap's
 * compiled functions; the entry file is read whole). Nest's `ExceptionsZone` rethrows
 * what a method of the application throws under `abortOnError: false`, and code that
 * runs outside it (the Express instance's methods, `json(options)` before `app.use()`)
 * throws to the application whatever `abortOnError` is: the `catch` gets the error. The
 * binary refuses such a value when it starts instead, and no `catch` gets its refusal:
 * the form is refused here, at each call inside the `try`.
 */
function checkCaughtRefusals(project, bag, sites, helpers) {
  if (sites.length === 0) return;
  const { checker, entryFile } = project;
  const isFunction = (n) => ts.isFunctionDeclaration(n) || ts.isMethodDeclaration(n) || ts.isArrowFunction(n) || ts.isFunctionExpression(n);
  // A helper is known by its declaration: `const f = () => ...` by the variable.
  const declarationOf = (fn) => ((ts.isArrowFunction(fn) || ts.isFunctionExpression(fn)) && ts.isVariableDeclaration(fn.parent) ? fn.parent : fn);
  const calleeOf = (call) => {
    const callee = unwrap(call.expression);
    if (!ts.isIdentifier(callee) && !ts.isPropertyAccessExpression(callee)) return null;
    return resolveSymbol(checker, callee)?.valueDeclaration ?? null;
  };
  // The functions whose call may end in such a refusal (-> the site it reaches): those
  // around a site, then the helpers that call one, until none is added.
  const reaching = new Map();
  for (const site of sites) {
    for (let n = site.node.parent; n; n = n.parent) {
      if (isFunction(n) && !reaching.has(declarationOf(n))) reaching.set(declarationOf(n), site);
    }
  }
  const reachedBy = (root) => {
    let found = null;
    const visit = (n) => {
      if (found) return;
      if (ts.isCallExpression(n)) found = reaching.get(calleeOf(n)) ?? null;
      if (!found) ts.forEachChild(n, visit);
    };
    visit(root);
    return found;
  };
  for (let added = true; added; ) {
    added = false;
    for (const helper of helpers) {
      if (reaching.has(helper)) continue;
      const site = reachedBy(helper);
      if (site) {
        reaching.set(helper, site);
        added = true;
      }
    }
  }
  const direct = new Map(sites.map((site) => [site.node, site]));
  const reported = new Set();
  const report = (n, site) => {
    if (reported.has(n)) return;
    reported.add(n);
    const subject = n === site.node ? `${site.what} inside a \`try\`` : `a call inside a \`try\` that reaches ${site.what} (${site.at})`;
    const how = site.zoned
      ? `under \`abortOnError: false\`, Nest's \`ExceptionsZone\` rethrows what ${site.why} to the application`
      : `${site.what} runs outside Nest's \`ExceptionsZone\`, so what ${site.why} reaches the application`;
    bag.at(n, Code.BOOTSTRAP, `${subject} is not supported: ${how}, and its \`catch\` or \`finally\` gets it, while nest-ultrafast refuses such a value when the binary starts, a refusal no \`catch\` gets`, { help: CAUGHT_HELP });
  };
  const inRegion = (region) => {
    const visit = (n) => {
      const site = direct.get(n) ?? (ts.isCallExpression(n) ? reaching.get(calleeOf(n)) : undefined);
      if (site) report(n, site);
      ts.forEachChild(n, visit);
    };
    visit(region);
  };
  const visitTries = (n) => {
    if (ts.isTryStatement(n)) {
      if (n.catchClause || n.finallyBlock) inRegion(n.tryBlock);
      if (n.catchClause && n.finallyBlock) inRegion(n.catchClause.block);
    }
    ts.forEachChild(n, visitTries);
  };
  visitTries(entryFile);
  for (const helper of helpers) if (helper.getSourceFile() !== entryFile) visitTries(helper);
}

/** `@Injectable({ scope })`: a provider with an explicit scope. */
function scopedProvider(declaration) {
  return (ts.getDecorators(declaration) ?? []).some((decorator) => {
    const call = decorator.expression;
    return ts.isCallExpression(call) && call.arguments.some((arg) => ts.isObjectLiteralExpression(arg) && arg.properties.some((p) => p.name && p.name.getText() === 'scope'));
  });
}

/**
 * The application's own logger with `bufferLogs`: the buffer then replays Nest's
 * `InstanceLoader` lines into it, whose order nest-ultrafast reproduces for one module
 * only (located at `app.useLogger()`).
 */
export function checkAppLogger(bootstrap, modules, bag) {
  if (!bootstrap.appLogger || !bootstrap.bufferLogs || modules.length <= 1) return;
  bag.at(bootstrap.appLogger, Code.BOOTSTRAP, `the application's own logger with \`bufferLogs: true\` in an application of ${modules.length} modules is not supported: the buffer replays Nest's \`InstanceLoader\` lines into it, one per module in the order Nest's injector settles each module's promises, which nest-ultrafast does not reproduce (one module only)`, {
    help: 'without `bufferLogs`, Nest writes those lines with its default logger before `app.useLogger()` runs, and the application\'s logger gets Nest\'s lines from `app.listen()` on (`RoutesResolver`, `RouterExplorer`, `NestApplication`)',
  });
}

/**
 * Whether `node`'s declared type is Nest's standalone application context
 * (`INestApplicationContext`: what `NestFactory.createApplicationContext()` and
 * `app.select()` return), not the HTTP application.
 */
function isContextType(checker, node) {
  const type = checker.getNonNullableType(checker.getTypeAtLocation(node));
  const symbol = type.aliasSymbol ?? type.getSymbol();
  return symbol?.name === 'INestApplicationContext' && isNestApplication(checker, node);
}

/** Whether `declaration` is a class decorated with `@Module()` of @nestjs/common. */
function isModuleClass(checker, declaration) {
  return (ts.getDecorators(declaration) ?? []).some((decorator) => {
    const call = decorator.expression;
    return ts.isCallExpression(call) && packageExport(checker, unwrap(call.expression), ['@nestjs/common'])?.name === 'Module';
  });
}

/** `new ExpressAdapter()` of @nestjs/platform-express without arguments: Nest's default adapter. */
function isExpressAdapter(checker, node) {
  node = unwrap(node);
  return ts.isNewExpression(node) && (node.arguments?.length ?? 0) === 0 && packageExport(checker, unwrap(node.expression), ['@nestjs/platform-express'])?.name === 'ExpressAdapter';
}

/**
 * The modules `app.select()` of a standalone application context selects, once the
 * module graph is read (`moduleOf`, collect.mjs): each select's boot call gets the
 * module class Nest's `UnknownModuleException` names when no module of the container is
 * that module (a class imported only as a dynamic module, or not at all).
 */
export function resolveContext(bootstrap, moduleOf, bag) {
  for (const record of bootstrap.selects ?? []) {
    const module = moduleOf(record.key);
    record.moduleId = module?.id ?? null;
    if (module) continue;
    if (record.dynamic) {
      bag.at(record.node, Code.BOOTSTRAP, `\`app.select(${record.name})\` selects a dynamic module that no module of the application imports: Nest throws its \`UnknownModuleException\` there, naming the dynamic module's class, which nest-ultrafast does not work out`, { help: CONTEXT_HELP });
      continue;
    }
    record.ir.missing = record.name;
  }
}

/**
 * The ids of the classes `app.get()` reads, once the application's classes are known
 * (`providers` and `controllers` of the IR): `bootstrap.providers`, in the IR's shape.
 * A class no module provides is the error Nest throws, located; on a standalone
 * application context, where it throws at run time (`missing`). `modules` are the IR's
 * modules, for `{ strict: true }` (after `resolveContext`).
 */
export function appGetProviders(bootstrap, providers, controllers, bag, modules = []) {
  const out = [];
  for (const get of bootstrap.appGets ?? []) {
    // `{ strict: true }`: the module of the context it is called on. The root context's
    // is Nest's own `InternalCoreModule` (the container's first module), which provides
    // nothing of the application: there, it throws.
    let strict = {};
    if (get.strict?.root) strict = { missing: true };
    else if (get.strict?.select) {
      const id = get.strict.select.moduleId;
      // A select that throws: the `get()` on what it returns never runs.
      strict = id ? { strictModule: id } : { missing: true };
    }
    if (get.declaration) {
      const at = bag.source(get.declaration.name);
      const same = (entry) => entry.source.file === at.file && entry.source.line === at.line && entry.source.column === at.column;
      const found = providers.find(same) ?? controllers.find(same);
      if (!found && bootstrap.context) {
        out.push({ ...get.ir, token: { kind: 'class', id: '', name: get.ir.token.name }, missing: true });
        continue;
      }
      if (!found) {
        bag.at(get.call, Code.WIRING, `Nest could not find ${get.ir.token.name} element (this provider does not exist in the current context)`, {
          help: `\`app.get(${get.ir.name})\` throws in Nest: no module of the application provides \`${get.ir.token.name}\` (${bag.relative(get.declaration.getSourceFile().fileName)})`,
        });
        continue;
      }
      out.push({ ...get.ir, token: { kind: 'class', id: found.id, name: found.name }, ...strict });
    } else {
      out.push({ ...get.ir, ...strict });
    }
  }
  return out;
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

/**
 * Whether `app.listen()`'s first argument is an options object by its type. The type of a
 * call of a generic method (`config.get('PORT')`) is only what `listen()` asks for: what it
 * returns is read when the application starts, and the runtime refuses an object then.
 */
function isListenOptions(checker, node) {
  node = unwrap(node);
  if (ts.isCallExpression(node)) {
    const declaration = checker.getResolvedSignature(node)?.getDeclaration();
    const signature = declaration && checker.getSignatureFromDeclaration(declaration);
    if (signature && !(checker.getReturnTypeOfSignature(signature).flags & ts.TypeFlags.Object)) return false;
  }
  return Boolean(checker.getTypeAtLocation(node).flags & ts.TypeFlags.Object);
}

const PORT_HELP =
  'the host may be a string or `process.env.NAME` (alone, `?? \'host\'` or `|| \'host\'`); the port may be a number, `process.env.NAME` (alone, `?? number` or `|| number`, the number may be a string such as `\'3000\'`), `process.env.NAME ?? number` or `|| number` inside `Number(...)` or `parseInt(..., 10)`, or a `const` holding one of these; either may also be computed by the bootstrap from what `app.get(ConfigService)` returns (`config.get(\'PORT\')`, `config.get<number>(\'PORT\', 3000)`, `config.getOrThrow(\'app.port\')`), with the operators, templates and `Number()`/`String()`/`parseInt()` of the supported subset';

function readPort(context, listen, bag, code) {
  const [arg, host, ...rest] = listen.arguments;
  const callback = [host, ...rest].find((node) => node && (ts.isArrowFunction(unwrap(node)) || ts.isFunctionExpression(unwrap(node))));
  if (callback) {
    bag.at(callback, Code.BOOTSTRAP, 'a callback of `app.listen()` is not supported yet: write its statements after `await app.listen()`', { help: PORT_HELP });
    return null;
  }
  if (!arg || rest.length > 0) {
    bag.at(listen, Code.BOOTSTRAP, '`app.listen()` takes exactly a port here', { help: PORT_HELP });
    return null;
  }
  const port = portOf(context, arg, bag, new Set());
  // Computed by the bootstrap (`config.get('PORT')`): Node's `server.listen()` reads the
  // value when the binary starts.
  if (port === undefined && code) {
    const value = code.tryValue(arg);
    if (value) return { kind: 'value', value };
  }
  if (port === undefined) bag.at(arg, Code.BOOTSTRAP, 'the port must be a number or `process.env.NAME` (with a number as default) here', { help: PORT_HELP });
  if (!port) return null;
  const { withDefault, ...ir } = port;
  void withDefault;
  return ir;
}

/**
 * The host of `app.listen(port, host)`, in the LIR's shape: a string known when the
 * application is built, or `process.env.NAME` alone or with a string default (a
 * `const` of one of these). Null without one, or after a diagnostic.
 */
function readHost(context, listen, bag, code) {
  const [, host] = listen.arguments;
  if (!host) return null;
  let read = hostOf(context, host, new Set());
  if (!read && code) {
    const value = code.tryValue(host);
    if (value) read = { kind: 'value', value };
  }
  if (!read) {
    bag.at(host, Code.BOOTSTRAP, 'the host must be a string or `process.env.NAME` (with a string as default) here', { help: PORT_HELP });
    return null;
  }
  return read;
}

function hostOf(context, node, seen) {
  const { checker, program } = context.project;
  node = unwrap(node);
  const fixed = constantString(checker, node);
  if (fixed !== null) return { kind: 'fixed', value: fixed };
  if (ts.isIdentifier(node)) {
    const found = context.pure.get(resolveSymbol(checker, node));
    if (!found || seen.has(found.declaration)) return null;
    seen.add(found.declaration);
    return hostOf(context, found.declaration.initializer, seen);
  }
  const name = processEnvName(checker, program, node);
  if (name !== null) return { kind: 'env', name, default: null, emptyFallsBack: false };
  if (
    ts.isBinaryExpression(node) &&
    (node.operatorToken.kind === ts.SyntaxKind.QuestionQuestionToken || node.operatorToken.kind === ts.SyntaxKind.BarBarToken)
  ) {
    const env = processEnvName(checker, program, node.left);
    const fallback = constantString(checker, node.right);
    if (env === null || fallback === null) return null;
    return { kind: 'env', name: env, default: fallback, emptyFallsBack: node.operatorToken.kind === ts.SyntaxKind.BarBarToken };
  }
  return null;
}

/**
 * The port an expression gives `app.listen()`: `{ kind: 'fixed', value }` or
 * `{ kind: 'env', name, default, fallback }` (`default` 0 without one: Node's
 * `listen(undefined)` takes a free port, as `listen(0)` does). `Number(x)` and
 * `parseInt(x, 10)` around one give the same port for every value a variable can
 * hold that the binary accepts (decimal digits); it refuses the others at startup.
 * Undefined when the form is not supported, null after a diagnostic.
 */
function portOf(context, node, bag, seen) {
  const { checker, program } = context.project;
  node = unwrap(node);
  if (ts.isNumericLiteral(node)) return fixedPort(node, bag);
  if (ts.isIdentifier(node)) {
    const found = context.pure.get(resolveSymbol(checker, node));
    if (!found || seen.has(found.declaration)) return undefined;
    seen.add(found.declaration);
    return portOf(context, found.declaration.initializer, bag, seen);
  }
  if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && isDefaultLibrary(program, resolveSymbol(checker, node.expression))) {
    const [value, radix, ...rest] = node.arguments;
    const name = node.expression.text;
    const radixTen = !radix || (name === 'parseInt' && ts.isNumericLiteral(unwrap(radix)) && Number(unwrap(radix).text) === 10);
    if (!['Number', 'parseInt'].includes(name) || !value || !radixTen || rest.length > 0) return undefined;
    const inner = portOf(context, value, bag, seen);
    // `Number(undefined)` is NaN, which Node refuses, not a free port: a variable
    // needs its default inside the call.
    if (inner?.kind === 'env' && !inner.withDefault) return undefined;
    return inner;
  }
  const envName = processEnvName(checker, program, node);
  if (envName !== null) return { kind: 'env', name: envName, default: 0, fallback: 'nullish', withDefault: false };
  if (
    ts.isBinaryExpression(node) &&
    (node.operatorToken.kind === ts.SyntaxKind.QuestionQuestionToken || node.operatorToken.kind === ts.SyntaxKind.BarBarToken)
  ) {
    const name = processEnvName(checker, program, node.left);
    const fallback = constantPort(context, node.right, bag);
    if (name === null || fallback === undefined) return undefined;
    if (fallback === null) return null;
    return { kind: 'env', name, default: fallback, fallback: node.operatorToken.kind === ts.SyntaxKind.QuestionQuestionToken ? 'nullish' : 'falsy', withDefault: true };
  }
  return undefined;
}

/**
 * The default of `process.env.NAME ?? x`: a number, a string of decimal digits (Node
 * listens on the number), or a `const` of one. Undefined when it is none of these,
 * null after a diagnostic.
 */
function constantPort(context, node, bag) {
  const { checker } = context.project;
  node = unwrap(node);
  if (ts.isIdentifier(node)) {
    const found = context.pure.get(resolveSymbol(checker, node));
    return found ? constantPort(context, found.declaration.initializer, bag) : undefined;
  }
  if (ts.isNumericLiteral(node)) return fixedPort(node, bag)?.value ?? null;
  if ((ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) && /^\d{1,5}$/.test(node.text)) {
    const value = Number(node.text);
    if (value > 65535) {
      bag.at(node, Code.BOOTSTRAP, `${node.text} is not a TCP port`);
      return null;
    }
    return value;
  }
  return undefined;
}

function fixedPort(literal, bag) {
  const value = Number(literal.text);
  if (!Number.isInteger(value) || value < 0 || value > 65535) {
    bag.at(literal, Code.BOOTSTRAP, `${literal.text} is not a TCP port`);
    return null;
  }
  return { kind: 'fixed', value };
}

/** `process.env.PORT` or `process.env['PORT']` of Node's `process` → 'PORT', else null. */
function processEnvName(checker, program, node) {
  node = unwrap(node);
  const isProcessEnv = (expression) =>
    ts.isPropertyAccessExpression(expression) &&
    !expression.questionDotToken &&
    expression.name.text === 'env' &&
    isNodeProcess(checker, program, expression.expression);
  if (ts.isPropertyAccessExpression(node) && !node.questionDotToken && isProcessEnv(node.expression)) return node.name.text;
  if (
    ts.isElementAccessExpression(node) &&
    !node.questionDotToken &&
    isProcessEnv(node.expression) &&
    (ts.isStringLiteral(node.argumentExpression) || ts.isNoSubstitutionTemplateLiteral(node.argumentExpression))
  ) {
    return node.argumentExpression.text;
  }
  return null;
}

function firstLine(node) {
  const text = node.getText().split('\n')[0].trim();
  return text.length > 60 ? `${text.slice(0, 57)}...` : text;
}
