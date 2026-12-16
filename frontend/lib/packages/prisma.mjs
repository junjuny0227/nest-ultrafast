// Prisma 7 (`@prisma/client` 7.10.1 with `@prisma/adapter-pg` 7.10.1 on Postgres):
// an application class that extends the generated `PrismaClient`, and the reads
// translated code makes through its model delegates
// (crates/nest-ultrafast-runtime/src/packages/prisma).
//
// The generated client (prisma-client-js: `node_modules/.prisma/client` next to the
// installed `@prisma/client`) is read here: its `config` names the Prisma version and
// the engine hash that generated it, and holds what the runtime needs (the schema, the
// runtime data model and the parameterization schema). The runtime compiles queries
// with Prisma's own query compiler at that engine hash, so both must be exactly the
// ones it links.
//
//   class PrismaService extends PrismaClient {
//     constructor(config: ConfigService) {
//       super({ adapter: new PrismaPg({ connectionString, max }) });   // `prisma.client`
//     }
//     onModuleInit() { return this.$connect(); }                      // `prisma.connect`
//   }
//   await this.prisma.user.findMany({ where, select, orderBy, take }) // `prisma.query`
//   await this.prisma.$queryRaw`SELECT ... ${value}`                // `prisma.raw` of `prisma.sql`
//   await this.prisma.$executeRawUnsafe('UPDATE ... $1', value)      // `prisma.rawUnsafe`

import fs from 'node:fs';
import path from 'node:path';

import ts from 'typescript';

import { resolveSymbol } from '../symbols.mjs';
import { checkVersions, packageDirOf } from '../versions.mjs';
import { unwrap } from './values.mjs';

const SPECIFIER = '@prisma/client';
const VERSION = '7.10.1';
const ENGINE = 'd1b3f377ca835d73fd50954a5e22128b9ebdd6b8';

/** The actions translated code may call on a model delegate. */
const ACTIONS = [
  'findUnique',
  'findUniqueOrThrow',
  'findFirst',
  'findFirstOrThrow',
  'findMany',
  'count',
  'aggregate',
  'groupBy',
  'create',
  'createMany',
  'createManyAndReturn',
  'update',
  'updateMany',
  'updateManyAndReturn',
  'upsert',
  'delete',
  'deleteMany',
];

/** Members of `PrismaClient` an application class may not replace. */
const MEMBERS = ['$connect', '$disconnect', '$on', '$transaction', '$queryRaw', '$executeRaw', '$queryRawUnsafe', '$executeRawUnsafe', '$extends', '$use'];

const HELP =
  'nest-ultrafast supports Prisma 7.10.1 (`@prisma/client`, `prisma` and `@prisma/adapter-pg` 7.10.1, the prisma-client-js generator) through a class that extends `PrismaClient` with `super({ adapter: new PrismaPg(options) })`, its `$connect()` and `$disconnect()`, and `await <client>.<model>.<action>(args)` for findUnique, findUniqueOrThrow, findFirst, findFirstOrThrow, findMany, count, aggregate and groupBy with `where` filters (relation filters included), `select`, `include` and `omit` (relations and `_count` nested), `orderBy`, `cursor`, `distinct`, `take` and `skip`, and for create, createMany, createManyAndReturn, update, updateMany, updateManyAndReturn, upsert, delete and deleteMany with nested writes; `e instanceof Prisma.PrismaClientKnownRequestError` with `e.code`, `e.meta`, `e.clientVersion` and `e.name`; raw SQL: `await <client>.$queryRaw\`...\`` / `$executeRaw\`...\`` (with `Prisma.sql`, `Prisma.join` and `Prisma.raw`) and `$queryRawUnsafe(text, ...values)` / `$executeRawUnsafe`; and interactive transactions: `await <client>.$transaction(async (tx) => { ... }, { isolationLevel, maxWait, timeout })` with the same queries on `tx` (also in methods of the application it is passed to, typed `Prisma.TransactionClient`)';

/** The directory of the generated client a declaration file belongs to, or null. */
function generatedDirOf(fileName) {
  const file = fileName.split(path.sep).join('/');
  const marker = '/node_modules/.prisma/client/';
  const at = file.lastIndexOf(marker);
  return at === -1 ? null : file.slice(0, at + marker.length - 1);
}

const generated = new Map();

