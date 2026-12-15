// @nestjs/typeorm and typeorm: `TypeOrmModule.forRoot(options)` and
// `TypeOrmModule.forRootAsync({ imports, inject, useFactory })` on Postgres, the
// `DataSource` they provide (injected by type or with `@InjectDataSource()`), and its
// `query(sql, parameters)`.
//
// The module's options are the application's own value, as for @nestjs/jwt:
// `forRoot()`'s object becomes the module's `TYPEORM_MODULE_OPTIONS` provider as a
// `useValue`, `forRootAsync()`'s factory a `useFactory` with its `inject` list, and its
// `imports` the module's imports. The runtime (crates/nest-ultrafast-runtime/src/packages/
// typeorm) reads them when the data source is created and refuses, naming it, every
// option it does not reproduce; what is written as a literal in the call is checked here,
// where it is written: another `type` than `'postgres'`, `synchronize`/`migrationsRun`/
// `logging` other than `false`, entities, TLS, pool and naming options. TypeORM's
// `DataSource` is declared in `typeorm`, whose registry entry below names the
// @nestjs/typeorm module that provides it.

import ts from 'typescript';

import { compileExpression } from '../handler.mjs';
import { Problem, literal, objectEntries, unwrap } from './values.mjs';

const SPECIFIER = '@nestjs/typeorm';
/** The token of the module's options (`typeorm.constants.js`). */
const OPTIONS_TOKEN = { kind: 'string', value: 'TYPEORM_MODULE_OPTIONS' };
// Both majors the corpus uses: the startup statements, `query()`'s statements and its
// results of difftest/apps/orm-typeorm-* are the same with 0.3.31 and 1.1.3 (the Node
// oracle's statement log and responses compared line by line at M13 T1).
const TYPEORM_RANGES = ['>=0.3.31 <0.4.0', '>=1.1.3 <2.0.0'];
const PG_RANGE = '>=8.23.1 <9.0.0';

/** Options of the data source the runtime reproduces (`type` must be `'postgres'`). */
const SUPPORTED = new Set(['type', 'url', 'host', 'port', 'username', 'password', 'database', 'synchronize', 'migrationsRun', 'logging', 'entities', 'autoLoadEntities', 'retryAttempts', 'retryDelay']);
/** Options that must be `false` (or absent), with why. */
const FALSE_ONLY = {
  synchronize: '`synchronize: true` is not supported: TypeORM would create and alter tables from the entities (its schema builder is not reproduced)',
  migrationsRun: '`migrationsRun` is not supported yet',
  logging: '`logging` is not supported yet: TypeORM would print every query',
  autoLoadEntities: '`autoLoadEntities` is not supported yet: entities come with a later slice',
};
/** Options refused with a reason of their own. */
const REFUSED = {
  ssl: 'TLS (`ssl`) is not supported: nest-ultrafast connects to Postgres without TLS',
  extra: '`extra` (node-pg pool options) is not supported',
  name: 'named data sources (`name`) are not supported yet',
  entities: 'entities are not supported yet',
};

const HELP = `nest-ultrafast reads \`TypeOrmModule.forRoot(options)\` and \`TypeOrmModule.forRootAsync({ imports, inject, useFactory })\` with \`type: 'postgres'\`, \`url\` or \`host\`/\`port\`/\`username\`/\`password\`/\`database\`, \`synchronize\`/\`migrationsRun\`/\`logging\` false, \`retryAttempts\`/\`retryDelay\`; \`DataSource\` (injected by type or with \`@InjectDataSource()\`) and its \`query(sql, parameters)\`; typeorm ${TYPEORM_RANGES.join(' or ')} with pg ${PG_RANGE}`;

export default {
  specifier: SPECIFIER,
  versions: ['>=12.0.3 <13.0.0'],
  // TypeORM loads the driver with `require('pg')` from its own directory.
  runtime: [['typeorm', TYPEORM_RANGES], ['pg', PG_RANGE]],
  help: HELP,
  modules: {
    TypeOrmModule: { forRoot: readForRoot, forRootAsync: readForRootAsync },
  },
  // `@InjectDataSource()` = `@Inject(getDataSourceToken())`: the `DataSource` class.
  injectors: { InjectDataSource: readInjectDataSource },
};

/** typeorm itself: the `DataSource` the module provides is declared there. */
export const typeorm = {
  specifier: 'typeorm',
  versions: TYPEORM_RANGES,
  runtime: [['pg', PG_RANGE]],
  // Its tokens are provided by @nestjs/typeorm's module.
  tokenSpecifier: SPECIFIER,
  help: HELP,
  modules: {},
  injectables: {
    DataSource: { methods: ['query'] },
  },
};

/** `@InjectDataSource()` (the default data source): its token. */
function readInjectDataSource({ report }, args, node) {
  if (args.length > 0) {
    report(args[0], 'named data sources (`@InjectDataSource(name)`) are not supported yet');
    return null;
  }
  return { kind: 'package', specifier: SPECIFIER, name: 'DataSource' };
}

