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
//
// Entities (M13 T2): the classes decorated with typeorm's `@Entity()` are read here,
// as TypeORM's `EntityMetadataBuilder` builds them from the decorators' metadata
// (`DefaultNamingStrategy` names, columns in declaration order followed by the join
// columns relations add, relations), and handed to the runtime as JSON with the
// data source (`forRoot`'s IR options `metadata`). Where the application lists them
// (`entities: [User]`) an entity class is a value standing for the class.
// `TypeOrmModule.forFeature([User])` provides `UserRepository`
// (`@InjectRepository(User)`), whose find methods run with the find operators
// (`In`, `IsNull`, ...) as package functions.

import { createRequire } from 'node:module';
import path from 'node:path';

import ts from 'typescript';

import { compileExpression, loadedByPackage } from '../handler.mjs';
import { resolveSymbol } from '../symbols.mjs';
import { packageDirOf, readVersion } from '../versions.mjs';
import { Problem, literal, objectEntries, unwrap } from './values.mjs';

const SPECIFIER = '@nestjs/typeorm';
/** The token of the module's options (`typeorm.constants.js`). */
const OPTIONS_TOKEN = { kind: 'string', value: 'TYPEORM_MODULE_OPTIONS' };
// Both majors the corpus uses: the startup statements, `query()`'s statements and its
// results of difftest/apps/orm-typeorm-* are the same with 0.3.31 and 1.1.3 (the Node
// oracle's statement log and responses compared line by line at M13 T1).
const TYPEORM_RANGES = ['>=0.3.31 <0.4.0', '>=1.1.3 <2.0.0'];
// pg 8.21.0 (scrape-dojo's) sends and parses the same for these forms: difftest/apps/
// orm-typeorm-basic and orm-typeorm-read with pg 8.21.0 matched their Node oracles (M13 T2).
const PG_RANGE = '>=8.21.0 <9.0.0';

/** The methods of `Repository` the runtime reproduces: finds (M13 T2) and writes (M13 T3). */
const REPOSITORY_METHODS = ['find', 'findBy', 'findOne', 'findOneBy', 'findOneOrFail', 'findOneByOrFail', 'count', 'countBy', 'exists', 'existsBy', 'create', 'merge', 'save', 'insert', 'update', 'delete', 'createQueryBuilder'];
/**
 * The query builders `createQueryBuilder()` starts (M13 T4) and the methods of each the
 * runtime reproduces (crates/nest-ultrafast-runtime/src/packages/typeorm/qb.rs): their
 * calls are `typeorm.qb` package calls on the builder.
 */
const WHERE_METHODS = ['where', 'andWhere', 'orWhere', 'setParameter', 'setParameters'];
const QUERY_BUILDERS = {
  SelectQueryBuilder: ['select', 'addSelect', ...WHERE_METHODS, 'innerJoin', 'leftJoin', 'orderBy', 'addOrderBy', 'skip', 'take', 'limit', 'offset', 'getMany', 'getOne', 'getCount', 'getManyAndCount', 'getRawMany', 'getRawOne', 'insert', 'update', 'delete'],
  InsertQueryBuilder: ['values', 'orIgnore', 'execute'],
  UpdateQueryBuilder: ['set', ...WHERE_METHODS, 'execute'],
  DeleteQueryBuilder: [...WHERE_METHODS, 'execute'],
};
/** The find operators of typeorm the runtime reproduces (`packages::typeorm::call`). */
const OPERATORS = Object.fromEntries(['In', 'Not', 'IsNull', 'LessThan', 'LessThanOrEqual', 'MoreThan', 'MoreThanOrEqual', 'Like', 'ILike', 'Between', 'Equal', 'And', 'Or'].map((n) => [n, `typeorm.${n}`]));

/** Options of the data source the runtime reproduces (`type` must be `'postgres'`). */
const SUPPORTED = new Set(['type', 'url', 'host', 'port', 'username', 'password', 'database', 'synchronize', 'migrationsRun', 'migrations', 'logging', 'entities', 'autoLoadEntities', 'retryAttempts', 'retryDelay']);
/** Options that must be `false` (or absent), with why. */
const FALSE_ONLY = {
  synchronize: '`synchronize: true` is not supported: TypeORM would create and alter tables from the entities (its schema builder is not reproduced)',
  logging: '`logging` is not supported yet: TypeORM would print every query',
  autoLoadEntities: '`autoLoadEntities` is not supported yet: list the entity classes in `entities`',
};
/** Options refused with a reason of their own. */
const REFUSED = {
  ssl: 'TLS (`ssl`) is not supported: nest-ultrafast connects to Postgres without TLS',
  extra: '`extra` (node-pg pool options) is not supported',
  name: 'named data sources (`name`) are not supported yet',
};

