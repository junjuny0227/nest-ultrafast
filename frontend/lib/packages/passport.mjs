// @nestjs/passport with passport-jwt and passport-local: `PassportModule` (by itself or
// `register()`), classes that extend `PassportStrategy(Strategy, name?)` (the
// strategies) and `AuthGuard(name)` (guards), and `AuthGuard(name)` itself in
// `@UseGuards()`.
//
// passport keeps its strategies in one global instance: a strategy's `super(options)`
// checks its options and registers `this` under its name (`passport.use(name, this)`),
// and `AuthGuard(name).canActivate()` runs `passport.authenticate(name, options,
// callback)`, whose callback calls the guard's `handleRequest(err, user, info, context,
// status)` and stores what it returns as `request.user`. The frontend writes that as
// code of the application's class (`bases` below): `super(...)` becomes a call of the
// runtime's `passport.strategy`, and a guard class gets `canActivate` and
// `handleRequest` methods (unless it has its own) around the runtime's
// `passport.authenticate` (crates/nest-ultrafast-runtime/src/packages/passport), so
// overrides and `super.canActivate(context)` work as the class's own methods do.

import path from 'node:path';

import ts from 'typescript';

import { checkVersions, resolvePackageDir } from '../versions.mjs';
import { Problem, literal, objectEntries } from './values.mjs';

const SPECIFIER = '@nestjs/passport';

/** The strategy packages nest-ultrafast reproduces, as their version policy. */
const STRATEGIES = {
  'passport-jwt': {
    specifier: 'passport-jwt',
    versions: ['>=4.0.1 <5.0.0'],
    runtime: [
      ['jsonwebtoken', '>=9.0.2 <10.0.0'],
      ['passport-strategy', '>=1.0.0 <2.0.0', 'passport-jwt'],
    ],
    kind: 'jwt',
  },
  'passport-local': {
    specifier: 'passport-local',
    versions: ['>=1.0.0 <2.0.0'],
    runtime: [['passport-strategy', '>=1.0.0 <2.0.0']],
    kind: 'local',
  },
};

const HELP =
  'nest-ultrafast reads `PassportModule` (by itself or `register()` with `defaultStrategy`, `session` and `property: \'user\'`), strategies `extends PassportStrategy(Strategy, name?)` of passport-jwt (`ExtractJwt` extractors, `secretOrKey`, `ignoreExpiration`, `algorithms`, `audience`, `issuer`, `passReqToCallback`) and passport-local, and guards `AuthGuard(name)` and classes that extend it (with their own `canActivate` and `handleRequest`)';

/** The marker of the extractor list the runtime reads as `jwtFromRequest`. */
const EXTRACTORS = '\u0000passport-jwt extractors';

/** Members of passport's `Strategy` an application class must not replace here. */
const STRATEGY_MEMBERS = new Set(['authenticate', 'success', 'fail', 'error', 'redirect', 'pass', 'getPassportInstance']);
/** Members of `AuthGuard` that the guard code here does not call. */
const GUARD_MEMBERS = {
  getRequest: 'the guard reads the request of `context.switchToHttp()`',
  getResponse: 'the guard reads the response of `context.switchToHttp()`',
  getAuthenticateOptions: 'options for `passport.authenticate()` are not supported yet',
  logIn: 'sessions are not supported',
  options: 'the options of `PassportModule.register()` are read when the application is built',
};

export default {
  specifier: SPECIFIER,
  versions: ['>=12.0.2 <13.0.0'],
  runtime: [['passport', '>=0.7.0 <0.8.0']],
  help: HELP,
  modules: {
    PassportModule: { register: readRegister },
  },
  staticModules: ['PassportModule'],
  // The strategy packages' own version policy (checked where `PassportStrategy()` names them).
  strategies: STRATEGIES,
  // Classes of the package an application class extends (`class JwtStrategy extends
  // PassportStrategy(Strategy)`), read by `readPackageBase()` (packages/index.mjs).
  bases: {
    PassportStrategy: readStrategyBase,
    AuthGuard: readGuardBase,
  },
};

/**
 * `PassportModule.register(options)`: `{ provide: AuthModuleOptions, useValue: options }`.
 * Only options that change nothing for the guards here: `defaultStrategy` (for
 * `AuthGuard()` without a name, which is not supported), `session` (a guard passes a
 * callback to `passport.authenticate()`, which then never logs in) and `property: 'user'`.
 */
