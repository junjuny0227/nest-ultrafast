// zod 4 (M21): the schemas Nest's Standard Schema pipe and serializer validate with,
// read at build time as a static tree (crates/nest-ultrafast-runtime/src/packages/zod.rs
// validates with it, with zod's `en` messages).
//
// The subset: `z.object({ ... })` (unknown keys stripped, zod's default), `z.string()`,
// `z.number()`, `z.boolean()`, `z.array(schema)`, `z.enum(['a', ...])`, `z.literal(v)`
// and the methods `.int()` (numbers), `.min(n)`/`.max(n)` (strings, numbers, arrays),
// `.optional()` and `.nullable()`, without custom messages; a shape's value may name
// another schema `const`. Anything else in a schema Nest validates with is refused where
// it is. zod's classic API only (`import { z } from 'zod'` or `'zod/v4'`): `zod/mini` and
// zod 3 (`zod/v3`) build other schemas.
//
// Calls of zod elsewhere: at the top level of a file they stay as they are (a schema
// nothing validates with changes nothing), except `z.config()`, which changes the
// messages of every schema (refused wherever it is); in translated code, every zod call
// (`.parse()`, `.safeParse()`) is refused as code of a library.

import ts from 'typescript';

import { Code } from '../diagnostics.mjs';
import { packageExport, resolveSymbol, stringLiteral } from '../symbols.mjs';
import { builderName, callProblem, namespaceOf, numberLiteral, packageFunction, propertyOrder, shapeKey } from './schemas.mjs';
import { unwrap } from './values.mjs';

const SPECIFIER = 'zod';
const VERSIONS = ['>=4.6.7 <5.0.0'];
const HELP = `nest-ultrafast supports zod ${VERSIONS[0]} schemas that Nest's StandardSchemaValidationPipe and StandardSchemaSerializerInterceptor validate with: z.object, z.string, z.number, z.boolean, z.array, z.enum, z.literal and .int(), .min(n), .max(n), .optional(), .nullable(), without custom messages, in a top-level \`const\``;

/** Where zod declares the functions below; `coerce.d.ts` and `iso.d.ts` have others of the same names. */
const SCHEMAS = /^v4\/classic\/schemas\.d\.[cm]?ts$/;
const BUILDERS = new Set(['object', 'string', 'number', 'boolean', 'array', 'enum', 'literal']);
const METHODS = {
  string: ['min', 'max', 'optional', 'nullable'],
  number: ['int', 'min', 'max', 'optional', 'nullable'],
  array: ['min', 'max', 'optional', 'nullable'],
};
/** zod's functions that change how every schema answers. */
const GLOBAL = new Set(['config']);

const LONE_SURROGATE = 'a string with a lone surrogate is not supported in a schema here';

/** Whether a zod declaration is of zod 4's classic API. */
function classic(checker, callee) {
  const declaration = resolveSymbol(checker, callee)?.declarations?.[0];
  const file = declaration?.getSourceFile().fileName.split('\\').join('/') ?? '';
  return /\/node_modules\/zod\/v4\/(classic|core)\//.test(file);
}

/**
 * The schema tree of `node` (LIR `ZodSchema`), or null after reporting
 * (`context.fail(node, message)`). `context.follow(identifier)` reads a schema `const`
 * a shape names.
 */
function read(context, node) {
  const { checker, fail } = context;
  node = unwrap(node);
  if (ts.isIdentifier(node)) return context.follow(node, SPECIFIER);
  if (!ts.isCallExpression(node)) return fail(node, `\`${firstLine(node)}\` is not a zod schema nest-ultrafast reads: build it with zod's functions here`);
  const callee = unwrap(node.expression);
  const problem = callProblem(node);
  if (problem) return fail(problem.node, problem.message);
  const method = ts.isPropertyAccessExpression(callee) && !namespaceOf(checker, callee.expression);
  // A method's receiver is read below, as the schema it is.
  const exported = method ? packageExport(checker, callee, [SPECIFIER]) : packageFunction(checker, callee, SPECIFIER);
  if (!exported) return fail(callee, `\`${firstLine(callee)}()\` is not known to be a function of zod: a schema is read at build time from zod's functions only`);
  if (!classic(checker, callee)) return fail(callee, `\`${firstLine(callee)}()\` is not of zod 4's classic API (\`import { z } from 'zod'\`): zod 3 and \`zod/mini\` are not supported`);
  const args = [...node.arguments];
  // zod exports `enum` as `_enum`.
  if (!method) return builder(context, node, builderName(checker, callee, SPECIFIER, SCHEMAS)?.replace(/^_enum$/, 'enum'), args);
  const name = callee.name.text;
  const base = read(context, callee.expression);
  if (!base) return null;
  const kind = base.kind === 'optional' || base.kind === 'nullable' ? null : base.kind;
  if (name === 'optional' || name === 'nullable') {
    if (args.length > 0) return fail(args[0], `the arguments of \`.${name}()\` are not supported`);
    return { kind: name, inner: base };
  }
  if (!kind || !(METHODS[kind] ?? []).includes(name)) {
    return fail(callee.name, `\`.${name}()\` of a zod schema is not supported yet (supported: .int(), .min(n), .max(n) of z.number(); .min(n), .max(n) of z.string() and z.array(); .optional(), .nullable())`);
  }
  if (name === 'int') {
    if (args.length > 0) return fail(args[0], 'custom messages of `.int()` are not supported yet');
    return { ...base, checks: [...base.checks, { kind: 'int' }] };
  }
  const value = args.length === 1 ? numberLiteral(args[0]) : null;
  if (value === null || !Number.isFinite(value)) return fail(args[1] ?? args[0] ?? node, `\`.${name}()\` takes one number literal here (custom messages are not supported yet)`);
  const check = kind === 'number' ? { kind: name === 'min' ? 'gte' : 'lte', value } : { kind: name === 'min' ? 'minLength' : 'maxLength', value };
  return { ...base, checks: [...base.checks, check] };
}