/**
 * The generated client's `config` (`index.js`): versions, `inlineSchema`,
 * `runtimeDataModel` and `parameterizationSchema`, or `{ problem }`.
 */
function readGenerated(dir) {
  if (generated.has(dir)) return generated.get(dir);
  const read = () => {
    const file = path.join(dir, 'index.js');
    if (!fs.existsSync(file)) return { problem: `the generated Prisma client is missing (${file}): run \`prisma generate\`` };
    const source = ts.createSourceFile(file, fs.readFileSync(file, 'utf8'), ts.ScriptTarget.Latest, false, ts.ScriptKind.JS);
    const config = {};
    const text = (node) => (node && (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) ? node.text : undefined);
    const jsonParse = (node) => {
      if (node && ts.isCallExpression(node) && node.expression.getText(source) === 'JSON.parse' && node.arguments.length === 1 && text(node.arguments[0]) !== undefined) return JSON.parse(text(node.arguments[0]));
      return undefined;
    };
    const visit = (node) => {
      if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.name.text === 'config' && node.initializer && ts.isObjectLiteralExpression(node.initializer)) {
        for (const property of node.initializer.properties) {
          if (!ts.isPropertyAssignment(property)) continue;
          const key = text(property.name) ?? (ts.isIdentifier(property.name) ? property.name.text : undefined);
          if (key === 'previewFeatures' && ts.isArrayLiteralExpression(property.initializer)) config.previewFeatures = property.initializer.elements.map(text);
          else if (key) config[key] = text(property.initializer);
        }
      }
      if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.EqualsToken && ts.isPropertyAccessExpression(node.left) && node.left.expression.getText(source) === 'config') {
        const key = node.left.name.text;
        if (key === 'runtimeDataModel') config.runtimeDataModel = jsonParse(node.right);
        if (key === 'parameterizationSchema' && ts.isObjectLiteralExpression(node.right)) {
          const schema = {};
          for (const property of node.right.properties) {
            if (!ts.isPropertyAssignment(property) || !ts.isIdentifier(property.name)) continue;
            schema[property.name.text] = property.name.text === 'strings' ? jsonParse(property.initializer) : text(property.initializer);
          }
          config.parameterizationSchema = schema;
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(source);
    if (config.clientVersion !== VERSION || config.engineVersion !== ENGINE) {
      return { problem: `the generated Prisma client is from Prisma ${config.clientVersion ?? '(unknown version)'} (engine ${config.engineVersion ?? 'unknown'}); nest-ultrafast supports exactly Prisma ${VERSION} (engine ${ENGINE.slice(0, 7)}): generate it with \`prisma\` ${VERSION}` };
    }
    if (config.activeProvider !== 'postgresql') return { problem: `the Prisma datasource provider \`${config.activeProvider}\` is not supported: nest-ultrafast supports \`postgresql\` with @prisma/adapter-pg` };
    if ((config.previewFeatures ?? []).length > 0) return { problem: `the Prisma preview features ${config.previewFeatures.map((f) => `\`${f}\``).join(', ')} are not supported yet` };
    if (typeof config.inlineSchema !== 'string' || !config.runtimeDataModel?.models || !Array.isArray(config.parameterizationSchema?.strings) || typeof config.parameterizationSchema?.graph !== 'string') {
      return { problem: `the generated Prisma client in ${dir} has no \`config\` nest-ultrafast can read` };
    }
    return { config };
  };
  const result = read();
  generated.set(dir, result);
  return result;
}

/** The class that extends `PrismaClient` directly, or a PrismaClient itself. */
function isPrismaClient(declaration) {
  return Boolean(declaration && ts.isClassDeclaration(declaration) && declaration.name?.text === 'PrismaClient' && generatedDirOf(declaration.getSourceFile().fileName));
}

/**
 * The client a receiver's static type is: `{ key, dir }` for an instance of an
 * application class that (directly or through its bases) extends `PrismaClient`,
 * `{ problem }` for a `PrismaClient` itself, undefined for anything else.
 */