/** Checks the entries of an options object literal (of `forRoot()` or a factory's result). */
function checkOptions(project, node, report, where) {
  const entries = objectEntries(project, node);
  if (entries instanceof Problem) return;
  for (const { key, keyNode, node: value } of entries) {
    if (Object.hasOwn(REFUSED, key) && !(key === 'entities' && isEmptyArray(value))) {
      report(keyNode, REFUSED[key]);
    } else if (!SUPPORTED.has(key)) {
      report(keyNode, `\`${key}\` is not an option of ${where} that nest-ultrafast supports`);
    } else if (key === 'type') {
      const type = literal(project, value);
      if (!(type instanceof Problem) && type !== 'postgres') report(value, `\`type: ${JSON.stringify(type)}\` is not supported: nest-ultrafast reproduces TypeORM's \`postgres\` driver only`);
    } else if (Object.hasOwn(FALSE_ONLY, key)) {
      const v = literal(project, value);
      if (v instanceof Problem || (v !== false && v !== undefined)) report(value, FALSE_ONLY[key]);
    }
  }
}

function isEmptyArray(node) {
  node = unwrap(node);
  return ts.isArrayLiteralExpression(node) && node.elements.length === 0;
}

/** Whether the application imports @nestjs/config, which loads env files partway through loading the files. */
function loadsEnvFiles(project) {
  return project.program
    .getSourceFiles()
    .some((file) => !file.isDeclarationFile && !file.fileName.includes('/node_modules/') && file.statements.some((s) => ts.isImportDeclaration(s) && ts.isStringLiteral(s.moduleSpecifier) && s.moduleSpecifier.text === '@nestjs/config'));
}

/** `TypeOrmModule.forRoot(options)` */
function readForRoot(context, call) {
  const { project, report } = context;
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`TypeOrmModule.forRoot()` takes one options object');
  if (!arg) {
    report(call, '`TypeOrmModule.forRoot()` without options reads ormconfig files and environment variables, which is not supported: pass the options');
    return null;
  }
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`TypeOrmModule.forRoot()\` ${entries.message}`);
    return null;
  }
  checkOptions(project, arg, report, '`TypeOrmModule.forRoot()`');
  // The object is evaluated where the module's class is defined, before
  // `ConfigModule.forRoot()` has loaded the env files when that runs later.
  if (loadsEnvFiles(project)) {
    const visit = (node) => {
      if (ts.isPropertyAccessExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === 'process' && node.name.text === 'env') {
        report(node, '`TypeOrmModule.forRoot()` reads `process.env` where the module is defined: whether @nestjs/config has loaded the env files by then depends on the order Node loads the files in, which is not reproduced yet; read it in `TypeOrmModule.forRootAsync({ inject: [ConfigService], useFactory })`');
        return;
      }
      ts.forEachChild(node, visit);
    };
    visit(arg);
  }
  const value = compileExpression(project, arg, context.bag, [], arg);
  if (!value) return null;
  context.provide({ kind: 'useValue', token: OPTIONS_TOKEN, value, source: context.bag.source(arg) });
  return {};
}

/** `TypeOrmModule.forRootAsync({ imports, inject, useFactory })` */
function readForRootAsync(context, call) {
  const { project, report } = context;
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`TypeOrmModule.forRootAsync()` takes one options object');
  if (!arg) {
    report(call, '`TypeOrmModule.forRootAsync()` needs an options object');
    return null;
  }
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`TypeOrmModule.forRootAsync()\` ${entries.message}`);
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
    } else if (key === 'name') {
      report(keyNode, REFUSED.name);
    } else if (key === 'dataSourceFactory') {
      report(keyNode, '`dataSourceFactory` is not supported: nest-ultrafast creates the data source itself');
    } else if (key === 'extraProviders') {
      report(keyNode, '`extraProviders` is not supported yet');
    } else {
      report(keyNode, `\`${key}\` is not an option of \`TypeOrmModule.forRootAsync()\` that nest-ultrafast supports`);
    }
  }
  if (!useFactory) {
    report(arg, '`TypeOrmModule.forRootAsync()` is supported with `useFactory` here');
    return null;
  }
  // A factory that returns an object literal: its options are checked where they are written.
  const factory = unwrap(useFactory);
  if ((ts.isArrowFunction(factory) || ts.isFunctionExpression(factory)) && factory.body) {
    const returned = [];
    if (ts.isBlock(factory.body)) {
      const visit = (node) => {
        if (ts.isFunctionLike(node)) return;
        if (ts.isReturnStatement(node) && node.expression) returned.push(node.expression);
        ts.forEachChild(node, visit);
      };
      ts.forEachChild(factory.body, visit);
    } else {
      returned.push(factory.body);
    }
    for (const expression of returned) {
      const object = unwrap(expression);
      if (ts.isObjectLiteralExpression(object)) checkOptions(project, object, report, 'the options `useFactory` returns');
    }
  }
  const provider = context.factoryProvider(OPTIONS_TOKEN, useFactory, inject);
  if (!provider) return null;
  context.provide(provider);
  return {};
}
