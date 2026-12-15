// @nestjs/jwt: `JwtModule.register(options)`, `JwtModule.registerAsync({ imports, inject,
// useFactory, global })`, `JwtModule` imported by itself, and `JwtService`'s `sign`,
// `signAsync`, `verify`, `verifyAsync` and `decode`.
//
// The module's options are the application's own value, read by the service on every
// call (crates/nest-ultrafast-runtime/src/packages/jwt): `register()`'s object becomes
// the module's `JWT_MODULE_OPTIONS` provider as a `useValue` (it is evaluated where the
// module's class is defined, as in Node), `registerAsync()`'s factory a `useFactory`
// with its `inject` list, and its `imports` the module's imports. Only `global` must be
// known when the application is built. What the runtime does not reproduce
// (`secretOrKeyProvider`, the deprecated `secretOrPrivateKey`, `useClass`/`useExisting`,
// `extraProviders`) fails the build where it is written when it is written in the call;
// a secret that is a PEM key is refused when it is used.

import ts from 'typescript';

import { compileExpression } from '../handler.mjs';
import { Problem, literal, objectEntries, unwrap } from './values.mjs';

const SPECIFIER = '@nestjs/jwt';
/** The token of the module's options (`jwt.constants.js`). */
const OPTIONS_TOKEN = { kind: 'string', value: 'JWT_MODULE_OPTIONS' };
/** Options of the module that the runtime does not reproduce. */
const REFUSED = {
  secretOrKeyProvider: '`secretOrKeyProvider` is not supported: nest-ultrafast signs and verifies with a `secret` (HMAC: HS256, HS384, HS512)',
  secretOrPrivateKey: '`secretOrPrivateKey` is deprecated by @nestjs/jwt and not supported: use `secret`',
};

export default {
  specifier: SPECIFIER,
  versions: ['>=12.0.5 <13.0.0'],
  // jsonwebtoken (9.0.2 and 9.0.3 have the same sign.js, verify.js and decode.js) and
  // the time span parser it calls. jws and jwa float under jsonwebtoken's own caret
  // ranges (jws ^3.2.2 for 9.0.2, ^4.0.1 for 9.0.3), which the drift workflow watches.
  runtime: [['jsonwebtoken', '>=9.0.2 <10.0.0'], ['ms', '>=2.1.3 <3.0.0']],
  help: 'nest-ultrafast reads `JwtModule.register(options)`, `JwtModule.registerAsync({ imports, inject, useFactory, global })`, `JwtModule` imported by itself, and `sign`, `signAsync`, `verify`, `verifyAsync` and `decode` of `JwtService` with a `secret` (HMAC: HS256, HS384, HS512); `global` must be `true` or `false` as written',
  modules: {
    JwtModule: { register: readRegister, registerAsync: readRegisterAsync },
  },
  // `imports: [JwtModule]`: the class's own metadata, which provides and exports
  // `JwtService` (with options `{}`, unless a global module provides them).
  staticModules: ['JwtModule'],
  injectables: {
    JwtService: { methods: ['sign', 'signAsync', 'verify', 'verifyAsync', 'decode'] },
  },
};

/** `global` as written: a boolean, or undefined for none. Reports anything else. */
function readGlobal(project, node, report) {
  const value = literal(project, node);
  if (value instanceof Problem) {
    report(value.node, `\`global\`: ${value.message}`);
    return undefined;
  }
  if (value !== undefined && typeof value !== 'boolean') {
    report(node, '`global` must be `true` or `false` here');
    return undefined;
  }
  return value;
}

/** Whether the application imports @nestjs/config, which loads env files partway through loading the files. */
function loadsEnvFiles(project) {
  return project.program
    .getSourceFiles()
    .some((file) => !file.isDeclarationFile && !file.fileName.includes('/node_modules/') && file.statements.some((s) => ts.isImportDeclaration(s) && ts.isStringLiteral(s.moduleSpecifier) && s.moduleSpecifier.text === '@nestjs/config'));
}

/** `JwtModule.register(options)` */
function readRegister(context, call) {
  const { project, report } = context;
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`JwtModule.register()` takes one options object');
  if (!arg) {
    // `options.global` of `undefined` throws where the module's class is defined.
    report(call, '`JwtModule.register()` needs an options object');
    return null;
  }
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`JwtModule.register()\` ${entries.message}`);
    return null;
  }
  let global;
  for (const { key, keyNode, node } of entries) {
    if (Object.hasOwn(REFUSED, key)) report(keyNode, REFUSED[key]);
    else if (key === 'global') global = readGlobal(project, node, report);
  }
  // The object is evaluated where the module's class is defined, before
  // `ConfigModule.forRoot()` has loaded the env files when that runs later.
  if (loadsEnvFiles(project)) {
    const visit = (node) => {
      if (ts.isPropertyAccessExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === 'process' && node.name.text === 'env') {
        report(node, '`JwtModule.register()` reads `process.env` where the module is defined: whether @nestjs/config has loaded the env files by then depends on the order Node loads the files in, which is not reproduced yet; read it in `JwtModule.registerAsync({ inject: [ConfigService], useFactory })`');
        return;
      }
      if (ts.isCallExpression(node) || ts.isNewExpression(node)) {
        report(node, '`JwtModule.register()` calls a function where the module is defined: with @nestjs/config, what it reads from `process.env` depends on the order Node loads the files in; use `JwtModule.registerAsync()`');
        return;
      }
      ts.forEachChild(node, visit);
    };
    visit(arg);
  }
  const value = compileExpression(project, arg, context.bag, [], arg);
  if (!value) return null;
  context.provide({ kind: 'useValue', token: OPTIONS_TOKEN, value, source: context.bag.source(arg) });
  return { global: global ?? false };
}

/** `JwtModule.registerAsync({ imports, inject, useFactory, global })` */
function readRegisterAsync(context, call) {
  const { project, report } = context;
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`JwtModule.registerAsync()` takes one options object');
  if (!arg) {
    report(call, '`JwtModule.registerAsync()` needs an options object');
    return null;
  }
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`JwtModule.registerAsync()\` ${entries.message}`);
    return null;
  }
  let global;
  let useFactory = null;
  let inject;
  for (const { key, keyNode, node } of entries) {
    if (key === 'global') {
      global = readGlobal(project, node, report);
    } else if (key === 'useFactory') {
      useFactory = node;
    } else if (key === 'inject') {
      inject = node;
    } else if (key === 'imports') {
      const list = unwrap(node);
      if (!ts.isArrayLiteralExpression(list)) {
        report(node, '`imports` must be an array literal here');
      } else {
        context.imports([...list.elements]);
      }
    } else if (key === 'useClass' || key === 'useExisting') {
      report(keyNode, `\`${key}\` is not supported yet: nest-ultrafast reads \`useFactory\` (with \`inject\`)`);
    } else if (key === 'extraProviders') {
      report(keyNode, '`extraProviders` is not supported yet');
    } else {
      report(keyNode, `\`${key}\` is not an option of \`JwtModule.registerAsync()\` that nest-ultrafast supports`);
    }
  }
  if (!useFactory) {
    report(arg, '`JwtModule.registerAsync()` is supported with `useFactory` here');
    return null;
  }
  const provider = context.factoryProvider(OPTIONS_TOKEN, useFactory, inject);
  if (!provider) return null;
  context.provide(provider);
  return { global: global ?? false };
}