const HELP = `nest-ultrafast reads \`TypeOrmModule.forRoot(options)\` and \`TypeOrmModule.forRootAsync({ imports, inject, useFactory })\` with \`type: 'postgres'\`, \`url\` or \`host\`/\`port\`/\`username\`/\`password\`/\`database\`, \`entities: [EntityClass, ...]\`, \`migrationsRun\` with \`migrations: [MigrationClass, join(__dirname, '<glob>')]\` (migration classes whose \`up()\` runs \`await queryRunner.query('<SQL>')\` statements), \`synchronize\`/\`logging\` false, \`retryAttempts\`/\`retryDelay\`; \`DataSource\` (injected by type or with \`@InjectDataSource()\`) and its \`query(sql, parameters)\`; \`TypeOrmModule.forFeature([EntityClass, ...])\` and \`@InjectRepository(EntityClass)\` with the repository's ${REPOSITORY_METHODS.map((m) => `\`${m}()\``).join(', ')} (find options \`select\`, \`where\` with ${Object.keys(OPERATORS).map((o) => `\`${o}\``).join(', ')}, \`order\`, \`skip\`, \`take\`; no \`relations\` and no cascades yet), its query builders' ${Object.entries(QUERY_BUILDERS).map(([name, methods]) => `\`${name}\` (${methods.map((m) => `\`${m}()\``).join(', ')})`).join(', ')} with where strings and \`:name\`/\`:...list\` parameters and joins of the main alias's relations; typeorm ${TYPEORM_RANGES.join(' or ')} with pg ${PG_RANGE}`;

export default {
  specifier: SPECIFIER,
  versions: ['>=12.0.3 <13.0.0'],
  // TypeORM loads the driver with `require('pg')` from its own directory.
  runtime: [['typeorm', TYPEORM_RANGES], ['pg', PG_RANGE]],
  help: HELP,
  modules: {
    TypeOrmModule: { forRoot: readForRoot, forRootAsync: readForRootAsync, forFeature: readForFeature },
  },
  // `@InjectDataSource()` = `@Inject(getDataSourceToken())`: the `DataSource` class;
  // `@InjectRepository(User)` = `@Inject(getRepositoryToken(User))`: `'UserRepository'`.
  injectors: { InjectDataSource: readInjectDataSource, InjectRepository: readInjectRepository },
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
    Repository: { methods: REPOSITORY_METHODS },
  },
  // Calls of these functions are `{ kind: 'package', function }` expressions.
  functions: OPERATORS,
  // Method calls on these objects are `typeorm.qb` package calls with the object, the
  // method's name and its arguments; an entity class among the arguments
  // (`update(User)`) is its `typeorm.entity` value.
  objects: Object.fromEntries(
    Object.entries(QUERY_BUILDERS).map(([name, methods]) => [name, { function: 'typeorm.qb', methods, argument: entityArgument }]),
  ),
  // An entity class where the data source's options list it, and its migrations.
  value: (project, node) => entityClassValue(project, node) ?? migrationsValue(project, node),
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
    if (Object.hasOwn(REFUSED, key)) {
      report(keyNode, REFUSED[key]);
    } else if (key === 'entities') {
      const list = unwrap(value);
      if (!ts.isArrayLiteralExpression(list)) {
        report(value, '`entities` must be an array literal of entity classes here');
      } else {
        for (const element of list.elements) {
          if (!entityDeclaration(project, element)) report(element, '`entities` entries must be entity classes (`@Entity()` classes of the application): glob paths and entity schemas are not supported yet');
        }
      }
    } else if (key === 'migrations') {
      const list = unwrap(value);
      if (!ts.isArrayLiteralExpression(list)) {
        report(value, `\`migrations\` must be an array literal here: ${MIGRATIONS_FORMS}`);
      } else {
        for (const element of list.elements) {
          const entry = unwrap(element);
          if (!ts.isIdentifier(entry) && !ts.isCallExpression(entry)) report(element, `\`migrations\` entries are ${MIGRATIONS_FORMS}: a path TypeORM would read relative to the working directory is not supported`);
        }
      }
    } else if (key === 'migrationsRun') {
      const v = literal(project, value);
      if (!(v instanceof Problem) && typeof v !== 'boolean' && v !== undefined) report(value, '`migrationsRun` must be `true` or `false`');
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
  return { metadata: entityMetadata(project, report) };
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
  return { metadata: entityMetadata(project, report) };
}

/** `TypeOrmModule.forFeature([User, ...])`: the entity classes' names. */
function readForFeature(context, call) {
  const { project, report } = context;
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, 'named data sources (`TypeOrmModule.forFeature(entities, dataSource)`) are not supported yet');
  const list = arg && unwrap(arg);
  if (!list || !ts.isArrayLiteralExpression(list)) {
    report(arg ?? call, '`TypeOrmModule.forFeature()` takes an array literal of entity classes here');
    return null;
  }
  const entities = [];
  for (const element of list.elements) {
    const declaration = entityDeclaration(project, element);
    if (!declaration) {
      report(element, '`TypeOrmModule.forFeature()` entries must be entity classes (`@Entity()` classes of the application): custom repositories and entity schemas are not supported yet');
      continue;
    }
    if (readEntity(project, declaration, report)) entities.push(declaration.name.text);
  }
  return { entities };
}

/** `@InjectRepository(User)`: `getRepositoryToken(User)`, the string `'UserRepository'`. */
function readInjectRepository({ project, report }, args, node) {
  const [entity, ...extra] = args;
  for (const arg of extra) report(arg, 'named data sources (`@InjectRepository(entity, dataSource)`) are not supported yet');
  const declaration = entity && entityDeclaration(project, entity);
  if (!declaration) {
    report(entity ?? node, '`@InjectRepository()` takes an entity class (an `@Entity()` class of the application) here');
    return null;
  }
  // The decorator runs where the class is defined: the entity must be initialized.
  const host = ts.findAncestor(node, ts.isClassLike);
  if (host && project.loads && project.loads.valueAt(host, declaration) !== 'class') {
    report(entity, `\`${declaration.name.text}\` is not initialized yet where this class is defined (a circular import): \`getRepositoryToken()\` would throw`);
    return null;
  }
  return { kind: 'string', value: `${declaration.name.text}Repository` };
}