function clientOf(checker, receiver) {
  const type = checker.getTypeAtLocation(receiver);
  const symbol = type.getSymbol();
  let declaration = symbol?.declarations?.find((d) => ts.isClassDeclaration(d));
  if (isPrismaClient(declaration)) return { problem: 'a `PrismaClient` that is no instance of a class of the application that extends it is not supported yet' };
  if (!declaration) return transactionClientOf(checker, receiver);
  for (let depth = 0; declaration && depth < 32; depth++) {
    const clause = declaration.heritageClauses?.find((c) => c.token === ts.SyntaxKind.ExtendsKeyword);
    const base = clause && unwrap(clause.types[0].expression);
    if (!base || !ts.isIdentifier(base)) return undefined;
    const baseDeclaration = resolveSymbol(checker, base)?.declarations?.find((d) => ts.isClassDeclaration(d));
    if (isPrismaClient(baseDeclaration)) return { key: declaration.name?.text, dir: generatedDirOf(baseDeclaration.getSourceFile().fileName) };
    declaration = baseDeclaration;
  }
  return undefined;
}

/**
 * The client of an interactive transaction a receiver's static type is
 * (`Prisma.TransactionClient`, the `tx` of `$transaction(async (tx) => ...)`: a
 * `PrismaClient` without `$connect`, `$transaction` and the like): `{ tx: true, dir }`,
 * or undefined.
 */
function transactionClientOf(checker, receiver) {
  const type = checker.getTypeAtLocation(receiver);
  if (type.isUnion() || type.getProperty('$connect')) return undefined;
  const owner = type.getProperty('$executeRaw')?.declarations?.[0]?.parent;
  if (!isPrismaClient(owner)) return undefined;
  return { tx: true, dir: generatedDirOf(owner.getSourceFile().fileName) };
}

/** What the runtime names a client by: its class's key, or the `tx` value itself. */
function clientArg(context, client, receiver) {
  return client.tx ? context.expression(receiver) : { kind: 'string', value: client.key };
}

/**
 * `X(...)` whose promise is awaited where it is called or returned by the function it is
 * in (`$transaction()`, which starts at once: no PrismaPromise).
 */
function isAwaitedOrReturned(node) {
  let parent = node.parent;
  let inner = node;
  while (parent && ts.isParenthesizedExpression(parent)) {
    inner = parent;
    parent = parent.parent;
  }
  if (!parent) return false;
  return ts.isAwaitExpression(parent) || ts.isReturnStatement(parent) || (ts.isArrowFunction(parent) && parent.body === inner);
}

/**
 * `X(...)` awaited where it is called: `await X(...)`, or returned by an async function
 * (`return X(...)`, an async arrow's body), whose promise adopts it and so calls its
 * `then()` (parentheses aside).
 */
function isAwaited(node) {
  let parent = node.parent;
  let inner = node;
  while (parent && ts.isParenthesizedExpression(parent)) {
    inner = parent;
    parent = parent.parent;
  }
  if (!parent) return false;
  if (ts.isAwaitExpression(parent)) return true;
  // An async function's promise adopts what it returns; so does `$transaction()` what its
  // callback returns (`await callback(tx)`).
  const isAsync = (fn) => Boolean(fn && (ts.getCombinedModifierFlags(fn) & ts.ModifierFlags.Async));
  const awaitsReturn = (fn) => isAsync(fn) || isTransactionCallback(fn);
  if (ts.isArrowFunction(parent) && parent.body === inner) return awaitsReturn(parent);
  if (!ts.isReturnStatement(parent)) return false;
  let fn = parent.parent;
  while (fn && !ts.isFunctionLike(fn)) fn = fn.parent;
  return awaitsReturn(fn);
}

/** The arrow function passed as the callback of `<client>.$transaction(...)`. */
function isTransactionCallback(fn) {
  if (!fn || !ts.isArrowFunction(fn)) return false;
  let node = fn;
  while (node.parent && ts.isParenthesizedExpression(node.parent)) node = node.parent;
  const call = node.parent;
  if (!call || !ts.isCallExpression(call) || call.arguments[0] !== node) return false;
  const callee = unwrap(call.expression);
  return ts.isPropertyAccessExpression(callee) && callee.name.text === '$transaction';
}