function readRegister(context, call) {
  const { project, report } = context;
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`PassportModule.register()` takes one options object');
  if (!arg) {
    report(call, '`PassportModule.register()` needs an options object');
    return null;
  }
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`PassportModule.register()\` ${entries.message}`);
    return null;
  }
  for (const { key, keyNode, node } of entries) {
    const value = literal(project, node);
    if (value instanceof Problem) {
      report(value.node, `\`${key}\`: ${value.message}`);
    } else if (key === 'defaultStrategy') {
      if (typeof value !== 'string') report(node, '`defaultStrategy` must be a string here');
    } else if (key === 'session') {
      if (typeof value !== 'boolean') report(node, '`session` must be `true` or `false` here');
    } else if (key === 'property') {
      if (value !== 'user') report(node, "`property` other than `'user'` is not supported yet: the guards here store the user as `request.user`");
    } else {
      report(keyNode, `\`${key}\` is not an option of \`PassportModule.register()\` that nest-ultrafast supports`);
    }
  }
  return {};
}

/** The module an identifier is imported from and the name it has there, or null. */
function importOf(checker, node) {
  if (!ts.isIdentifier(node)) return null;
  const symbol = checker.getSymbolAtLocation(node);
  const declaration = symbol?.declarations?.[0];
  if (!declaration || !ts.isImportSpecifier(declaration)) return null;
  const importDeclaration = declaration.parent.parent.parent;
  if (!ts.isImportDeclaration(importDeclaration) || !ts.isStringLiteral(importDeclaration.moduleSpecifier)) return null;
  return { module: importDeclaration.moduleSpecifier.text, name: (declaration.propertyName ?? declaration.name).text };
}

/** The strategy package of `Strategy` in `PassportStrategy(Strategy)`, after its version check. */
function strategyPackage(context, node) {
  const found = importOf(context.project.checker, node);
  const spec = found && found.name === 'Strategy' && Object.hasOwn(STRATEGIES, found.module) ? STRATEGIES[found.module] : null;
  if (!spec) {
    context.report(node, `\`${node.getText()}\` is not a strategy nest-ultrafast supports: it reads \`Strategy\` of passport-jwt and passport-local (other strategies, such as OAuth ones, are not supported yet)`);
    return null;
  }
  if (!versionOk(context, node, spec)) return null;
  return spec;
}

function versionOk(context, node, spec) {
  const dir = resolvePackageDir(path.dirname(node.getSourceFile().fileName), spec.specifier);
  const problem = dir ? checkVersions(spec, dir) : `${spec.specifier} is not installed where Node would load it from`;
  if (problem) context.report(node, problem);
  return !problem;
}

/** A literal string argument (`'jwt'`), or null after a diagnostic. */
function stringArgument(context, node, what) {
  const value = literal(context.project, node);
  if (value instanceof Problem) {
    context.report(value.node, `${what}: ${value.message}`);
    return null;
  }
  if (typeof value !== 'string' || value === '') {
    context.report(node, `${what} must be a non-empty string here`);
    return null;
  }
  return value;
}

/**
 * `PassportStrategy(Strategy, name?)`: the base of a strategy class. Its `super(options)`
 * checks the options and registers the instance when the container has it.
 */
function readStrategyBase(context, call) {
  const [strategyNode, nameNode, arity, ...rest] = call.arguments;
  if (!strategyNode) {
    context.report(call, '`PassportStrategy()` needs the `Strategy` class of a strategy package');
    return null;
  }
  for (const node of [arity, ...rest].filter(Boolean)) context.report(node, '`PassportStrategy()` takes the strategy and its name here (`callbackArity` is not supported)');
  const spec = strategyPackage(context, strategyNode);
  const name = nameNode ? stringArgument(context, nameNode, 'the strategy name') : undefined;
  if (!spec || name === null || arity) return null;
  return {
    kind: 'strategy',
    text: call.getText(),
    members: STRATEGY_MEMBERS,
    requires: ['validate'],
    superStatements(compiler, args, node) {
      if (args.length > 1) compiler.fail(args[1], `\`super()\` of a ${spec.specifier} strategy takes one options object here`);
      const options = args.length === 0 ? { kind: 'undefined' } : strategyOptions(context, compiler, spec, args[0]);
      return [
        {
          kind: 'expression',
          value: {
            kind: 'package',
            function: 'passport.strategy',
            args: [{ kind: 'string', value: spec.kind }, name === undefined ? { kind: 'undefined' } : { kind: 'string', value: name }, options],
          },
        },
      ];
    },
    superMethod: () => null,
    methods: () => [],
  };
}

/**
 * The options object of a strategy's `super()`: an object literal, evaluated as written,
 * whose `jwtFromRequest` (passport-jwt) is one of `ExtractJwt`'s extractors.
 */