/** An entity class passed to a query builder's method (`update(User)`), as a value. */
function entityArgument(project, node) {
  const declaration = entityDeclaration(project, node);
  return declaration ? { kind: 'package', function: 'typeorm.entity', args: [{ kind: 'string', value: declaration.name.text }] } : undefined;
}

/** An entity class where the data source's options list it (`entities: [User]`), as a value. */
function entityClassValue(project, node) {
  const list = node.parent;
  if (!list || !ts.isArrayLiteralExpression(list) || !list.parent || !ts.isPropertyAssignment(list.parent)) return undefined;
  const key = list.parent.name;
  if (!(ts.isIdentifier(key) || ts.isStringLiteral(key)) || key.text !== 'entities') return undefined;
  const declaration = entityDeclaration(project, node);
  if (!declaration) return undefined;
  return { kind: 'package', function: 'typeorm.entity', args: [{ kind: 'string', value: declaration.name.text }] };
}

// ---------------------------------------------------------------------------------
// Entities
// ---------------------------------------------------------------------------------

/** The typeorm export a decorator (or call) names: its name, or null. */
function typeormExport(checker, callee) {
  const symbol = resolveSymbol(checker, unwrap(callee));
  const declaration = symbol?.declarations?.[0];
  if (!declaration || !packageDirOf(declaration.getSourceFile().fileName, 'typeorm')) return null;
  return symbol.name;
}

/** The decorators of a node, as `{ node, callee, args, name (typeorm's export or null) }`. */
function decoratorsOf(checker, node) {
  return (ts.canHaveDecorators(node) ? ts.getDecorators(node) ?? [] : []).map((decorator) => {
    const call = ts.isCallExpression(decorator.expression) ? decorator.expression : null;
    const callee = call ? call.expression : decorator.expression;
    return { node: decorator, callee, args: call ? [...call.arguments] : null, name: typeormExport(checker, callee) };
  });
}

/** The class declaration an expression names when it is an `@Entity()` class of the application. */
function entityDeclaration(project, node) {
  node = unwrap(node);
  if (!ts.isIdentifier(node)) return null;
  const declaration = resolveSymbol(project.checker, node)?.declarations?.find(ts.isClassDeclaration);
  if (!declaration || declaration.getSourceFile().isDeclarationFile || !declaration.name) return null;
  return decoratorsOf(project.checker, declaration).some((d) => d.name === 'Entity') ? declaration : null;
}