/** The `PrismaClient` base of `class X extends PrismaClient` (`readPackageBase`). */
function readClientBase(context, node) {
  const checker = context.project.checker;
  const declaration = resolveSymbol(checker, node)?.declarations?.find((d) => ts.isClassDeclaration(d));
  const dir = declaration && generatedDirOf(declaration.getSourceFile().fileName);
  if (!dir) {
    context.report(node, '`PrismaClient` of a client the prisma-client-js generator did not write is not supported yet');
    return null;
  }
  const read = readGenerated(dir);
  if (read.problem) {
    context.report(node, read.problem);
    return null;
  }
  let owner = node.parent;
  while (owner && !ts.isClassDeclaration(owner)) owner = owner.parent;
  const key = owner?.name?.text;
  if (!key) {
    context.report(node, 'a class without a name that extends `PrismaClient` is not supported');
    return null;
  }
  const { config } = read;
  const data = JSON.stringify({ inlineSchema: config.inlineSchema, runtimeDataModel: config.runtimeDataModel, parameterizationSchema: config.parameterizationSchema });
  const delegates = Object.keys(config.runtimeDataModel.models).map((m) => m[0].toLowerCase() + m.slice(1));
  return {
    kind: 'prisma',
    text: 'PrismaClient',
    members: new Set([...MEMBERS, ...delegates]),
    requires: [],
    superStatements(compiler, args, call) {
      const [options, ...rest] = args;
      if (!options || rest.length > 0) compiler.fail(call, '`super()` of a class that extends `PrismaClient` takes one options object `{ adapter: new PrismaPg(...) }` here');
      const object = unwrap(options);
      if (!ts.isObjectLiteralExpression(object)) compiler.fail(options, 'the options of `PrismaClient` must be an object literal `{ adapter: new PrismaPg(...) }` here');
      let adapter = null;
      for (const property of object.properties) {
        const name = ts.isPropertyAssignment(property) && (ts.isIdentifier(property.name) || ts.isStringLiteral(property.name)) ? property.name.text : null;
        if (name !== 'adapter') compiler.fail(property, `the \`PrismaClient\` option ${name ? `\`${name}\`` : 'here'} is not supported yet: nest-ultrafast reads \`{ adapter: new PrismaPg(...) }\``);
        adapter = unwrap(property.initializer);
      }
      if (!adapter) compiler.fail(object, '`PrismaClient` needs `{ adapter: new PrismaPg(...) }` here');
      if (!ts.isNewExpression(adapter)) compiler.fail(adapter, 'the Prisma adapter must be `new PrismaPg(options)` (@prisma/adapter-pg) here');
      const pgDeclaration = resolveSymbol(checker, unwrap(adapter.expression))?.declarations?.[0];
      const pgDir = pgDeclaration && packageDirOf(pgDeclaration.getSourceFile().fileName, '@prisma/adapter-pg');
      if (!pgDir || resolveSymbol(checker, unwrap(adapter.expression))?.name !== 'PrismaPg') compiler.fail(adapter, 'the Prisma adapter must be `new PrismaPg(options)` (@prisma/adapter-pg) here');
      const problem = checkVersions({ specifier: '@prisma/adapter-pg', versions: [VERSION], runtime: [['pg', '>=8.21.0 <9.0.0']] }, pgDir);
      if (problem) compiler.fail(adapter, problem);
      const pgArgs = adapter.arguments ?? [];
      if (pgArgs.length !== 1) compiler.fail(adapter, '`new PrismaPg()` takes one argument here: a connection string or pool options (its second options argument is not supported yet)');
      if (ts.isSpreadElement(pgArgs[0])) compiler.fail(pgArgs[0], 'spread arguments are not supported yet');
      return [
        {
          kind: 'expression',
          value: { kind: 'package', function: 'prisma.client', args: [{ kind: 'string', value: key }, { kind: 'string', value: data }, compiler.expression(pgArgs[0])] },
        },
      ];
    },
    superMethod: () => null,
    methods: () => [],
  };
}

/**
 * A call on a client (`<client>.$connect()`) or one of its model delegates
 * (`<client>.<model>.<action>(args)`): `{ ir }`, `{ problem, node }`, or undefined.
 */