function strategyOptions(context, compiler, spec, node) {
  let object = node;
  while (ts.isParenthesizedExpression(object) || ts.isAsExpression(object) || ts.isSatisfiesExpression(object)) object = object.expression;
  if (!ts.isObjectLiteralExpression(object)) {
    compiler.fail(node, `the options of a ${spec.specifier} strategy must be an object literal in \`super()\` here`);
  }
  const properties = [];
  for (const property of object.properties) {
    const key = ts.isPropertyAssignment(property) || ts.isShorthandPropertyAssignment(property) ? (ts.isIdentifier(property.name) || ts.isStringLiteral(property.name) ? property.name.text : null) : null;
    if (key === null) compiler.fail(property, `the options of a ${spec.specifier} strategy must be \`key: value\` entries here`);
    const value = ts.isShorthandPropertyAssignment(property) ? property.name : property.initializer;
    if (spec.kind === 'jwt' && (key === 'secretOrKeyProvider' || key === 'jsonWebTokenOptions')) {
      compiler.fail(property.name, `\`${key}\` is not supported yet: nest-ultrafast verifies tokens with \`secretOrKey\` (HMAC: HS256, HS384, HS512)`);
    }
    if (spec.kind === 'jwt' && key === 'jwtFromRequest') {
      const lines = extractors(context, compiler, value);
      properties.push({ kind: 'property', key, value: { kind: 'string', value: [EXTRACTORS, ...lines].join('\n') } });
    } else {
      properties.push({ kind: 'property', key, value: compiler.expression(value) });
    }
  }
  return { kind: 'object', properties };
}

/** `ExtractJwt.fromX(...)` (and `fromExtractors([...])` of them) as the runtime's lines. */
function extractors(context, compiler, node) {
  let call = node;
  while (ts.isParenthesizedExpression(call)) call = call.expression;
  const callee = ts.isCallExpression(call) && ts.isPropertyAccessExpression(call.expression) ? call.expression : null;
  const owner = callee && importOf(context.project.checker, callee.expression);
  if (!callee || owner?.module !== 'passport-jwt' || owner.name !== 'ExtractJwt') {
    compiler.fail(node, '`jwtFromRequest` must be one of `ExtractJwt`\'s extractors of passport-jwt here (an application function is not supported yet)');
  }
  const method = callee.name.text;
  const literalArg = () => {
    const [arg, ...rest] = call.arguments;
    const value = arg ? literal(context.project, arg) : null;
    if (!arg || rest.length > 0 || typeof value !== 'string' || value.includes('\n') || value.includes('\u0000')) {
      compiler.fail(call, `\`ExtractJwt.${method}()\` takes one string literal here`);
    }
    return value;
  };
  switch (method) {
    case 'fromAuthHeaderAsBearerToken':
      if (call.arguments.length > 0) compiler.fail(call, '`ExtractJwt.fromAuthHeaderAsBearerToken()` takes no arguments');
      return ['scheme:bearer'];
    case 'fromAuthHeaderWithScheme':
      return [`scheme:${literalArg().toLowerCase()}`];
    case 'fromHeader':
      return [`header:${literalArg()}`];
    case 'fromUrlQueryParameter':
      return [`query:${literalArg()}`];
    case 'fromBodyField':
      return [`body:${literalArg()}`];
    case 'fromExtractors': {
      const [list, ...rest] = call.arguments;
      let array = list;
      while (array && ts.isParenthesizedExpression(array)) array = array.expression;
      if (!array || rest.length > 0 || !ts.isArrayLiteralExpression(array) || array.elements.some((e) => ts.isSpreadElement(e))) {
        compiler.fail(call, '`ExtractJwt.fromExtractors()` takes an array literal of `ExtractJwt` extractors here');
      }
      // Each extractor in turn until one finds a token: the same as one flat list.
      return array.elements.flatMap((element) => extractors(context, compiler, element));
    }
    default:
      return compiler.fail(call, `\`ExtractJwt.${method}()\` is not supported yet`);
  }
}

/**
 * `AuthGuard(name)`: the base of a guard class (or the guard itself in `@UseGuards()`).
 * Its `canActivate(context)` authenticates with the strategy `name`, calls
 * `this.handleRequest(err, user, info, context, status)` and stores what that returns as
 * `request.user`.
 */
