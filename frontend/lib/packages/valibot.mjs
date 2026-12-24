// valibot 1 (M21): the schemas Nest's Standard Schema pipe and serializer validate with,
// read at build time as a static tree (crates/nest-ultrafast-runtime/src/packages/
// valibot.rs validates with it, with valibot's own messages).
//
// The subset: `v.object({ ... })` (an array is taken as an object, as valibot does),
// `v.string()`, `v.number()` and `v.pipe(schema, v.transform((input) => ...), ...)`,
// without custom messages; the transform's arrow function is application code, compiled
// like a top-level function. A value of an entries object may name another schema `const`.
// Anything else in a schema Nest validates with is refused where it is.
//
// Calls of valibot elsewhere: at the top level of a file they stay as they are, except
// the functions that change every schema's messages or behaviour (`setGlobalConfig()`,
// `setGlobalMessage()`, `setSchemaMessage()`, `setSpecificMessage()`), refused wherever
// they are; in translated code every valibot call is refused as code of a library.

import ts from 'typescript';

import { Code } from '../diagnostics.mjs';
import { packageExport } from '../symbols.mjs';
import { builderName, callProblem, packageFunction, propertyOrder, shapeKey } from './schemas.mjs';
import { unwrap } from './values.mjs';

const SPECIFIER = 'valibot';
const VERSIONS = ['>=1.5.0 <2.0.0'];
const HELP = `nest-ultrafast supports valibot ${VERSIONS[0]} schemas that Nest's StandardSchemaValidationPipe and StandardSchemaSerializerInterceptor validate with: v.object, v.string, v.number and v.pipe(schema, v.transform(arrow function), ...), without custom messages, in a top-level \`const\``;

/** Where valibot declares its functions. */
const DECLARATIONS = /^dist\/index\.d\.[cm]?ts$/;
const GLOBAL = new Set(['setGlobalConfig', 'setGlobalMessage', 'setSchemaMessage', 'setSpecificMessage']);

function firstLine(node) {
  return node.getText().split('\n')[0];
}

function unknown(callee) {
  return `\`${firstLine(callee)}()\` is not known to be a function of valibot: a schema is read at build time from valibot's functions only`;
}

/**
 * The schema tree of `node` (IR `ValibotSchema`), or null after reporting.
 * `context.transform(fn)` compiles a transform's arrow function.
 */
function read(context, node) {
  const { checker, fail } = context;
  node = unwrap(node);
  if (ts.isIdentifier(node)) return context.follow(node, SPECIFIER);
  if (!ts.isCallExpression(node)) return fail(node, `\`${firstLine(node)}\` is not a valibot schema nest-ultrafast reads: build it with valibot's functions here`);
  const callee = unwrap(node.expression);
  const problem = callProblem(node);
  if (problem) return fail(problem.node, problem.message);
  if (!packageFunction(checker, callee, SPECIFIER)) return fail(callee, unknown(callee));
  const name = builderName(checker, callee, SPECIFIER, DECLARATIONS);
  const args = [...node.arguments];
  if (name === 'string' || name === 'number') {
    if (args.length > 0) return fail(args[0], `a custom message of \`v.${name}()\` is not supported yet`);
    return { kind: name };
  }
  if (name === 'object') {
    if (args.length !== 1) return fail(args[1] ?? node, '`v.object()` takes the entries only here (a custom message is not supported yet)');
    const arg = unwrap(args[0]);
    if (!ts.isObjectLiteralExpression(arg)) return fail(arg, '`v.object()` takes an object literal here');
    const entries = [];
    for (const property of arg.properties) {
      if (!ts.isPropertyAssignment(property) && !ts.isShorthandPropertyAssignment(property)) {
        return fail(property, 'an entry must be `key: schema` here (no spread, method or getter)');
      }
      const key = shapeKey(property, { arrays: true });
      if (key.problem) return fail(property.name, key.problem);
      const schema = read(context, ts.isShorthandPropertyAssignment(property) ? property.name : property.initializer);
      if (!schema) return null;
      entries.push([key.key, schema]);
    }
    return { kind: 'object', entries: propertyOrder(entries).map(([key, schema]) => ({ key, schema })) };
  }
  if (name === 'pipe') {
    if (args.length < 1) return fail(node, '`v.pipe()` needs a schema');
    const schema = read(context, args[0]);
    if (!schema) return null;
    const actions = [];
    for (const arg of args.slice(1)) {
      const action = unwrap(arg);
      const called = ts.isCallExpression(action) ? callProblem(action) : null;
      if (called) return fail(called.node, called.message);
      const transform = ts.isCallExpression(action) ? builderName(checker, unwrap(action.expression), SPECIFIER, DECLARATIONS) : null;
      if (transform === 'transform' && !packageFunction(checker, unwrap(action.expression), SPECIFIER)) return fail(action.expression, unknown(action.expression));
      if (transform !== 'transform') {
        return fail(arg, `\`${firstLine(arg)}\` in \`v.pipe()\` is not supported yet (supported: \`v.transform(arrow function)\`)`);
      }
      if (action.arguments.length !== 1) return fail(action, '`v.transform()` takes one function');
      const compiled = context.transform(unwrap(action.arguments[0]), HELP);
      if (!compiled) return null;
      actions.push({ kind: 'transform', ...compiled });
    }
    return { kind: 'pipe', schema, actions };
  }
  return fail(callee, `\`${firstLine(callee)}()\` is not supported yet in a schema (supported: v.object(), v.string(), v.number(), v.pipe() with v.transform())`);
}

export default {
  specifier: SPECIFIER,
  versions: VERSIONS,
  help: HELP,
  /** A schema `const`'s initializer (../standard-schema.mjs). */
  schema: read,
  /** A call of valibot at the top level of a file; the global settings are refused by `check`. */
  topLevelCall: () => null,
  /** valibot's global settings anywhere: they change the messages of every schema. */
  check({ program, checker }, bag, loaded) {
    for (const file of program.getSourceFiles()) {
      if (file.isDeclarationFile || program.isSourceFileFromExternalLibrary(file) || !loaded(file)) continue;
      const visit = (node) => {
        if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) return;
        if (ts.isPropertyAccessExpression(node) || ts.isIdentifier(node)) {
          const exported = packageExport(checker, node, [SPECIFIER]);
          if (exported && GLOBAL.has(exported.name) && !(ts.isPropertyAccessExpression(node.parent) && node.parent.name === node)) {
            bag.at(node, Code.PACKAGE, `\`${firstLine(node)}\` of valibot changes how every schema answers (its messages, its configuration): it is not supported`, { help: HELP });
            return;
          }
        }
        ts.forEachChild(node, visit);
      };
      visit(file);
    }
  },
};
