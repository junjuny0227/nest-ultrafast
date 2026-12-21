// @nestjs/platform-express's file uploads (multer 2.5.0 with its memory storage, busboy
// 1.6.0): `FileInterceptor(name, options)`, `FilesInterceptor(name, maxCount, options)`,
// `FileFieldsInterceptor([{ name, maxCount }], options)`, `AnyFilesInterceptor(options)`
// and `NoFilesInterceptor(options)` in `@UseInterceptors()`, and the `MulterModule`
// (`register(options)`, `registerAsync({ imports, inject, useFactory })`, the class by
// itself) whose `MULTER_MODULE_OPTIONS` the interceptors of its importing module get.
//
// Each interceptor call makes a class of its own (Nest's `mixin()`), created by Nest in
// the module of the controller that uses it: the IR's enhancer is `{ kind: 'package',
// name: '<Export>#<n>', options }`, with the call's own options read here as literals
// (`limits`, `preservePath`, `defParamCharset`, `defCharset`) and the installed release's
// differences (`release`). The module's options are the application's own value (a
// `useValue` or `useFactory` provider), read when the interceptor is created
// (crates/nest-ultrafast-runtime/src/packages/multer): what the runtime does not
// reproduce there (`dest`, `storage`, `fileFilter`, a `limits` function) stops the
// application at startup with the reason; written in an interceptor's own options it
// fails the build here.
//
// Below @nestjs/platform-express 12.5.0 (../versions.mjs `FIXED_IN.multerUploads`) the
// interceptors answer uploads differently (Nest's wrapper changed in 12.0.4, 12.1.0,
// 12.1.1, 12.2.0, 12.3.0, 12.4.2 and 12.5.0, and multer 2.2.0 to 2.4.0 runs before
// 12.3.0): every form of this module is refused there by `refusedBefore`, naming both
// releases (collect.mjs `refusedRelease`), while the version range stays 12.5.0's.

import ts from 'typescript';

import { compileExpression } from '../handler.mjs';
import { packageExport } from '../symbols.mjs';
import { FIXED_IN, installedBefore } from '../versions.mjs';
import { Problem, followConst, literal, objectEntries, unwrap } from './values.mjs';

const SPECIFIER = '@nestjs/platform-express';
/** The token of the module's options (`files.constants.js`). */
const OPTIONS_TOKEN = { kind: 'string', value: 'MULTER_MODULE_OPTIONS' };
const NEST = '>=12.5.0 <13.0.0';
const REFUSED = {
  dest: '`dest` is not supported: nest-ultrafast keeps uploaded files in memory (multer\'s memory storage); disk storage writes files, which a build does not reproduce',
  storage: '`storage` is not supported: nest-ultrafast keeps uploaded files in memory (multer\'s memory storage); storage engines are application code multer calls back',
  fileFilter: '`fileFilter` is not supported yet: a function multer calls back for each file',
  streamHandler: '`streamHandler` is not supported',
};
const LIMITS = new Set(['fieldNameSize', 'fieldSize', 'fields', 'fileSize', 'files', 'parts', 'headerPairs', 'fieldNestingDepth', 'fieldArrayIndexLimit']);

const help =
  'nest-ultrafast reads `FileInterceptor`, `FilesInterceptor`, `FileFieldsInterceptor`, `AnyFilesInterceptor` and `NoFilesInterceptor` in `@UseInterceptors()` with literal options (`limits`, `preservePath`, `defParamCharset`, `defCharset`), `MulterModule.register(options)`, `MulterModule.registerAsync({ imports, inject, useFactory })` and `MulterModule` by itself; files are kept in memory';

let counter = 0;
const keys = new WeakMap();