/** TypeORM's `snakeCase()` (util/StringUtils), for table names. */
function snakeCase(text) {
  return text.replaceAll(/([A-Z])([A-Z])([a-z])/g, '$1_$2$3').replaceAll(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase();
}

/** TypeORM's `camelCase()`, for join column names (`joinColumnName`). */
function camelCase(text) {
  return text.replaceAll(/^([A-Z])|[\s-_](\w)/g, (match, p1, p2) => (p2 ? p2.toUpperCase() : p1.toLowerCase()));
}

/**
 * Postgres column types the runtime hydrates as TypeORM does (node-pg's parsers, then
 * `prepareHydratedValue`: only `date` changes), by the names TypeORM accepts.
 */
const COLUMN_TYPES = new Set(['int', 'int2', 'int4', 'int8', 'integer', 'smallint', 'bigint', 'numeric', 'decimal', 'real', 'float4', 'float8', 'double precision', 'varchar', 'character varying', 'char', 'character', 'text', 'uuid', 'boolean', 'bool', 'timestamp', 'timestamptz', 'timestamp with time zone', 'timestamp without time zone', 'date', 'json', 'jsonb']);
/** Column options that change nothing a read sees (schema and DDL details). */
const COLUMN_OPTIONS = new Set(['type', 'name', 'nullable', 'default', 'unique', 'length', 'precision', 'scale', 'comment', 'charset', 'collation', 'primaryKeyConstraintName', 'foreignKeyConstraintName']);
const COLUMN_DECORATORS = new Set(['Column', 'PrimaryColumn', 'PrimaryGeneratedColumn', 'CreateDateColumn', 'UpdateDateColumn']);
const RELATION_DECORATORS = { ManyToOne: 'many-to-one', OneToMany: 'one-to-many', OneToOne: 'one-to-one' };
/** Relation options that change nothing a read without joins sees. */
const RELATION_OPTIONS = new Set(['nullable', 'onDelete', 'onUpdate', 'cascade', 'orphanedRowAction', 'deferrable', 'createForeignKeyConstraints']);
const ENTITY_HELP = `nest-ultrafast reads entity classes with \`@Entity()\`/\`@Entity(name)\`, \`@Column\`, \`@PrimaryColumn\`, \`@PrimaryGeneratedColumn()\`/\`('increment')\`/\`('uuid')\`, \`@CreateDateColumn\`, \`@UpdateDateColumn\` of the postgres types ${[...COLUMN_TYPES].join(', ')}, \`@ManyToOne\`/\`@OneToMany\`/\`@OneToOne\` with \`@JoinColumn({ name })\`, and \`@Index\`/\`@Unique\`/\`@Check\`; fields only (no methods, accessors, constructor or base class)`;

const entityCache = new WeakMap();

/**
 * The type TypeScript writes as `design:type` for a property (its `serializeTypeNode`:
 * a union of the same primitive's keywords and literals is that primitive; `null` and
 * `undefined` are left out only without `strictNullChecks`, else the union is `Object`),
 * as TypeORM maps it to a column type, or null (`Object`: TypeORM cannot use it).
 */
function designType(project, member) {
  const { checker } = project;
  const options = project.program.getCompilerOptions();
  const strictNulls = options.strictNullChecks ?? options.strict ?? false;
  const one = (node) => {
    while (ts.isParenthesizedTypeNode(node)) node = node.type;
    if (node.kind === ts.SyntaxKind.StringKeyword) return 'varchar';
    if (node.kind === ts.SyntaxKind.NumberKeyword) return 'integer';
    if (node.kind === ts.SyntaxKind.BooleanKeyword) return 'boolean';
    if (ts.isLiteralTypeNode(node)) {
      const literal = node.literal;
      if (ts.isStringLiteral(literal) || ts.isNoSubstitutionTemplateLiteral(literal)) return 'varchar';
      if (ts.isNumericLiteral(literal)) return 'integer';
      if (literal.kind === ts.SyntaxKind.TrueKeyword || literal.kind === ts.SyntaxKind.FalseKeyword) return 'boolean';
      if (literal.kind === ts.SyntaxKind.NullKeyword) return strictNulls ? null : 'skip';
      return null;
    }
    if (node.kind === ts.SyntaxKind.UndefinedKeyword) return strictNulls ? null : 'skip';
    if (ts.isTypeReferenceNode(node) && ts.isIdentifier(node.typeName) && node.typeName.text === 'Date' && !node.typeArguments) {
      const declaration = resolveSymbol(checker, node.typeName)?.declarations?.[0];
      if (declaration && project.program.isSourceFileDefaultLibrary(declaration.getSourceFile())) return 'timestamp';
    }
    return null;
  };
  if (!member.type) return null;
  let type = member.type;
  while (ts.isParenthesizedTypeNode(type)) type = type.type;
  if (!ts.isUnionTypeNode(type)) {
    const found = one(type);
    return found === 'skip' ? null : found;
  }
  const parts = type.types.map(one).filter((t) => t !== 'skip');
  return parts.length > 0 && parts.every((t) => t !== null && t === parts[0]) ? parts[0] : null;
}

/**
 * The metadata of an entity class, as `EntityMetadataBuilder` would build its own part
 * (columns, relations as declared; join columns come with `entityMetadata()`), or null
 * after reporting what is not supported.
 */
function readEntity(project, declaration, report) {
  if (entityCache.has(declaration)) return entityCache.get(declaration);
  const { checker } = project;
  const problems = [];
  const fail = (node, message) => problems.push({ node, message: `${message} (entity \`${declaration.name.text}\`)` });
  const name = declaration.name.text;
  let table = snakeCase(name);
  for (const decorator of decoratorsOf(checker, declaration)) {
    if (decorator.name === 'Entity') {
      if (decorator.args === null) {
        fail(decorator.node, '`@Entity` must be called: `@Entity()`');
        continue;
      }
      const [first, ...rest] = decorator.args;
      if (rest.length > 0) fail(rest[0], '`@Entity(name, options)` options are not supported yet');
      if (first) {
        const value = literal(project, first);
        if (typeof value === 'string') table = value;
        else if (value && typeof value === 'object' && !Array.isArray(value) && !(value instanceof Problem)) {
          for (const key of Object.keys(value)) {
            if (key !== 'name') fail(first, `the \`@Entity()\` option \`${key}\` is not supported yet`);
          }
          if (typeof value.name === 'string') table = value.name;
        } else fail(first, '`@Entity()` takes a table name or `{ name }` here');
      }
    } else if (decorator.name === 'Index' || decorator.name === 'Unique' || decorator.name === 'Check') {
      // Schema metadata only (no `synchronize`); its arguments run when the class is defined.
      for (const arg of decorator.args ?? []) {
        if (literal(project, arg) instanceof Problem && !ts.isArrowFunction(unwrap(arg))) fail(arg, `\`@${decorator.name}()\` takes literals here`);
      }
    } else if (!isSwagger(checker, decorator)) {
      fail(decorator.node, `\`@${decorator.callee.getText()}\` on an entity class is not supported yet`);
    }
  }
  if (declaration.heritageClauses?.some((c) => c.token === ts.SyntaxKind.ExtendsKeyword)) fail(declaration.heritageClauses[0], 'entity classes that extend another class are not supported yet');
  const columns = [];
  const relations = [];
  const joins = new Map();
  // The fields `new Entity()` defines (`repository.create()`), in declaration order.
  const fields = [];
  let initialized = false;
  for (const member of declaration.members) {
    const decorators = decoratorsOf(checker, member);
    if (ts.isPropertyDeclaration(member) && ts.isIdentifier(member.name) && !(ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword || m.kind === ts.SyntaxKind.DeclareKeyword)) {
      fields.push(member.name.text);
      if (member.initializer) initialized = true;
    }
    if (!ts.isPropertyDeclaration(member)) {
      if (!ts.isSemicolonClassElement(member)) fail(member, 'methods, accessors and constructors of entity classes are not supported yet: TypeORM creates entities with `Object.create(prototype)`');
      continue;
    }
    if ((ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword)) {
      fail(member, 'static members of entity classes are not supported yet');
      continue;
    }
    const property = ts.isIdentifier(member.name) ? member.name.text : null;
    for (const decorator of decorators) {
      if (decorator.name === null) {
        if (!isSwagger(checker, decorator)) fail(decorator.node, `\`@${decorator.callee.getText()}\` on an entity field is not supported yet`);
        continue;
      }
      if (property === null) {
        fail(member.name, 'entity fields need plain names');
        break;
      }
      if (decorator.args === null) {
        fail(decorator.node, `\`@${decorator.name}\` must be called`);
        continue;
      }
      if (COLUMN_DECORATORS.has(decorator.name)) {
        const column = readColumn(project, member, property, decorator, fail);
        if (column) columns.push(column);
      } else if (Object.hasOwn(RELATION_DECORATORS, decorator.name)) {
        const relation = readRelation(project, member, property, decorator, fail);
        if (relation) relations.push(relation);
      } else if (decorator.name === 'JoinColumn') {
        const [options, ...rest] = decorator.args;
        const value = options ? literal(project, options) : {};
        if (rest.length > 0 || value instanceof Problem || Array.isArray(value) || typeof value !== 'object' || value === null) {
          fail(decorator.node, '`@JoinColumn()` takes `{ name }` here');
          continue;
        }
        for (const key of Object.keys(value)) {
          if (key !== 'name' && key !== 'foreignKeyConstraintName') fail(options, `the \`@JoinColumn()\` option \`${key}\` is not supported yet`);
        }
        joins.set(property, typeof value.name === 'string' ? value.name : null);
      } else if (decorator.name !== 'Index') {
        fail(decorator.node, `\`@${decorator.name}()\` is not supported yet`);
      }
    }
  }
  for (const relation of relations) {
    if (joins.has(relation.property)) {
      if (relation.kind === 'one-to-many') fail(declaration, `\`@JoinColumn()\` on the one-to-many relation \`${relation.property}\``);
      relation.owner = true;
      relation.joinName = joins.get(relation.property);
    } else relation.owner = relation.kind === 'many-to-one';
  }
  for (const property of joins.keys()) {
    if (!relations.some((r) => r.property === property)) fail(declaration, `\`@JoinColumn()\` on \`${property}\`, which is no relation`);
  }
  if (!columns.some((c) => c.primary)) fail(declaration.name, 'an entity without a primary column (TypeORM refuses it)');
  for (const { node, message } of problems) report(node, message);
  const options = project.program.getCompilerOptions();
  const defineFields = options.useDefineForClassFields ?? (options.target ?? ts.ScriptTarget.ES5) >= ts.ScriptTarget.ES2022;
  const entity = problems.length > 0 ? null : { name, table, columns, relations, fields, defineFields, initialized };
  entityCache.set(declaration, entity);
  return entity;
}


function isSwagger(checker, decorator) {
  const symbol = resolveSymbol(checker, unwrap(decorator.callee));
  const file = symbol?.declarations?.[0]?.getSourceFile().fileName;
  return Boolean(file && packageDirOf(file, '@nestjs/swagger'));
}

/** One `@Column`-like decorator. */
function readColumn(project, member, property, decorator, fail) {
  const { checker } = project;
  let options = {};
  let type = null;
  let generation = null;
  const args = decorator.args;
  let at = 0;
  if (decorator.name === 'PrimaryGeneratedColumn') {
    const first = args[0] && literal(project, args[0]);
    if (typeof first === 'string') {
      at = 1;
      if (first === 'increment' || first === 'uuid') generation = first;
      else {
        fail(args[0], `\`@PrimaryGeneratedColumn('${first}')\` is not supported yet`);
        return null;
      }
    } else generation = 'increment';
  } else if (args[0] && typeof literal(project, args[0]) === 'string') {
    if (decorator.name === 'CreateDateColumn' || decorator.name === 'UpdateDateColumn') {
      fail(args[0], `\`@${decorator.name}()\` takes options only`);
      return null;
    }
    type = literal(project, args[0]);
    at = 1;
  }
  if (args.length > at + 1) {
    fail(args[at + 1], `\`@${decorator.name}()\` takes at most a type and options`);
    return null;
  }
  if (args[at]) {
    const entries = objectEntries(project, args[at]);
    if (entries instanceof Problem) {
      fail(args[at], `the options of \`@${decorator.name}()\` must be an object literal here`);
      return null;
    }
    for (const { key, keyNode, node } of entries) {
      if (!COLUMN_OPTIONS.has(key)) {
        fail(keyNode, `the column option \`${key}\` is not supported yet`);
        continue;
      }
      if (key === 'default') {
        // `column.default !== undefined`: inserts return the column (`RETURNING`).
        if (!(ts.isIdentifier(unwrap(node)) && unwrap(node).text === 'undefined')) options.default = true;
        // Used by inserts and the schema only; a function is not called while reading.
        const value = unwrap(node);
        if (!(ts.isArrowFunction(value) || ts.isFunctionExpression(value)) && literal(project, node) instanceof Problem) fail(node, 'a column `default` must be a literal or a function here');
        continue;
      }
      const value = literal(project, node);
      if (value instanceof Problem) fail(node, `the column option \`${key}\` must be a literal here`);
      else options[key] = value;
    }
  }
  if (options.type !== undefined) type = options.type;
  if (generation === 'uuid') type = type ?? 'uuid';
  else if (generation === 'increment') type = type ?? 'int';
  if ((decorator.name === 'CreateDateColumn' || decorator.name === 'UpdateDateColumn') && type === null) type = 'timestamp';
  // `design:type` Boolean stays the constructor in TypeORM: writes send it as 1/0.
  let jsBoolean = false;
  if (type === null) {
    type = designType(project, member);
    jsBoolean = type === 'boolean';
  }
  if (type === null) {
    fail(member, `give the column \`${property}\` a \`type\`: TypeORM cannot guess it from \`design:type\` (\`${member.type ? member.type.getText() : 'no type'}\`)`);
    return null;
  }
  if (typeof type !== 'string' || !COLUMN_TYPES.has(type)) {
    fail(member, `the column type \`${String(type)}\` is not supported yet`);
    return null;
  }
  return {
    property,
    database: typeof options.name === 'string' ? options.name : property,
    type,
    primary: decorator.name === 'PrimaryColumn' || decorator.name === 'PrimaryGeneratedColumn',
    uuid: generation === 'uuid',
    virtual: false,
    generated: generation,
    nullable: options.nullable === true,
    // Create/update date columns get TypeORM's `default: () => 'now()'`.
    hasDefault: options.default === true || decorator.name === 'CreateDateColumn' || decorator.name === 'UpdateDateColumn',
    createDate: decorator.name === 'CreateDateColumn',
    updateDate: decorator.name === 'UpdateDateColumn',
    jsBoolean,
  };
}

/** One relation decorator: `@ManyToOne(() => Target, inverse?, options?)`. */
function readRelation(project, member, property, decorator, fail) {
  const [target, second, third, ...rest] = decorator.args;
  const kind = RELATION_DECORATORS[decorator.name];
  const fn = target && unwrap(target);
  const returned = fn && ts.isArrowFunction(fn) && !ts.isBlock(fn.body) ? fn.body : null;
  const declaration = returned && entityDeclaration(project, returned);
  if (!declaration) {
    fail(target ?? decorator.node, `\`@${decorator.name}()\` takes \`() => EntityClass\` here`);
    return null;
  }
  if (rest.length > 0) fail(rest[0], `\`@${decorator.name}()\` takes a type, an inverse side and options`);
  let options = null;
  // The inverse side: `(book) => book.author` or `'author'` (joins of one-to-many relations).
  let inverse = null;
  for (const arg of [second, third]) {
    if (!arg) continue;
    const node = unwrap(arg);
    if (ts.isStringLiteral(node)) inverse = node.text;
    if (ts.isArrowFunction(node) && node.parameters.length === 1 && ts.isIdentifier(node.parameters[0].name) && !ts.isBlock(node.body)) {
      const body = unwrap(node.body);
      if (ts.isPropertyAccessExpression(body) && ts.isIdentifier(body.expression) && body.expression.text === node.parameters[0].name.text) inverse = body.name.text;
    }
    if (ts.isArrowFunction(node) || ts.isStringLiteral(node)) continue;
    if (options !== null || !ts.isObjectLiteralExpression(node)) {
      fail(arg, `\`@${decorator.name}()\` takes an inverse side and options here`);
      continue;
    }
    options = node;
  }
  if (kind === 'one-to-many' && !(second && (ts.isArrowFunction(unwrap(second)) || ts.isStringLiteral(unwrap(second))))) fail(decorator.node, '`@OneToMany()` needs its inverse side');
  if (options) {
    const entries = objectEntries(project, options);
    for (const { key, keyNode, node } of entries instanceof Problem ? [] : entries) {
      if (!RELATION_OPTIONS.has(key)) fail(keyNode, `the relation option \`${key}\` is not supported yet`);
      else if (literal(project, node) instanceof Problem) fail(node, `the relation option \`${key}\` must be a literal here`);
    }
  }
  if (member.type && ts.isTypeReferenceNode(member.type) && ts.isIdentifier(member.type.typeName) && member.type.typeName.text === 'Promise') {
    fail(member.type, 'lazy relations (`Promise<...>`) are not supported yet');
  }
  return { property, kind, target: declaration.name.text, targetDeclaration: declaration, inverse };
}

/**
 * The JSON of every entity class of the application that Node loads, with the join
 * columns their owning relations add (`RelationJoinColumnBuilder`): the existing column
 * whose database name is the join column's, else a virtual column after the own ones.
 */
function entityMetadata(project, report) {
  const loads = project.loads;
  const entities = [];
  let legacy = false;
  for (const file of project.program.getSourceFiles()) {
    if (file.isDeclarationFile || file.fileName.includes('/node_modules/')) continue;
    if (loads && !loads.bodyStart.has(file)) continue;
    const visit = (node) => {
      if (ts.isClassDeclaration(node) && node.name && decoratorsOf(project.checker, node).some((d) => d.name === 'Entity')) {
        const entity = readEntity(project, node, report);
        if (entity) entities.push(entity);
        const dir = decoratorsOf(project.checker, node).map((d) => resolveSymbol(project.checker, unwrap(d.callee))?.declarations?.[0]?.getSourceFile().fileName).map((f) => f && packageDirOf(f, 'typeorm')).find(Boolean);
        if (dir && readVersion(dir)?.startsWith('0.')) legacy = true;
      }
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
  // Without entity classes: the version of the typeorm the application installs.
  if (entities.length === 0 && project.appDir) {
    try {
      const dir = path.dirname(createRequire(path.join(project.appDir, 'package.json')).resolve('typeorm/package.json'));
      if (readVersion(dir)?.startsWith('0.')) legacy = true;
    } catch {
      // No typeorm: the registry's version check reports it.
    }
  }
  const byName = new Map(entities.map((e) => [e.name, e]));
  const out = [];
  for (const entity of entities) {
    const columns = entity.columns.map((c) => ({ ...c }));
    const relations = [];
    for (const relation of entity.relations) {
      const target = byName.get(relation.target);
      let joinColumn = null;
      if (relation.owner && target) {
        const primary = target.columns.filter((c) => c.primary);
        if (primary.length !== 1) {
          report(relation.targetDeclaration.name, `relations to \`${target.name}\`, whose primary key has several columns, are not supported yet`);
          continue;
        }
        joinColumn = relation.joinName ?? camelCase(`${relation.property}_${primary[0].property}`);
        if (!columns.some((c) => c.database === joinColumn)) {
          columns.push({ property: relation.property, database: joinColumn, type: primary[0].type, primary: false, uuid: false, virtual: true, generated: null, nullable: false, hasDefault: false, createDate: false, updateDate: false, jsBoolean: false });
        }
      }
      relations.push({ property: relation.property, kind: relation.kind, target: relation.target, joinColumn, inverse: relation.inverse });
    }
    out.push({ name: entity.name, table: entity.table, columns, relations, fields: entity.fields, defineFields: entity.defineFields, initialized: entity.initialized });
  }
  return JSON.stringify({ legacy, entities: out });
}

// ---------------------------------------------------------------------------------
// Migrations (M13 T3)
// ---------------------------------------------------------------------------------

const MIGRATIONS_FORMS = "migration classes of the application or `join(__dirname, '<glob>')` (node:path), whose files export migration classes only";

/** Whether `node` is an entry of the `migrations: [...]` array of data source options (which have a `type`). */
function inMigrations(node) {
  const list = node.parent;
  if (!list || !ts.isArrayLiteralExpression(list)) return false;
  const property = list.parent;
  if (!property || !ts.isPropertyAssignment(property)) return false;
  const name = (key) => key && (ts.isIdentifier(key) || ts.isStringLiteral(key)) ? key.text : null;
  if (name(property.name) !== 'migrations') return false;
  return ts.isObjectLiteralExpression(property.parent) && property.parent.properties.some((p) => name(p.name) === 'type');
}

/**
 * The value of an entry of `migrations: [...]`: a migration class, or `join(__dirname,
 * '<glob>')` resolved here against the compiled files of the program, as the package
 * value `typeorm.migrations` with the migrations' JSON (`{ name, timestamp, queries }`).
 */
function migrationsValue(project, node) {
  if (!inMigrations(node)) return undefined;
  const found = ts.isCallExpression(node) ? globMigrations(project, node) : ts.isIdentifier(node) ? classMigrations(project, node) : null;
  if (!found) return undefined;
  if (found.problem) return found;
  return { kind: 'package', function: 'typeorm.migrations', args: [{ kind: 'string', value: JSON.stringify(found.migrations) }] };
}

function classMigrations(project, node) {
  const declaration = resolveSymbol(project.checker, node)?.declarations?.find(ts.isClassDeclaration);
  if (!declaration || declaration.getSourceFile().isDeclarationFile) return { problem: `\`migrations\` entries are ${MIGRATIONS_FORMS}` };
  const migration = readMigration(declaration);
  return migration.problem ? migration : { migrations: [migration] };
}

/** Where TypeScript writes the JavaScript of a source file. */
function outputOf(program, file) {
  const commandLine = { options: program.getCompilerOptions(), fileNames: [file.fileName], errors: [] };
  const js = ts.getOutputFileNames(commandLine, file.fileName, !ts.sys.useCaseSensitiveFileNames).find((name) => /\.[cm]?js$/.test(name));
  return (js ?? file.fileName.replace(/\.([cm]?)ts$/, '.$1js')).split(path.sep).join('/');
}

/** A glob of TypeORM's `importClassesFromDirectories` as a regular expression (`*`, `**`, `?`). */
function globPattern(glob) {
  if (/[{}[\]!]/.test(glob)) return null;
  let out = '';
  for (let i = 0; i < glob.length; i++) {
    const c = glob[i];
    if (c === '*' && glob[i + 1] === '*') {
      out += glob[i + 2] === '/' ? '(?:[^/]+/)*' : '.*';
      i += glob[i + 2] === '/' ? 2 : 1;
    } else if (c === '*') out += '[^/]*';
    else if (c === '?') out += '[^/]';
    else out += c.replace(/[.+^$()|\\]/g, '\\$&');
  }
  return new RegExp(`^${out}$`);
}

/** `join(__dirname, '<glob>', ...)`: the migration classes of the compiled files the glob matches. */
function globMigrations(project, call) {
  const { checker, program } = project;
  const callee = resolveSymbol(checker, unwrap(call.expression));
  const declaration = callee?.declarations?.[0];
  const isJoin = callee?.name === 'join' && declaration && /[\\/]@types[\\/]node[\\/]/.test(declaration.getSourceFile().fileName);
  const [first, ...rest] = call.arguments.map(unwrap);
  const isDirname = first && ts.isIdentifier(first) && first.text === '__dirname' && (resolveSymbol(checker, first)?.declarations ?? []).every((d) => d.getSourceFile().isDeclarationFile);
  if (!isJoin || !isDirname || !rest.every((a) => ts.isStringLiteral(a) || ts.isNoSubstitutionTemplateLiteral(a)) || !program) {
    return { problem: `\`migrations\` entries are ${MIGRATIONS_FORMS}` };
  }
  if (call.getSourceFile().impliedNodeFormat === ts.ModuleKind.ESNext) return { problem: '`__dirname` does not exist in an ECMAScript module: Node throws a ReferenceError' };
  const dir = path.posix.dirname(outputOf(program, call.getSourceFile()));
  const glob = path.posix.join(dir, ...rest.map((a) => a.text));
  const pattern = globPattern(glob);
  if (!pattern) return { problem: `the migrations glob \`${glob}\` uses braces, brackets or negation, which are not supported yet` };
  const migrations = [];
  for (const file of program.getSourceFiles()) {
    if (file.isDeclarationFile || file.fileName.includes('/node_modules/') || !pattern.test(outputOf(program, file))) continue;
    // TypeORM loads the file in Node (handler.mjs `checkEnvFileLoads` reads its imports).
    loadedByPackage(program, file);
    for (const statement of file.statements) {
      const exported = (ts.getModifiers(statement) ?? []).some((m) => m.kind === ts.SyntaxKind.ExportKeyword);
      if (ts.isInterfaceDeclaration(statement) || ts.isTypeAliasDeclaration(statement) || (ts.isImportDeclaration(statement)) || (ts.isExportDeclaration(statement) && statement.isTypeOnly)) continue;
      if (ts.isExportDeclaration(statement) || ts.isExportAssignment(statement) || (exported && !ts.isClassDeclaration(statement))) {
        return { problem: `the migration file \`${path.basename(file.fileName)}\` that \`${glob}\` matches exports something else than migration classes (TypeORM would instantiate every exported function)` };
      }
      if (exported) {
        const migration = readMigration(statement);
        if (migration.problem) return migration;
        migrations.push(migration);
      }
    }
  }
  return { migrations };
}

/**
 * A migration class: an optional `name = '<literal>'` field and `up(queryRunner)` whose
 * statements are `await queryRunner.query('<SQL>')` (`down()` is never run at startup).
 */
function readMigration(declaration) {
  const fail = (message) => ({ problem: `${message} (migration \`${declaration.name?.text ?? 'anonymous'}\`; nest-ultrafast runs migration classes whose \`up(queryRunner)\` consists of \`await queryRunner.query('<SQL>')\` statements)` });
  if (!declaration.name) return fail('anonymous migration classes are not supported');
  if (declaration.heritageClauses?.some((c) => c.token === ts.SyntaxKind.ExtendsKeyword)) return fail('migration classes that extend another class are not supported');
  let name = declaration.name.text;
  let queries = null;
  for (const member of declaration.members) {
    const memberName = member.name && ts.isIdentifier(member.name) ? member.name.text : null;
    if ((ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword)) return fail('static members are not supported');
    if (ts.isConstructorDeclaration(member)) return fail('a constructor is not supported');
    if (ts.isPropertyDeclaration(member)) {
      if (!member.initializer) continue;
      const value = unwrap(member.initializer);
      if (memberName === 'name' && (ts.isStringLiteral(value) || ts.isNoSubstitutionTemplateLiteral(value))) {
        if (value.text !== '') name = value.text;
        continue;
      }
      return fail(`the field \`${member.name.getText()}\` with a value is not supported`);
    }
    if (ts.isMethodDeclaration(member) && memberName === 'up') {
      const [param] = member.parameters;
      if (!param || !ts.isIdentifier(param.name) || member.parameters.length !== 1 || !member.body) return fail('`up()` takes the query runner');
      queries = [];
      for (const statement of member.body.statements) {
        const awaited = ts.isExpressionStatement(statement) && ts.isAwaitExpression(unwrap(statement.expression)) ? unwrap(unwrap(statement.expression).expression) : null;
        const call = awaited && ts.isCallExpression(awaited) ? awaited : null;
        const target = call && ts.isPropertyAccessExpression(call.expression) ? call.expression : null;
        const sql = call?.arguments.length === 1 ? unwrap(call.arguments[0]) : null;
        if (!target || !ts.isIdentifier(target.expression) || target.expression.text !== param.name.text || target.name.text !== 'query' || !sql || !(ts.isStringLiteral(sql) || ts.isNoSubstitutionTemplateLiteral(sql))) {
          return fail(`\`${statement.getText().slice(0, 60)}\` in \`up()\` is not supported`);
        }
        queries.push(sql.text);
      }
    }
  }
  if (queries === null) return fail('a migration class needs `up(queryRunner)`');
  const timestamp = Number.parseInt(name.slice(-13), 10);
  if (!timestamp || Number.isNaN(timestamp)) return fail(`\`${name}\` migration name is wrong: TypeORM wants a JavaScript timestamp appended`);
  return { name, timestamp, queries };
}