function memberCall(context, node, callee) {
  const { checker } = context;
  const name = callee.name.text;
  const receiver = unwrap(callee.expression);
  if (name.startsWith('$')) {
    const client = clientOf(checker, receiver);
    if (!client) return undefined;
    if (client.problem) return { problem: client.problem, node: receiver };
    if (RAW.includes(name)) {
      if (!isAwaited(node)) return { problem: `a Prisma query must be awaited where it is called (\`await ${callee.getText()}(...)\`) or returned by an async function: Prisma runs it only when its promise is awaited`, node };
      const spread = node.arguments.find((arg) => ts.isSpreadElement(arg));
      if (spread) return { problem: 'spread arguments are not supported yet', node: spread };
      const action = name.replace('Unsafe', '').slice(1);
      if (name.endsWith('Unsafe')) {
        if (node.arguments.length === 0) return { problem: `\`${name}()\` takes the SQL text`, node };
        const target = clientArg(context, client, receiver);
        const [text, ...values] = node.arguments.map((arg) => context.expression(arg));
        return { ir: { kind: 'package', function: 'prisma.rawUnsafe', args: [target, { kind: 'string', value: action }, text, { kind: 'array', items: values }] } };
      }
      // `$queryRaw(sql)` of a `Prisma.sql` value (the tagged form is `taggedTemplate`).
      if (node.arguments.length !== 1) return { problem: `\`${name}()\` called as a function takes one \`Prisma.sql\` value here (or use it as a tag: \`${name}\`...\`\`)`, node };
      const target = clientArg(context, client, receiver);
      return { ir: { kind: 'package', function: 'prisma.raw', args: [target, { kind: 'string', value: action }, context.expression(node.arguments[0])] } };
    }
    if (name === '$transaction') return transactionCall(context, node, callee, client);
    if (name !== '$connect' && name !== '$disconnect') return { problem: `\`${name}()\` of a PrismaClient is not supported yet`, node: callee.name };
    if (node.arguments.length > 0) return { problem: `\`${name}()\` takes no arguments`, node };
    return { ir: { kind: 'package', function: name === '$connect' ? 'prisma.connect' : 'prisma.disconnect', args: [{ kind: 'string', value: client.key }] } };
  }
  if (!ts.isPropertyAccessExpression(receiver) || !ts.isIdentifier(receiver.name)) return undefined;
  const client = clientOf(checker, unwrap(receiver.expression));
  if (!client) return undefined;
  if (client.problem) return { problem: client.problem, node: receiver.expression };
  const read = readGenerated(client.dir);
  if (read.problem) return { problem: read.problem, node };
  const delegate = receiver.name.text;
  const model = Object.keys(read.config.runtimeDataModel.models).find((m) => m[0].toLowerCase() + m.slice(1) === delegate);
  if (!model) return { problem: `\`${delegate}\` of a PrismaClient is not supported yet`, node: receiver.name };
  if (!ACTIONS.includes(name)) return { problem: `\`${delegate}.${name}()\` of Prisma is not supported yet: nest-ultrafast supports ${ACTIONS.map((a) => `\`${a}()\``).join(', ')}`, node: callee.name };
  if (!isAwaited(node)) return { problem: `a Prisma query must be awaited where it is called (\`await ${callee.getText()}(...)\`) or returned by an async function: Prisma runs it only when its promise is awaited`, node };
  if (node.arguments.length > 1) return { problem: `\`${name}()\` takes one arguments object`, node: node.arguments[1] };
  const arg = node.arguments[0];
  if (arg && ts.isSpreadElement(arg)) return { problem: 'spread arguments are not supported yet', node: arg };
  const target = clientArg(context, client, unwrap(receiver.expression));
  const args = arg ? context.expression(arg) : { kind: 'undefined' };
  return { ir: { kind: 'package', function: 'prisma.query', args: [target, { kind: 'string', value: model }, { kind: 'string', value: name }, args] } };
}

/**
 * `<client>.$transaction(async (tx) => { ... }, options)`: an interactive transaction,
 * the callback a function value the runtime calls with the transaction's client.
 */
function transactionCall(context, node, callee, client) {
  if (client.tx) return { problem: '`$transaction()` inside an interactive transaction (a nested transaction, which Prisma runs with savepoints) is not supported yet', node: callee.name };
  if (!isAwaitedOrReturned(node)) return { problem: `\`${callee.getText()}()\` must be awaited where it is called or returned here`, node };
  const spread = node.arguments.find((arg) => ts.isSpreadElement(arg));
  if (spread) return { problem: 'spread arguments are not supported yet', node: spread };
  const [callback, options, ...rest] = node.arguments;
  if (!callback) return { problem: '`$transaction()` takes a callback here', node };
  if (rest.length > 0) return { problem: '`$transaction()` takes a callback and its options', node: rest[0] };
  if (ts.isArrayLiteralExpression(unwrap(callback)) || context.checker.isArrayType(context.checker.getTypeAtLocation(callback))) {
    return { problem: 'the array form `$transaction([...])` is not supported yet: nest-ultrafast supports `$transaction(async (tx) => { ... }, options)`', node: callback };
  }
  const fn = context.functionValue(callback, { maxParams: 1, what: 'the callback of `$transaction()`' });
  const args = [{ kind: 'string', value: client.key }, fn];
  if (options) args.push(context.expression(options));
  return { ir: { kind: 'package', function: 'prisma.transaction', args } };
}