export default {
  specifier: SPECIFIER,
  versions: [NEST],
  // multer's middleware, busboy's parser and append-field's `req.body`, ported
  // statement by statement; type-is 1 (with media-typer 0.3) decides whether a request
  // is multipart.
  runtime: [
    ['multer', '>=2.5.0 <3.0.0'],
    ['busboy', '>=1.6.0 <2.0.0'],
    ['streamsearch', '>=1.1.0 <2.0.0'],
    ['append-field', '>=1.0.0 <2.0.0', 'multer'],
    ['type-is', '>=1.6.18 <2.0.0', 'multer'],
    ['media-typer', '>=0.3.0 <0.4.0'],
  ],
  help,
  // Under an older installed release, inside Nest's own range: refused naming both
  // releases (the form scripts/ci/drift.mjs leaves out at the floors).
  refusedBefore: {
    ...FIXED_IN.multerUploads,
    why: "answers file uploads with other error messages and limits (Nest's multer interceptors changed up to 12.5.0, and it runs multer 2.2.0 to 2.4.0 before 12.3.0)",
  },
  modules: {
    MulterModule: { register: readRegister, registerAsync: readRegisterAsync },
  },
  // `imports: [MulterModule]`: `@Module({})`, nothing provided.
  staticModules: ['MulterModule'],
  enhancerFactories: {
    FileInterceptor: (context, call) => readInterceptor(context, call, 'FileInterceptor'),
    FilesInterceptor: (context, call) => readInterceptor(context, call, 'FilesInterceptor'),
    FileFieldsInterceptor: (context, call) => readInterceptor(context, call, 'FileFieldsInterceptor'),
    AnyFilesInterceptor: (context, call) => readInterceptor(context, call, 'AnyFilesInterceptor'),
    NoFilesInterceptor: (context, call) => readInterceptor(context, call, 'NoFilesInterceptor'),
  },
};

/** `MulterModule.register(options = {})`: `{ provide: MULTER_MODULE_OPTIONS, useFactory: () => options }`. */
function readRegister(context, call) {
  const [arg, ...extra] = call.arguments;
  for (const node of extra) context.report(node, '`MulterModule.register()` takes one options object');
  if (extra.length > 0) return null;
  if (!arg) {
    context.provide({ kind: 'useValue', token: OPTIONS_TOKEN, value: { kind: 'object', properties: [] }, source: context.bag.source(call) });
    return {};
  }
  const entries = objectEntries(context.project, arg);
  if (!(entries instanceof Problem)) {
    for (const { key, keyNode, node } of entries) {
      if (Object.hasOwn(REFUSED, key) && !isNullish(context.project, node)) context.report(keyNode, REFUSED[key]);
    }
  }
  const value = compileValue(context, arg);
  if (!value) return null;
  context.provide({ kind: 'useValue', token: OPTIONS_TOKEN, value, source: context.bag.source(arg) });
  return {};
}

/** `MulterModule.registerAsync({ imports, inject, useFactory })` */
function readRegisterAsync(context, call) {
  const { project, report } = context;
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`MulterModule.registerAsync()` takes one options object');
  if (!arg) {
    report(call, '`MulterModule.registerAsync()` needs an options object');
    return null;
  }
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`MulterModule.registerAsync()\` ${entries.message}`);
    return null;
  }
  let useFactory = null;
  let inject;
  for (const { key, keyNode, node } of entries) {
    if (key === 'useFactory') {
      useFactory = node;
    } else if (key === 'inject') {
      inject = node;
    } else if (key === 'imports') {
      const list = unwrap(node);
      if (!ts.isArrayLiteralExpression(list)) report(node, '`imports` must be an array literal here');
      else context.imports([...list.elements]);
    } else if (key === 'useClass' || key === 'useExisting') {
      report(keyNode, `\`${key}\` is not supported yet: nest-ultrafast reads \`useFactory\` (with \`inject\`)`);
    } else {
      report(keyNode, `\`${key}\` is not an option of \`MulterModule.registerAsync()\` that nest-ultrafast supports`);
    }
  }
  if (!useFactory) {
    report(arg, '`MulterModule.registerAsync()` is supported with `useFactory` here');
    return null;
  }
  const provider = context.factoryProvider(OPTIONS_TOKEN, useFactory, inject);
  if (!provider) return null;
  context.provide(provider);
  return {};
}

function compileValue(context, node) {
  return compileExpression(context.project, node, context.bag, [], node);
}

function isNullish(project, node) {
  const value = literal(project, node);
  return value === undefined || value === null;
}

/**
 * `FileInterceptor(fieldName, localOptions)` and the others: `{ name, options }` of the
 * IR's package enhancer, or null after a diagnostic.
 */