function readGuardBase(context, call) {
  const [nameNode, ...rest] = call.arguments;
  for (const node of rest) context.report(node, '`AuthGuard()` takes one strategy name');
  if (!nameNode) {
    context.report(call, '`AuthGuard()` without a strategy name is not supported yet: name the strategy (`AuthGuard(\'jwt\')`); the default strategy of `PassportModule.register()` is read per module when the guard is created');
    return null;
  }
  let unwrapped = nameNode;
  while (ts.isParenthesizedExpression(unwrapped)) unwrapped = unwrapped.expression;
  if (ts.isArrayLiteralExpression(unwrapped)) {
    context.report(nameNode, '`AuthGuard([...])` with several strategies is not supported yet');
    return null;
  }
  const name = stringArgument(context, nameNode, 'the strategy name of `AuthGuard()`');
  if (name === null || rest.length > 0) return null;
  const request = '#request';
  const outcome = '#outcome';
  const read = (property) => ({ kind: 'member', object: { kind: 'local', name: outcome }, property });
  /** `handleRequest`'s default: `if (err || !user) throw err || new UnauthorizedException(); return user;` */
  const handleRequest = (methodName) => ({
    name: methodName,
    params: ['err', 'user', 'info', 'context', 'status'],
    async: false,
    body: [
      {
        kind: 'if',
        test: { kind: 'logical', op: '||', left: { kind: 'local', name: 'err' }, right: { kind: 'unary', op: '!', operand: { kind: 'local', name: 'user' } } },
        then: [
          {
            kind: 'if',
            test: { kind: 'local', name: 'err' },
            then: [{ kind: 'rethrow', value: { kind: 'local', name: 'err' } }],
            otherwise: [{ kind: 'throw', exception: 'UnauthorizedException', args: [], status: null }],
          },
        ],
        otherwise: [],
      },
      { kind: 'return', value: { kind: 'local', name: 'user' } },
    ],
  });
  return {
    kind: 'guard',
    key: `AuthGuard(${JSON.stringify(name)})`,
    className: 'MixinAuthGuard',
    text: call.getText(),
    members: new Set(Object.keys(GUARD_MEMBERS)),
    memberReasons: GUARD_MEMBERS,
    requires: [],
    // `handleRequest(err, user, info, context, status)` of the class: `err` and `info` are
    // what a strategy failed with or `validate` threw (caught values, which code may test,
    // throw again and compare with `instanceof`); `context` is not passed on here.
    paramKinds: { handleRequest: ['passportCaught', 'value', 'passportCaught', 'unused', 'value'] },
    superStatements(compiler, args) {
      if (args.length > 0) compiler.fail(args[0], '`super()` of `AuthGuard()` takes no options here: they come from `PassportModule.register()`');
      return [];
    },
    /** `super.canActivate(context)` and `super.handleRequest(...)`: the hidden methods below. */
    superMethod(name) {
      return { canActivate: '#passport:AuthGuard.canActivate', handleRequest: '#passport:AuthGuard.handleRequest' }[name] ?? null;
    },
    superArgs(compiler, name, args) {
      if (name === 'canActivate') {
        const [arg] = args;
        const local = arg && ts.isIdentifier(arg) ? compiler.localOf(arg) : null;
        if (args.length !== 1 || local?.kind !== 'context') compiler.fail(arg ?? args, '`super.canActivate()` takes the guard\'s `context` here');
        return [{ kind: 'contextRequest', context: local.name }];
      }
      return args.map((arg, i) => {
        const local = ts.isIdentifier(arg) ? compiler.localOf(arg) : null;
        if (i === 3 && local?.kind === 'context') return { kind: 'undefined' };
        if (local?.kind === 'caught' && local.testable) return { kind: 'local', name: local.name };
        return compiler.expression(arg);
      });
    },
    /** The methods of `AuthGuard(name)` the class does not have itself (`defined`). */
    methods(ownerId, defined) {
      const out = [
        {
          name: '#passport:AuthGuard.canActivate',
          params: [request],
          async: true,
          body: [
            {
              kind: 'const',
              name: outcome,
              value: { kind: 'await', value: { kind: 'package', function: 'passport.authenticate', args: [{ kind: 'string', value: name }, { kind: 'local', name: request }] } },
            },
            {
              kind: 'const',
              name: '#user',
              value: {
                kind: 'await',
                value: { kind: 'methodCall', receiver: { kind: 'this' }, class: ownerId, method: 'handleRequest', args: [read('err'), read('user'), read('info'), { kind: 'undefined' }, read('status')] },
              },
            },
            { kind: 'expression', value: { kind: 'assign', target: { kind: 'member', object: { kind: 'local', name: request }, property: 'user' }, op: '=', value: { kind: 'local', name: '#user' } } },
            { kind: 'return', value: { kind: 'bool', value: true } },
          ],
        },
        handleRequest('#passport:AuthGuard.handleRequest'),
      ];
      if (!defined.has('canActivate')) {
        out.push({
          name: 'canActivate',
          params: ['context'],
          paramKinds: ['context'],
          async: false,
          body: [{ kind: 'return', value: { kind: 'methodCall', receiver: { kind: 'this' }, class: ownerId, method: '#passport:AuthGuard.canActivate', args: [{ kind: 'contextRequest', context: 'context' }] } }],
        });
      }
      if (!defined.has('handleRequest')) out.push(handleRequest('handleRequest'));
      return out;
    },
  };
}