function builder(context, node, name, args) {
  const { fail } = context;
  if (!BUILDERS.has(name)) {
    return fail(node.expression, `\`${firstLine(node.expression)}()\` is not supported yet in a schema (supported: ${[...BUILDERS].map((b) => `z.${b}()`).join(', ')})`);
  }
  if (name === 'string' || name === 'number' || name === 'boolean') {
    if (args.length > 0) return fail(args[0], `the options of \`z.${name}()\` (custom messages) are not supported yet`);
    return name === 'boolean' ? { kind: 'boolean' } : { kind: name, checks: [] };
  }
  if (args.length !== 1) return fail(args[1] ?? node, `\`z.${name}()\` takes one argument here (custom messages are not supported yet)`);
  const arg = unwrap(args[0]);
  if (name === 'array') {
    const element = read(context, arg);
    return element && { kind: 'array', element, checks: [] };
  }
  if (name === 'enum') {
    const values = ts.isArrayLiteralExpression(arg) ? arg.elements.map((e) => stringLiteral(unwrap(e))) : null;
    if (!values || values.length === 0 || values.some((v) => v === null)) return fail(arg, '`z.enum()` takes an array literal of strings here');
    if (values.some((v) => !v.isWellFormed())) return fail(arg, LONE_SURROGATE);
    // zod keeps them as the keys of an object: no duplicates, array indices first.
    return { kind: 'enum', values: propertyOrder([...new Set(values)].map((value) => [value])).map(([value]) => value) };
  }
  if (name === 'literal') {
    const text = stringLiteral(arg);
    const number = numberLiteral(arg);
    let value = null;
    if (text !== null) value = { kind: 'string', value: text };
    else if (number !== null && Number.isFinite(number)) value = { kind: 'number', value: number };
    else if (arg.kind === ts.SyntaxKind.TrueKeyword || arg.kind === ts.SyntaxKind.FalseKeyword) value = { kind: 'bool', value: arg.kind === ts.SyntaxKind.TrueKeyword };
    else if (arg.kind === ts.SyntaxKind.NullKeyword) value = { kind: 'null' };
    if (text !== null && !text.isWellFormed()) return fail(arg, LONE_SURROGATE);
    if (!value) return fail(arg, '`z.literal()` takes a string, number, boolean or `null` literal here');
    return { kind: 'literal', value };
  }
  // object
  if (!ts.isObjectLiteralExpression(arg)) return fail(arg, '`z.object()` takes an object literal here');
  const entries = [];
  for (const property of arg.properties) {
    if (!ts.isPropertyAssignment(property) && !ts.isShorthandPropertyAssignment(property)) {
      return fail(property, 'a shape property must be `key: schema` here (no spread, method or getter)');
    }
    const key = shapeKey(property);
    if (key.problem) return fail(property.name, key.problem);
    const schema = read(context, ts.isShorthandPropertyAssignment(property) ? property.name : property.initializer);
    if (!schema) return null;
    entries.push([key.key, schema]);
  }
  return { kind: 'object', shape: propertyOrder(entries).map(([key, schema]) => ({ key, schema })) };
}

function firstLine(node) {
  return node.getText().split('\n')[0];
}

export default {
  specifier: SPECIFIER,
  versions: VERSIONS,
  help: HELP,
  /** A schema `const`'s initializer (../standard-schema.mjs). */
  schema: read,
  /**
   * A call of zod at the top level of a file: a schema nothing validates with changes
   * nothing; `z.config()` is refused by `check`.
   */
  topLevelCall: () => null,
  /** `z.config()` anywhere: it changes the messages (or the locale) of every schema. */
  check({ program, checker }, bag, loaded) {
    for (const file of program.getSourceFiles()) {
      if (file.isDeclarationFile || program.isSourceFileFromExternalLibrary(file) || !loaded(file)) continue;
      const visit = (node) => {
        if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) return;
        if (ts.isPropertyAccessExpression(node) || ts.isIdentifier(node)) {
          const exported = packageExport(checker, node, [SPECIFIER]);
          if (exported && GLOBAL.has(exported.name) && !(ts.isPropertyAccessExpression(node.parent) && node.parent.name === node)) {
            bag.at(node, Code.PACKAGE, `\`${firstLine(node)}\` of zod changes how every schema answers (its messages, its locale): it is not supported`, { help: HELP });
            return;
          }
        }
        ts.forEachChild(node, visit);
      };
      visit(file);
    }
  },
};
