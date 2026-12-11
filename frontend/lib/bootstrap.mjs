// The entry file: `async function bootstrap() { const app = await NestFactory.create(M);
// await app.listen(port); }` followed by `bootstrap();`, `void bootstrap();` or (in an ES
// module) `await bootstrap();`.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { classDeclarationOf, isFromPackage, packageExport, resolveSymbol } from './symbols.mjs';

const UNSUPPORTED_HELP = 'only `NestFactory.create(AppModule)` and `app.listen(port)` are supported in bootstrap yet';

/** @returns {{ rootModule: ts.ClassDeclaration, port: object, source: object } | null} */
export function readBootstrap({ checker, entryFile }, bag) {
  const functions = new Map();
  let invoked = null;

  for (const statement of entryFile.statements) {
    if (ts.isImportDeclaration(statement)) continue;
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
  return readBootstrapBody(checker, bootstrap, bag);
}

/** `f()`, `void f()` or `await f()` with no arguments. */
function invocation(expression) {
  const inner = ts.isVoidExpression(expression) || ts.isAwaitExpression(expression) ? expression.expression : expression;
  return ts.isCallExpression(inner) && ts.isIdentifier(inner.expression) && inner.arguments.length === 0
    ? inner
    : null;
}

function readBootstrapBody(checker, bootstrap, bag) {
  let appSymbol = null;
  let rootModule = null;
  let port = null;

  for (const statement of bootstrap.body.statements) {
    const create = !appSymbol && nestFactoryCreate(checker, statement);
    if (create) {
      appSymbol = resolveSymbol(checker, create.name);
      if (create.call.arguments.length !== 1) {
        bag.at(create.call, Code.BOOTSTRAP, 'options to `NestFactory.create()` are not supported yet', {
          help: UNSUPPORTED_HELP,
        });
        continue;
      }
      const moduleArg = create.call.arguments[0];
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
  return { rootModule, port, source: bag.source(bootstrap) };
}

/** `const app = await NestFactory.create(...)` */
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
  return factory?.name === 'NestFactory' ? { name: declaration.name, call } : null;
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