/** The raw SQL methods of a client. */
const RAW = ['$queryRaw', '$executeRaw', '$queryRawUnsafe', '$executeRawUnsafe'];

/** Whether `node` names a function of `@prisma/client-runtime-utils` (`Prisma.sql`). */
function isRuntimeUtil(checker, node, name) {
  const symbol = resolveSymbol(checker, node);
  return symbol?.name === name && (symbol.declarations ?? []).some((d) => d.getSourceFile().fileName.split(path.sep).join('/').includes('/node_modules/@prisma/client-runtime-utils/'));
}

/**
 * `<client>.$queryRaw\`...\`` / `$executeRaw\`...\`` (the template becomes a `Sql`
 * whose values are the parameters) and `Prisma.sql\`...\``: `{ ir }`, `{ problem,
 * node }`, or undefined for another tag.
 */
function taggedTemplate(context, node) {
  const { checker } = context;
  const tag = unwrap(node.tag);
  const template = node.template;
  const strings = ts.isNoSubstitutionTemplateLiteral(template) ? [template.text] : [template.head.text, ...template.templateSpans.map((span) => span.literal.text)];
  const sql = () => {
    if (strings.some((s) => s === undefined)) return null;
    const values = ts.isNoSubstitutionTemplateLiteral(template) ? [] : template.templateSpans.map((span) => context.expression(span.expression));
    return { kind: 'package', function: 'prisma.sql', args: [{ kind: 'array', items: strings.map((s) => ({ kind: 'string', value: s })) }, { kind: 'array', items: values }] };
  };
  if (ts.isPropertyAccessExpression(tag) && ts.isIdentifier(tag.name) && ['$queryRaw', '$executeRaw'].includes(tag.name.text)) {
    const client = clientOf(checker, unwrap(tag.expression));
    if (!client) return undefined;
    if (client.problem) return { problem: client.problem, node: tag.expression };
    if (!isAwaited(node)) return { problem: `a Prisma query must be awaited where it is used (\`await ${tag.getText()}\`...\`\`) or returned by an async function: Prisma runs it only when its promise is awaited`, node };
    const target = clientArg(context, client, unwrap(tag.expression));
    const query = sql();
    if (!query) return { problem: 'a template with an invalid escape sequence is not supported', node };
    return { ir: { kind: 'package', function: 'prisma.raw', args: [target, { kind: 'string', value: tag.name.text.slice(1) }, query] } };
  }
  if (isRuntimeUtil(checker, tag, 'sql')) {
    const query = sql();
    return query ? { ir: query } : { problem: 'a template with an invalid escape sequence is not supported', node };
  }
  return undefined;
}

export default {
  specifier: SPECIFIER,
  versions: [VERSION],
  help: HELP,
  modules: {},
  /**
   * Declarations of the generated client (`.prisma/client`) are `@prisma/client`'s, and
   * so are those of `@prisma/client-runtime-utils` (its error classes), which
   * `@prisma/client` 7.10.1 depends on at exactly its own version.
   */
  declares(fileName) {
    const dir = generatedDirOf(fileName);
    if (dir) return path.join(dir, '..', '..', '@prisma', 'client');
    const file = fileName.split(path.sep).join('/');
    const marker = '/node_modules/@prisma/client-runtime-utils/';
    const at = file.lastIndexOf(marker);
    return at === -1 ? null : file.slice(0, at + marker.length - 1);
  },
  classBases: { PrismaClient: readClientBase },
  memberCall,
  taggedTemplate,
  // `Prisma.join(values, separator?, prefix?, suffix?)` and `Prisma.raw(text)`.
  functions: { join: 'prisma.join', raw: 'prisma.rawSql' },
  // `e instanceof Prisma.PrismaClientKnownRequestError`; `e.code`, `e.meta` and
  // `e.clientVersion` (and `e.name`) of one caught (its message names the call site
  // and stays refused).
  errors: { PrismaClientKnownRequestError: ['code', 'meta', 'clientVersion'] },
};