function readInterceptor(context, call, name) {
  const { project, report } = context;
  const args = [...call.arguments];
  for (const arg of args) {
    if (ts.isSpreadElement(arg)) {
      report(arg, 'spread arguments are not supported here');
      return null;
    }
  }
  const string = (node, what) => {
    const value = literal(project, node);
    if (typeof value !== 'string') {
      report(node, `${what} must be a string literal here`);
      return null;
    }
    return value;
  };
  const maxCount = (node) => {
    const value = node ? literal(project, node) : undefined;
    if (value === undefined) return null;
    if (typeof value !== 'number' || !Number.isInteger(value) || value < 0) {
      report(node, '`maxCount` must be a non-negative integer literal here');
      return undefined;
    }
    return value;
  };
  let accept;
  let optionsNode;
  let expected;
  if (name === 'FileInterceptor') {
    expected = 2;
    const field = args[0] ? string(args[0], 'the field name') : (report(call, '`FileInterceptor()` needs a field name'), null);
    if (field === null) return null;
    accept = { kind: 'single', name: field };
    optionsNode = args[1];
  } else if (name === 'FilesInterceptor') {
    expected = 3;
    const field = args[0] ? string(args[0], 'the field name') : (report(call, '`FilesInterceptor()` needs a field name'), null);
    if (field === null) return null;
    const max = maxCount(args[1]);
    if (max === undefined) return null;
    accept = { kind: 'array', name: field, maxCount: max };
    optionsNode = args[2];
  } else if (name === 'FileFieldsInterceptor') {
    expected = 2;
    const list = args[0] && unwrap(args[0]);
    if (!list || !ts.isArrayLiteralExpression(list)) {
      report(args[0] ?? call, '`FileFieldsInterceptor()` takes an array literal of `{ name, maxCount }` here');
      return null;
    }
    const fields = [];
    for (const element of list.elements) {
      const entries = objectEntries(project, element);
      if (entries instanceof Problem) {
        report(entries.node, `a field of \`FileFieldsInterceptor()\` ${entries.message}`);
        return null;
      }
      let field = null;
      let max = null;
      for (const { key, keyNode, node } of entries) {
        if (key === 'name') field = string(node, 'the field name');
        else if (key === 'maxCount') max = maxCount(node);
        else {
          report(keyNode, `\`${key}\` is not a property of a field of \`FileFieldsInterceptor()\``);
          return null;
        }
        if (field === null && key === 'name') return null;
        if (max === undefined) return null;
      }
      if (field === null) {
        report(element, 'a field of `FileFieldsInterceptor()` needs a `name` here');
        return null;
      }
      fields.push([field, max]);
    }
    accept = { kind: 'fields', fields };
    optionsNode = args[1];
  } else {
    expected = 1;
    accept = { kind: name === 'AnyFilesInterceptor' ? 'any' : 'none' };
    optionsNode = args[0];
  }
  if (args.length > expected) {
    report(args[expected], `\`${name}()\` takes ${expected} argument${expected === 1 ? '' : 's'}`);
    return null;
  }
  const local = optionsNode ? readLocalOptions(context, optionsNode, name) : {};
  if (local === null) return null;
  if (!keys.has(call)) keys.set(call, `${name}#${++counter}`);
  return {
    name: keys.get(call),
    options: {
      accept,
      local,
      release: {
        from1261: !installedBefore(context.dir, '12.6.1'),
        from1270: !installedBefore(context.dir, '12.7.0'),
      },
    },
  };
}

/** `memoryStorage()` (or `multer.memoryStorage()`) of multer, without arguments. */
function isMemoryStorage(project, node) {
  const call = unwrap(node);
  if (!ts.isCallExpression(call) || call.arguments.length > 0) return false;
  const callee = unwrap(call.expression);
  const name = ts.isIdentifier(callee) ? callee : ts.isPropertyAccessExpression(callee) ? callee.name : null;
  if (!name || name.text !== 'memoryStorage') return false;
  const found = packageExport(project.checker, callee, ['multer', '@types/multer']);
  return found?.name === 'memoryStorage';
}

/** A number as JSON: `NaN`, `Infinity` and `-Infinity` as their text. */
function encodeNumber(value) {
  return Number.isFinite(value) ? value : String(value);
}

/**
 * A number the build can compute: a numeric literal, or `+ - * / % **` and parentheses
 * over such (`1024 * 1024`), through `const`s. Undefined when it is none.
 */
