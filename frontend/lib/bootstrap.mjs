// The entry file: `async function bootstrap() { const app = await NestFactory.create(M);
// await app.listen(port); }` followed by `bootstrap();`, `void bootstrap();` or (in an ES
// module) `await bootstrap();`. The function may also be a `const` of an async arrow
// function, exported, or imported from another file of the application; the entry file
// and the function may declare `const`s of literals and `process.env` reads (pure
// values, see `isPure`), which the listen port and the statements after
// `app.listen()` may read.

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
  autoFlushLogs: [true, "Nest's startup log is not reproduced, so there is nothing to buffer"],
  bodyParser: [true, 'the JSON and urlencoded body parsers always run'],
  forceCloseConnections: [false, 'busy connections always get to finish their response'],
  preview: [false, 'preview mode (no providers created) is not reproduced'],
  rawBody: [false, 'the raw request body (`req.rawBody`) is not kept'],
  return503OnClosing: [false, 'requests while closing are answered as usual'],
  snapshot: [false, 'the graph snapshot is not recorded'],
};
/**
 * Options accepted with either value, and why both behave the same in the binary.
 */
const EITHER_VALUE = {
  // A failed start ends the process with status 1 either way: Nest logs the error
  // and exits (`true`), or rethrows it and `bootstrap()`'s rejection is unhandled
  // (`false`). nest-ultrafast prints its own line about the error in both cases.
  abortOnError: true,
  // Only Nest's own logger lines are buffered, and the binary writes those in its own
  // form, on stderr (docs/diagnostics.md#known-differences).
  bufferLogs: true,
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
  "`NestFactory.create(AppModule, options)` supports `instrument: ObserveInstrument` (@nestjs/observe), `abortOnError` and `bufferLogs` (`true` or `false`) `cors` (`true`, `false` or the options of `app.enableCors()`) and Nest's default values of `autoFlushLogs` (true), `bodyParser` (true), `forceCloseConnections` (false), `preview` (false), `rawBody` (false), `return503OnClosing` (false) and `snapshot` (false)";

/** @returns {{ rootModule: ts.ClassDeclaration, port: object, source: object } | null} */
export function readBootstrap(project, bag) {
  const { checker, entryFile } = project;
  const context = { project, pure: new Map(), functions: new Map() };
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
  return read && startFailure ? { ...read, startFailure } : read;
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
  for (const declaration of statement.declarationList.declarations) {
    if (!ts.isIdentifier(declaration.name) || !declaration.initializer) return false;
    const init = unwrap(declaration.initializer);
    if ((ts.isArrowFunction(init) || ts.isFunctionExpression(init)) && ts.isBlock(init.body)) {
      functions.push([resolveSymbol(checker, declaration.name), init]);
    } else if (!isPure(context, init)) {
      return false;
    }
  }
  for (const [symbol, fn] of functions) context.functions.set(symbol, fn);
  recordPure(context, statement);
  return true;
}

/** Records the pure `const`s a statement declares (functions aside). */
function recordPure(context, statement) {
  const { checker } = context.project;
  for (const declaration of statement.declarationList.declarations) {
    const init = unwrap(declaration.initializer);
    if (ts.isArrowFunction(init) || ts.isFunctionExpression(init)) continue;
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
  'the `.catch()` handler of `bootstrap()` may take the error, run `console.error(...)` or `console.warn(...)` (their arguments read no more than the error, literals and `const`s) and `process.exitCode = n`, and must end with `process.exit()` or `process.exit(n)`; the binary writes its own line about the failed start on stderr';

/**
 * `bootstrap().catch(handler)` whose handler ends with `process.exit()`: `{ status }`,
 * the status the process ends with. Its `console.error()`/`console.warn()` lines go to
 * stderr, where the binary writes its own line instead. A handler that does not exit
 * is not supported: whether Node then ends, and when, depends on what the failed start
 * left open (a port in use, a pipe `listen()` opened for a port that is not a number).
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
        return ok ? { status: code } : null;
      }
      // `console.error(...)` and `console.warn(...)` write to stderr.
      if (['error', 'warn'].includes(name.text) && isNodeConsole(checker, program, receiver)) {
        const unsafe = expression.arguments.find((arg) => !readsOnly(context, arg, errorSymbol));
        if (unsafe) {
          bag.at(unsafe, Code.BOOTSTRAP, `this argument of \`console.${name.text}()\` is not supported in the \`.catch()\` handler: it may run code`, { help: CATCH_HELP });
          ok = false;
        }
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

/**
 * An expression that reads only the handler's error, literals and `const`s, through
 * property reads, templates and operators: evaluating it runs no code of the
 * application (a getter of the error aside).
 */
function readsOnly(context, node, errorSymbol) {
  const { checker } = context.project;
  let ok = true;
  const visit = (n) => {
    if (!ok) return;
    if (ts.isCallExpression(n) || ts.isNewExpression(n) || ts.isTaggedTemplateExpression(n) || ts.isAwaitExpression(n) || ts.isFunctionLike(n)) {
      ok = false;
      return;
    }
    if (ts.isBinaryExpression(n) && n.operatorToken.kind >= ts.SyntaxKind.FirstAssignment && n.operatorToken.kind <= ts.SyntaxKind.LastAssignment) {
      ok = false;
      return;
    }
    if ((ts.isPrefixUnaryExpression(n) || ts.isPostfixUnaryExpression(n)) && [ts.SyntaxKind.PlusPlusToken, ts.SyntaxKind.MinusMinusToken].includes(n.operator)) {
      ok = false;
      return;
    }
    if (ts.isIdentifier(n) && !(ts.isPropertyAccessExpression(n.parent) && n.parent.name === n)) {
      const symbol = resolveSymbol(checker, n);
      if (symbol !== errorSymbol && !context.pure.has(symbol) && n.text !== 'undefined') ok = false;
      return;
    }
    ts.forEachChild(n, visit);
  };
  visit(node);
  return ok;
}

/** What a statement of the entry file does that nest-ultrafast does not run, if known. */
function entryStatementReason(checker, statement) {
  const call = firstCall(statement);
  if (call && ts.isPropertyAccessExpression(call.expression) && ts.isIdentifier(call.expression.expression) && call.expression.expression.text === 'process') {
    return `\`process.${call.expression.name.text}(...)\` is not supported: the binary has no \`process\` events (\`unhandledRejection\`, \`uncaughtException\`, signals other than \`app.enableShutdownHooks()\`'s), so the handler would never run`;
  }
  const created = firstNew(statement);
  if (created && ts.isIdentifier(created.expression) && packageExport(checker, created.expression, ['@nestjs/common'])?.name === 'Logger') {
    return '`new Logger(...)` is not supported yet: the binary writes Nest\'s logger lines in its own form (docs/diagnostics.md#known-differences)';
  }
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
  // One list of signal names per `app.enableShutdownHooks()` call (empty: Nest's default).
  const shutdownHooks = [];
  // `NestFactory.create(M, { instrument })`: the package's instrument.
  let instrument = null;
  // `app.listen(port, host)`
  let host = null;
  // `NestFactory.create(M, { cors })` or `app.enableCors(options)`, and where it was set.
  let cors = null;
  // Where diagnostics about the whole function go: its name, or the function itself.
  const named = bootstrap.name ?? (ts.isVariableDeclaration(bootstrap.parent) ? bootstrap.parent.name : bootstrap);

  for (const [index, statement] of statements.entries()) {
    const create = !appSymbol && nestFactoryCreate(checker, statement);
    if (create) {
      appSymbol = resolveSymbol(checker, create.name);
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
      port = readPort(context, listen, bag);
      if (port) host = readHost(context, listen, bag);
      // What follows `await app.listen()` runs once the server listens, with the
      // `const`s it reads (pure, so computing them there gives the same values).
      const esm = isEsmFile(project.program, bootstrap.getSourceFile());
      const tail = statements.slice(index + 1);
      const hoisted = hoistedConsts(context, tail, bag);
      if (hoisted) afterListen = compileBootstrapTail(project, [...hoisted, ...tail], appSymbol, bag, { esm }) ?? [];
      break;
    }
    const call = appSymbol && !port && appCall(checker, statement, appSymbol);
    if (call?.name === 'setGlobalPrefix') {
      const read = readGlobalPrefix(checker, call.call, bag);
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
        cors = options ? readCorsOptions(context, options, bag) : corsDefaults();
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
    const [at, message, help] = bodyStatementProblem(project, statement, appSymbol);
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
  engine: 'view engines are not supported',
  setBaseViewsDir: 'view engines are not supported',
  setViewEngine: 'view engines are not supported',
  get: '`app.get()` of a provider in the bootstrap is not supported yet',
  resolve: '`app.resolve()` of a provider in the bootstrap is not supported yet',
  select: '`app.select()` of a module in the bootstrap is not supported yet',
  useLogger: '`app.useLogger()` is not supported yet: the binary writes Nest\'s logger lines in its own form (docs/diagnostics.md#known-differences)',
  flushLogs: 'the binary writes Nest\'s logger lines in its own form, so there is no buffer to flush',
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
  register: 'Fastify plugins (`app.register()`) are not supported: nest-ultrafast reproduces Nest on Express',
  init: '`app.init()` before `app.listen()` is not supported yet',
  close: '`app.close()` in the bootstrap is not supported yet',
};

/**
 * Where and why a statement of the bootstrap function is not supported: the statement,
 * the message (`` `<its first line>` is not supported yet ``) and a help that says
 * what the statement does that nest-ultrafast does not reproduce, when that is known.
 */
function bodyStatementProblem(project, statement, appSymbol) {
  const { checker } = project;
  let reason = null;
  const visit = (node) => {
    if (reason) return;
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
        reason = `\`${swagger.name}\` of @nestjs/swagger is not supported yet`;
        return;
      }
      if (ts.isPropertyAccessExpression(node.expression) && isNodeProcess(checker, project.program, node.expression.expression)) {
        const name = node.expression.name.text;
        reason = ['on', 'once', 'addListener'].includes(name)
          ? `\`process.${name}(...)\` is not supported: the binary has no \`process\` events, so the handler would never run`
          : `\`process.${name}()\` is not supported yet`;
        return;
      }
      if (ts.isNewExpression(node) && ts.isIdentifier(node.expression) && packageExport(checker, node.expression, ['@nestjs/common'])?.name === 'Logger') {
        reason = '`new Logger(...)` is not supported yet in the bootstrap: the binary writes Nest\'s logger lines in its own form (docs/diagnostics.md#known-differences)';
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
  let cors = null;
  let ok = true;
  for (const { key, keyNode, node: valueNode } of entries) {
    if (key === 'cors') {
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
    } else if (Object.hasOwn(EITHER_VALUE, key)) {
      const value = literal(project, valueNode);
      if (value instanceof Problem || typeof value !== 'boolean') {
        ok = fail(valueNode, `\`${key}\` of \`NestFactory.create()\` must be \`true\` or \`false\` here`) ?? false;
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
  return ok ? { instrument, cors } : null;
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
  if (prefix === null) return fail(prefixNode, 'the global prefix must be known when the application is built here: a string, or an expression of literals and `const`s of them (not `process.env`)');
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

const PORT_HELP =
  'the host may be a string or `process.env.NAME` (alone, `?? \'host\'` or `|| \'host\'`); the port may be a number, `process.env.NAME` (alone, `?? number` or `|| number`, the number may be a string such as `\'3000\'`), `process.env.NAME ?? number` or `|| number` inside `Number(...)` or `parseInt(..., 10)`, or a `const` holding one of these';

function readPort(context, listen, bag) {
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
function readHost(context, listen, bag) {
  const [, host] = listen.arguments;
  if (!host) return null;
  const read = hostOf(context, host, new Set());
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
