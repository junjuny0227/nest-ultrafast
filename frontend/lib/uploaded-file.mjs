// `@UploadedFile()` and `@UploadedFiles()` where the application itself sets `request.file`
// or `request.files` (a guard, a middleware, `createParamDecorator()`): Nest reads the
// request's property when it calls the handler, so it gives the handler that value; the
// binary gives it what an upload interceptor stored. The two are refused together, at the
// assignment.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { filesNodeLoads } from './handler.mjs';
import { packageExport } from './symbols.mjs';
import { unwrap } from './packages/values.mjs';

const DECORATORS = new Map([['file', 'UploadedFile'], ['files', 'UploadedFiles']]);
const REQUESTS = new Set(['Request', 'FastifyRequest', 'IncomingMessage']);
const HELP = 'read the value with `@Req()` or a decorator made with `createParamDecorator()`, or keep it under a name of its own (`request.avatar`)';

export function checkUploadedFileWrites(project, bag) {
  const { checker } = project;
  const used = new Set();
  const writes = [];
  const visit = (node) => {
    if (ts.isDecorator(node)) {
      const callee = ts.isCallExpression(node.expression) ? node.expression.expression : node.expression;
      const name = packageExport(checker, callee, ['@nestjs/common'])?.name;
      if (name === 'UploadedFile' || name === 'UploadedFiles') used.add(name);
    }
    const target = assigned(node);
    if (target) {
      const name = ts.isPropertyAccessExpression(target) ? target.name.text : ts.isStringLiteralLike(target.argumentExpression) ? target.argumentExpression.text : null;
      if (DECORATORS.has(name) && mayBeRequest(checker, target.expression)) writes.push({ target, decorator: DECORATORS.get(name) });
    }
    ts.forEachChild(node, visit);
  };
  filesNodeLoads(project).forEach(visit);
  for (const { target, decorator } of writes) {
    if (!used.has(decorator)) continue;
    bag.at(target, Code.HANDLER_BODY, `assigning \`${target.getText()}\` is not supported in an application that uses \`@${decorator}()\`: set on the request, it is what Nest gives the handler, and nest-ultrafast reads only what an upload interceptor stored`, { help: HELP });
  }
}

/** The member an assignment, `++` or `--` writes, or null (patterns do not compile). */
function assigned(node) {
  let target = null;
  if (ts.isBinaryExpression(node) && node.operatorToken.kind >= ts.SyntaxKind.FirstAssignment && node.operatorToken.kind <= ts.SyntaxKind.LastAssignment) target = unwrap(node.left);
  else if ((ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) && [ts.SyntaxKind.PlusPlusToken, ts.SyntaxKind.MinusMinusToken].includes(node.operator)) target = unwrap(node.operand);
  return target && (ts.isPropertyAccessExpression(target) || ts.isElementAccessExpression(target)) ? target : null;
}

/** Whether `node` can be the request: by where it comes from, then by its type. */
function mayBeRequest(checker, node) {
  node = unwrap(node);
  if (node.kind === ts.SyntaxKind.ThisKeyword || ts.isObjectLiteralExpression(node) || ts.isNewExpression(node)) return false;
  if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && node.expression.name.text === 'getRequest') return true;
  const declaration = ts.isIdentifier(node) ? checker.getSymbolAtLocation(node)?.valueDeclaration : null;
  if (declaration && ts.isVariableDeclaration(declaration) && declaration.initializer && ts.getCombinedNodeFlags(declaration) & ts.NodeFlags.Const) return mayBeRequest(checker, declaration.initializer);
  const type = checker.getTypeAtLocation(node);
  if (type.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown) || isRequestType(checker, type)) return true;
  // An interface of the application says nothing about what a caller passes.
  return !type.isClass() && (ts.isPropertyAccessExpression(node) || Boolean(declaration && ts.isParameter(declaration)));
}

function isRequestType(checker, type) {
  if (type.isUnionOrIntersection()) return type.types.some((part) => isRequestType(checker, part));
  return REQUESTS.has(type.symbol?.name) || (type.isClassOrInterface() && checker.getBaseTypes(type).some((base) => isRequestType(checker, base)));
}