function constantNumber(project, node) {
  const value = literal(project, node);
  if (typeof value === 'number') return value;
  if (value === null || value === undefined) return value === null ? null : undefined;
  const inner = unwrap(followConst(project.checker, node));
  if (ts.isParenthesizedExpression(inner)) return constantNumber(project, inner.expression);
  if (ts.isBinaryExpression(inner)) {
    const left = constantNumber(project, inner.left);
    const right = constantNumber(project, inner.right);
    if (typeof left !== 'number' || typeof right !== 'number') return Problem;
    switch (inner.operatorToken.kind) {
      case ts.SyntaxKind.PlusToken: return left + right;
      case ts.SyntaxKind.MinusToken: return left - right;
      case ts.SyntaxKind.AsteriskToken: return left * right;
      case ts.SyntaxKind.SlashToken: return left / right;
      case ts.SyntaxKind.PercentToken: return left % right;
      case ts.SyntaxKind.AsteriskAsteriskToken: return left ** right;
      default: return Problem;
    }
  }
  if (ts.isIdentifier(inner) && ['NaN', 'Infinity'].includes(inner.text)) return inner.text === 'NaN' ? NaN : Infinity;
  if (ts.isPropertyAccessExpression(inner) && ts.isIdentifier(inner.expression) && inner.expression.text === 'Number') {
    const constants = { MAX_SAFE_INTEGER: Number.MAX_SAFE_INTEGER, POSITIVE_INFINITY: Infinity, NaN };
    if (Object.hasOwn(constants, inner.name.text)) return constants[inner.name.text];
  }
  return Problem;
}

/** An interceptor's own options: `{ limits?, preservePath?, defParamCharset?, defCharset? }`, or null. */
function readLocalOptions(context, node, name) {
  const { project, report } = context;
  if (isNullish(project, node)) return {};
  const entries = objectEntries(project, node);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`${name}()\` ${entries.message}`);
    return null;
  }
  const out = {};
  let ok = true;
  for (const { key, keyNode, node: value } of entries) {
    if (key === 'storage' && isMemoryStorage(project, value)) {
      // multer's default: `memoryStorage()` of multer, written out.
    } else if (Object.hasOwn(REFUSED, key)) {
      if (!isNullish(project, value)) {
        report(keyNode, REFUSED[key]);
        ok = false;
      }
    } else if (key === 'limits') {
      const limits = unwrap(value);
      if (isNullish(project, limits)) {
        out.limits = null;
        continue;
      }
      if (ts.isArrowFunction(limits) || ts.isFunctionExpression(limits)) {
        report(value, '`limits` as a function of the request is not supported yet');
        ok = false;
        continue;
      }
      const limitEntries = objectEntries(project, limits);
      if (limitEntries instanceof Problem) {
        report(limitEntries.node, `\`limits\` ${limitEntries.message}`);
        ok = false;
        continue;
      }
      out.limits = [];
      for (const { key: limitKey, keyNode: limitKeyNode, node: limitNode } of limitEntries) {
        if (!LIMITS.has(limitKey)) {
          report(limitKeyNode, `\`${limitKey}\` is not a limit of multer that nest-ultrafast reads`);
          ok = false;
          continue;
        }
        const number = constantNumber(project, limitNode);
        if (number === Problem) {
          report(limitNode, `\`limits.${limitKey}\` must be a number the build can compute (a literal, or arithmetic on literals)`);
          ok = false;
          continue;
        }
        out.limits.push([limitKey, number === undefined ? 'undefined' : number === null ? null : encodeNumber(number)]);
      }
    } else if (key === 'preservePath' || key === 'defParamCharset' || key === 'defCharset') {
      const v = literal(project, value);
      if (v instanceof Problem || (v !== undefined && v !== null && typeof v === 'object')) {
        report(value, `\`${key}\` must be a literal here`);
        ok = false;
      } else if (v !== undefined && v !== null) {
        if (key !== 'preservePath' && typeof v !== 'string' && v) {
          report(value, `\`${key}\` must be a string here`);
          ok = false;
        } else {
          out[key] = v;
        }
      }
    } else if (key === 'highWaterMark' || key === 'fileHwm') {
      // Only how the streams buffer: nothing a request can see.
    } else {
      report(keyNode, `\`${key}\` is not an option of multer that nest-ultrafast reads`);
      ok = false;
    }
  }
  return ok ? out : null;
}
