// Modules, providers, controllers and their members, reachable from the root module.

import { posix } from 'node:path';

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { FASTIFY_HELP, onFastify } from './fastify.mjs';
import {
  classChain,
  compileConstructor,
  compileExceptionFactory,
  compileInheritedConstructor,
  compileExpression,
  compileFactory,
  compileFunction,
  compileInitializer,
  compileLogger,
  compileParamFactory,
  constantStatus,
  createdDecorator,
  decoratorId,
  hiddenParameter,
  INHERITED_NAMES,
  isAsync,
  isStaticMember,
  metadataKeyOf,
  newNestLogger,
  paramDecoratorOf,
  parameterKind,
  isExpressRequestParameter,
  parameterName,
} from './handler.mjs';
import { HOOKS, gatewayHelp, gatewayDecorator, readGatewayArguments, runsOnWs, serverReader, websocketsDecorator } from './gateways.mjs';
import { compiled, definesFields } from './builder.mjs';
import { classText, designType, ownsValue } from './design-type.mjs';
import { LoadOrder } from './loadorder.mjs';
import { SCHEMA_HELP, readSchema } from './standard-schema.mjs';
import { PARSE_FILE_HELP, readParseFilePipe } from './parse-file-pipe.mjs';
import { FASTIFY_VIEW_HELP } from './packages/fastify-plugins.mjs';
import { VIEW_HELP } from './packages/hbs.mjs';
import { isInertPackageDecorator, isPackageMethodDecorator, packageErrorClass, isPackageModuleClass, packageFactoryBinding, packageOf, packageTypeMethods, readPackageBase, readPackageDecorator, readPackageEnhancer, readPackageEnhancerFactory, readPackageFactoryModule, readPackageInjector, readPackageModule, readPackageStaticModule, readPackageToken } from './packages/index.mjs';
import { classDeclarationOf, describeDecorator, isFromPackage, packageExport, resolveSymbol, stringLiteral } from './symbols.mjs';
import { CLASS_SERIALIZER, FILE_TYPE_HELP, FIXED_IN, NEST_HELP, VALIDATION_PIPE, WEBSOCKETS, checkVersions, installedBefore, packageDirOf } from './versions.mjs';

const ROUTE_DECORATORS = new Map([
  ['Get', 'GET'],
  ['Post', 'POST'],
  ['Put', 'PUT'],
  ['Patch', 'PATCH'],
  ['Delete', 'DELETE'],
  // `@Sse()` (M20): a GET route whose Observable Nest streams as server-sent events.
  ['Sse', 'GET'],
]);
const SSE_HELP =
  'an `@Sse()` handler returns an Observable of RxJS built from `interval(ms)`, `timer(ms)`, `of(...values)`, `from(value)` or `EMPTY`, optionally with `.pipe(...)` and the operators `map`, `filter`, `take` and `tap`';

const PARAM_DECORATORS = new Set(['Param', 'Query', 'Body', 'Headers', 'Ip', 'UploadedFile', 'UploadedFiles']);
/** `@Req()`/`@Request()` and `@Res()`/`@Response()` of @nestjs/common. */
const REQUEST_DECORATORS = new Map([
  ['Req', 'Req'],
  ['Request', 'Req'],
  ['Res', 'Res'],
  ['Response', 'Res'],
]);
const RESPONSE_PARAM_HELP =
  '`@Req()` gives the request object (its `method`, `url`, `originalUrl`, `path`, `headers`, `params`, `query`, `body`, `get(name)` and properties the application sets); `@Res()` gives the response object: with `{ passthrough: true }` the handler may call `status()`, `setHeader()`, `set()`, `header()`, `type()`, `cookie()` and `clearCookie()` and Nest sends what it returns; without it the handler sends the response itself';
const PIPES = new Set(['ParseIntPipe', 'ParseFloatPipe', 'ParseBoolPipe', 'ParseUUIDPipe']);
const PARAM_HELP =
  'nest-ultrafast translates `@Param`, `@Query`, `@Body`, `@Headers`, `@Req`, `@Res`, `@UploadedFile`, `@UploadedFiles` and decorators made with `createParamDecorator()`, with ParseIntPipe, ParseFloatPipe, ParseBoolPipe, ParseUUIDPipe, ParseFilePipe, ValidationPipe or a pipe class of the application';
const CUSTOM_PARAM_HELP =
  'a decorator made with `createParamDecorator()` takes an optional string literal (its `data`) and pipes: `@CurrentUser()`, `@CurrentUser(\'email\')`, `@CurrentUser(\'id\', ParseIntPipe)`';
/** The statuses of Nest's `HttpErrorByCode`: what `errorHttpStatusCode` of a parse pipe may be. */
const HTTP_ERROR_BY_CODE = new Set([400, 401, 403, 404, 405, 406, 408, 409, 410, 412, 413, 415, 418, 421, 422, 500, 501, 502, 503, 504, 505]);
const UUID_VERSIONS = new Set(['1', '2', '3', '4', '5', '6', '7', '8', 'all']);

const ENHANCER_DECORATORS = { UseGuards: 'guard', UseInterceptors: 'interceptor', UsePipes: 'pipe', UseFilters: 'filter' };
const ENHANCER_METHODS = { guard: 'canActivate', interceptor: 'intercept', pipe: 'transform', filter: 'catch' };
const ENHANCER_HELP =
  'guards, interceptors and pipes are classes of the application (`@UseGuards(RolesGuard)`, `new RolesGuard()` without arguments), Nest\'s `ValidationPipe` (`new ValidationPipe({ ... })` with boolean options) or its parse pipes';
const APP_TOKENS = { APP_GUARD: 'guard', APP_INTERCEPTOR: 'interceptor', APP_PIPE: 'pipe' };
const VALIDATION_OPTIONS = new Set([
  'transform',
  'disableErrorMessages',
  'whitelist',
  'forbidNonWhitelisted',
  'forbidUnknownValues',
  'skipMissingProperties',
  'stopAtFirstError',
  'validateCustomDecorators',
]);
/** The name of a metatype that is a value of the application's, but no class (validation.rs). */
const OWN_VALUE = 'a value';
/** The ones that, given, make the pipe return a copy of the validated object. */
const PLAIN_OPTIONS = ['whitelist', 'forbidNonWhitelisted', 'skipMissingProperties', 'stopAtFirstError'];
/** The global types a `ValidationPipe` lets pass, and `Function`, which it makes one of. */
const VALIDATED_GLOBALS = new Set(['String', 'Boolean', 'Number', 'Array', 'Object', 'Buffer', 'Date', 'Function']);
/** The ones whose instance it makes and drops (`CONSTRUCTIBLE` of validation.rs). */
const CONSTRUCTIBLE_GLOBALS = new Set(['Map', 'Set', 'WeakMap', 'WeakSet', 'RegExp', 'Error', 'TypeError', 'RangeError', 'SyntaxError', 'ReferenceError', 'EvalError', 'URIError']);
const VALIDATORS = new Set(['IsString', 'IsInt', 'IsNumber', 'IsBoolean', 'IsNotEmpty', 'IsOptional', 'Min', 'Max', 'Length']);
const DTO_HELP =
  'a DTO class has only fields without initializers, decorated with IsString, IsInt, IsNumber, IsBoolean, IsNotEmpty, IsOptional, Min, Max or Length of class-validator (without validation options)';

// Response headers that Express or Node set or act on themselves.
const RESERVED_HEADERS = new Set([
  'content-type',
  'content-length',
  'etag',
  'last-modified',
  'transfer-encoding',
  'connection',
  'keep-alive',
  'date',
  'trailer',
  'upgrade',
]);

const DI_HELP =
  'nest-ultrafast translates `@Injectable()` classes, custom providers (`useClass`, `useValue`, `useFactory`, `useExisting`) under class, string and `Symbol()` tokens, `@Inject()`, `@Optional()`, and `@Module()` classes and their own dynamic modules (`static register(...)` returning `{ module, ... }`)';
const TOKEN_HELP = 'a token is a class, a string, or a `const` holding a string or a `Symbol()`';

/**
 * Reads the application from the root module: modules depth first (Nest's scan order),
 * the providers and controllers they list, and every member of those classes.
 * Returns the IR's `modules` (root first), `controllers` and `providers`.
 */
export function collectApp(project, rootModule, bag, bootstrapGlobals = []) {
  const reader = new AppReader(project, bag);
  const globals = [];
  for (const { kind, node } of bootstrapGlobals) {
    const enhancer = reader.enhancer(kind, node, Code.BOOTSTRAP, { instanceOnly: true });
    if (!enhancer || !reader.enhancerFits(enhancer, node, false)) continue;
    reader.globalEnhancers.push({ enhancer, node });
    globals.push({ kind, enhancer, source: bag.source(node) });
  }
  reader.module(rootModule, []);
  const modules = [...reader.modules.values()].filter(Boolean);
  reader.checkValidatedTypes(globals, modules);
  // They run around the messages of every gateway, too.
  if (reader.gateways.length > 0) {
    for (const { enhancer, node } of reader.globalEnhancers) reader.enhancerFits(enhancer, node, true);
    reader.checkSkippedGuards();
  }
  // Global interceptors wrap an `@Sse()` handler too (M20, not supported yet).
  const globalInterceptor = globals.some((g) => g.kind === 'interceptor') || modules.some((m) => m.enhancers.some((e) => e.kind === 'interceptor'));
  if (globalInterceptor) {
    for (const node of reader.sseRoutes) {
      bag.at(node, Code.DECORATOR, 'an `@Sse()` route with a global interceptor is not supported yet', { help: SSE_HELP });
    }
  }
  checkLoggerInstances(project, bag);
  reader.addFieldMethods();
  return {
    globals,
    modules,
    controllers: [...reader.controllers.values()].filter(Boolean),
    providers: [...reader.providers.values()].filter(Boolean),
    dtos: [...reader.dtos.values()].map((dto) => dto.ir),
    // The module IR read for a module class or a dynamic module's call (`app.select()`).
    moduleOf: (key) => reader.modules.get(key) ?? null,
    renders: reader.renders,
    gateways: reader.gateways,
  };
}

class IdAllocator {
  constructor() {
    this.byClass = new Map();
    this.used = new Set();
  }

  idOf(declaration) {
    return this.idFor(declaration, declaration.name?.text ?? 'Anonymous');
  }

  /** A unique id for `key` (a class, a dynamic module call, a symbol), from `base`. */
  idFor(key, base) {
    if (!this.byClass.has(key)) {
      let id = base;
      for (let n = 2; this.used.has(id); n++) id = `${base}_${n}`;
      this.used.add(id);
      this.byClass.set(key, id);
    }
    return this.byClass.get(key);
  }
}

class AppReader {
  constructor(project, bag) {
    this.project = project;
    this.checker = project.checker;
    this.bag = bag;
    // Shared with the module scope's load-order check (handler.mjs).
    this.loads = project.loads ??= new LoadOrder(project);
    this.ids = new IdAllocator();
    /** The `@Sse()` decorators read (M20): their routes refuse interceptors. */
    this.sseRoutes = [];
    /** The enhancers of the whole application: `{ enhancer, node }`. */
    this.globalEnhancers = [];
    /** The `@WebSocketGateway()` decorators read (M24): `{ node, dir }`. */
    this.gateways = [];
    /** The methods for fields that other providers use: name -> IR. */
    this.fieldMethods = new Map();
    /** Classes whose code only works around an HTTP route, or only in a gateway: id -> why. */
    this.httpOnly = new Map();
    this.gatewayOnly = new Map();
    /** Guards that decorators of a gateway can leave out: class id -> its package's `skippedBy`. */
    this.skippable = new Map();
    /** Where a gateway's own decorators name such a guard: enhancer -> node. */
    this.skippableNodes = new Map();
    /** The `@Render()` decorators read (M22): `{ node, name }` (packages/hbs.mjs `checkViews`). */
    this.renders = [];
    /** declaration -> IR (null while being read or when it failed) */
    this.modules = new Map();
    this.controllers = new Map();
    this.providers = new Map();
    /** Module classes whose decorators and members were checked. */
    this.moduleClasses = new Set();
    /** Symbol tokens: declaration or `Symbol()` call -> IR token. */
    this.symbols = new Map();
    /** class declaration -> { ir, problem: { node, message } | null } */
    this.dtos = new Map();
    /** Handler parameters typed with a class: checked once every pipe is known. */
    this.typedParams = [];
    /** `createParamDecorator()` calls -> data (a string or undefined) -> IR factory or null. */
    this.paramFactories = new Map();
  }

  decorators(declaration) {
    return (ts.getDecorators(declaration) ?? []).map((d) => describeDecorator(this.checker, d));
  }

  /**
   * A `@Module()` class, or one dynamic module of it (`dynamic`: a call of a static
   * method that returns `{ module, ... }`, read by `dynamicModule`). `scope` is the chain
   * of modules that imported it (Nest's scope).
   */
  module(declaration, scope, dynamic = null) {
    const key = dynamic?.call ?? declaration;
    if (this.modules.has(key)) return;
    this.modules.set(key, null);
    const { bag } = this;
    const decorators = this.decorators(declaration);
    const moduleDecorator = decorators.find((d) => d.nest?.name === 'Module');
    if (!moduleDecorator) {
      bag.at(declaration.name ?? declaration, Code.MODULE_METADATA, `\`${declaration.name?.text}\` is not a @Module() class`);
      return;
    }
    const globalDecorator = decorators.find((d) => d.nest?.name === 'Global');
    if (!this.moduleClasses.has(declaration)) {
      this.moduleClasses.add(declaration);
      for (const decorator of decorators) {
        if (decorator === moduleDecorator) continue;
        if (decorator === globalDecorator && decorator.args?.length === 0) continue;
        bag.at(decorator.node, Code.DECORATOR, decorator === globalDecorator ? '`@Global` must be called: `@Global()`' : `\`@${decorator.text}\` is not supported yet`);
      }
      for (const member of declaration.members) {
        if (ts.isSemicolonClassElement(member)) continue;
        // `static forRoot(...)`: read where it is called (`dynamicModule`).
        const isStatic = (ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword);
        if (ts.isMethodDeclaration(member) && isStatic) continue;
        bag.at(member, Code.CLASS_MEMBER, 'module classes with members other than static methods are not supported yet', { help: DI_HELP });
      }
      const extendsClause = declaration.heritageClauses?.find((clause) => clause.token === ts.SyntaxKind.ExtendsKeyword);
      if (extendsClause) {
        bag.at(extendsClause, Code.CLASS_MEMBER, 'module inheritance is not supported yet');
      }
    }

    // The class's id first: a dynamic module of it gets the next free one.
    const metatype = this.ids.idOf(declaration);
    const ir = {
      id: dynamic ? this.ids.idFor(key, declaration.name.text) : metatype,
      name: declaration.name.text,
      metatype,
      source: bag.source(dynamic ? dynamic.call : declaration.name),
      global: Boolean(globalDecorator) || Boolean(dynamic?.global),
      imports: [],
      dynamicImports: 0,
      providers: [],
      controllers: [],
      exports: [],
      enhancers: [],
      args: dynamic?.args ?? [],
    };
    this.modules.set(key, ir);
    const [metadata, ...extra] = moduleDecorator.args ?? [];
    if (extra.length > 0 || (metadata && !ts.isObjectLiteralExpression(metadata))) {
      bag.at(moduleDecorator.node, Code.MODULE_METADATA, '@Module() takes one object literal');
      return;
    }
    const inner = [...scope, declaration.name.text];
    // `@Module()` metadata first, then the dynamic module's (`reflectDynamicMetadata`).
    for (const property of metadata?.properties ?? []) {
      const key = ts.isPropertyAssignment(property) ? stringLiteral(property.name) ?? property.name.getText() : null;
      const list = key && ts.isArrayLiteralExpression(property.initializer) ? property.initializer.elements : null;
      if (!list) {
        bag.at(property, Code.MODULE_METADATA, 'module metadata must be `key: [ ... ]` entries');
        continue;
      }
      if (!['imports', 'providers', 'controllers', 'exports'].includes(key)) {
        bag.at(property, Code.MODULE_METADATA, `unknown module metadata \`${key}\``);
        continue;
      }
      this.metadataList(declaration, ir, key, list, inner, []);
    }
    if (!dynamic) return;
    for (const { key: name, list } of dynamic.lists) {
      const before = ir.imports.length;
      this.metadataList(dynamic.method, ir, name, list, inner, dynamic.locals);
      if (name === 'imports') ir.dynamicImports += ir.imports.length - before;
    }
  }

  /**
   * The entries of one metadata array of `ir`: `host` is the class or function whose
   * code holds them (for Node's load order), `locals` the parameters of a dynamic
   * module's method that its values may use.
   */
  metadataList(host, ir, key, list, inner, locals) {
    const { bag } = this;
    const hostClass = ts.isClassDeclaration(host) ? host : host.parent;
    list.forEach((element) => {
      const node = unwrapExpression(element);
      if (key === 'providers' && ts.isObjectLiteralExpression(node)) {
        const enhancer = this.appEnhancer(node);
        if (enhancer !== false) {
          if (enhancer) ir.enhancers.push(enhancer);
          return;
        }
        const provider = this.customProvider(hostClass, node, locals);
        if (provider) ir.providers.push(provider);
        return;
      }
      if (key === 'imports' && !ts.isSpreadElement(node)) {
        const dynamic = this.dynamicModule(hostClass, node);
        if (dynamic === null) return;
        if (dynamic?.package) {
          this.packageModule(dynamic, hostClass, inner);
        } else if (dynamic) {
          this.module(dynamic.declaration, inner, dynamic);
        }
        if (dynamic) {
          const imported = this.modules.get(dynamic.call);
          ir.imports.push({ class: imported?.id ?? null, name: element.getText(), source: bag.source(element) });
          return;
        }
        // A supported package's module class imported as it is (`imports: [ConfigModule]`):
        // one module, however often it is imported.
        const owner = ts.isIdentifier(node) || ts.isPropertyAccessExpression(node) ? classDeclarationOf(this.checker, node) : null;
        if (owner && isFromPackage(owner) && refusedRelease(bag, node, owner, `\`${owner.name.text}\``)) return;
        const record = owner && isFromPackage(owner) ? readPackageStaticModule(bag, node, owner) : undefined;
        if (record === null) return;
        if (record) {
          this.packageModule({ call: owner, declaration: owner, package: record });
          ir.imports.push({ class: this.modules.get(owner).id, name: element.getText(), source: bag.source(element) });
          return;
        }
      }
      if (key === 'exports' && !ts.isSpreadElement(node) && !ts.isCallExpression(node) && !ts.isObjectLiteralExpression(node)) {
        const target = classDeclarationOf(this.checker, node);
        // `exports: [JwtModule]`: re-exports the imported module of that class (Nest
        // compares the export with each import's metatype), as for the application's.
        if (target && isPackageModuleClass(target)) {
          ir.exports.push({ token: { kind: 'class', id: this.ids.idOf(target), name: target.name.text }, name: element.getText(), source: bag.source(element) });
          return;
        }
        if (!target || isFromPackage(target)) {
          const token = this.tokenOf(hostClass, node);
          if (token) ir.exports.push({ token, name: element.getText(), source: bag.source(element) });
          return;
        }
      }
      // `providers: [Logger]` of @nestjs/common: Nest makes `new Logger()` (no context:
      // its optional `String`/`Object` parameters resolve to nothing), an instance whose
      // only use in translated code is writing lines (an injected `Logger`).
      const logger = key === 'providers' ? nestLoggerClass(this.checker, node) : null;
      if (logger) {
        ir.providers.push({
          kind: 'useValue',
          token: { kind: 'class', id: this.ids.idOf(logger), name: logger.name.text },
          value: { kind: 'object', properties: [] },
          source: bag.source(element),
        });
        return;
      }
      const entry = this.entry(hostClass, key, element);
      if (!entry) return;
      if (key === 'exports') {
        const { class: id, name, source } = entry.ir;
        ir.exports.push({ token: id === null ? { kind: 'undefined' } : { kind: 'class', id, name }, name, source });
        return;
      }
      if (key === 'providers') {
        ir.providers.push({ kind: 'class', ...entry.ir });
      } else {
        ir[key].push(entry.ir);
      }
      if (!entry.target) return;
      if (key === 'imports') this.imported(entry.target, element, inner, ir.imports.length - 1, hostClass);
      else if (key === 'providers') this.provider(entry.target, element);
      else if (key === 'controllers') this.controller(entry.target, element);
    });
  }

  /**
   * A dynamic module of a supported package (`ServeStaticModule.forRoot(...)`): a module
   * of its own per call, with no metadata the application can see; the translator's
   * package module knows what it does (the IR's `package` record).
   */
  packageModule({ call, declaration, package: { providers = [], imports = [], ...record } }, host = null, inner = []) {
    if (this.modules.has(call)) return;
    const metatype = this.ids.idOf(declaration);
    const ir = {
      id: this.ids.idFor(call, declaration.name.text),
      name: declaration.name.text,
      metatype,
      source: this.bag.source(call),
      global: false,
      imports: [],
      dynamicImports: 0,
      // What the package's reader made the module provide (`@nestjs/config`'s
      // configuration factories); the rest comes from the translator's package module.
      providers,
      controllers: [],
      exports: [],
      enhancers: [],
      args: [],
      package: record,
    };
    this.modules.set(call, ir);
    // The modules the call imports (`registerAsync({ imports })`): the dynamic module's
    // own `imports`, read as the application's.
    if (imports.length > 0) {
      this.metadataList(host, ir, 'imports', imports, inner, []);
      ir.dynamicImports = ir.imports.length;
    }
  }

  /**
   * `CounterModule.register({ ... })` in `imports`: a static method of a `@Module()`
   * class of the application that returns `{ module, imports, providers, controllers,
   * exports, global }`. Returns what `module()` reads, null after a diagnostic, false
   * when the element is no call.
   */
  dynamicModule(host, node) {
    const { bag, checker } = this;
    let call = node;
    if (ts.isIdentifier(node)) {
      // `const Counter = CounterModule.register(...)`, used once or more: one module.
      const declaration = resolveSymbol(checker, node)?.declarations?.[0];
      const init = declaration && ts.isVariableDeclaration(declaration) && declaration.parent.flags & ts.NodeFlags.Const && declaration.initializer
        ? unwrapExpression(declaration.initializer)
        : null;
      if (!init || !ts.isCallExpression(init)) return false;
      call = init;
      // Read here, as the module graph's: the binary computes it (handler.mjs
      // `checkModuleStatements` leaves it alone).
      (this.project.dynamicModuleConsts ??= new Set()).add(declaration);
    }
    if (!ts.isCallExpression(call)) return false;
    const fail = (at, message) => {
      bag.at(at, Code.MODULE_METADATA, message, { help: DI_HELP });
      return null;
    };
    const callee = unwrapExpression(call.expression);
    if (packageExport(checker, callee, ['@nestjs/common'])?.name === 'forwardRef') return fail(node, '`forwardRef()` are not supported yet');
    if (!ts.isPropertyAccessExpression(callee) || !ts.isIdentifier(callee.name)) return fail(node, 'dynamic modules are not supported yet');
    const owner = classDeclarationOf(checker, unwrapExpression(callee.expression));
    if (!owner) {
      // `ObserveModule.forRoot(...)`, `ObserveModule` from `createObserveModule()`.
      const binding = packageFactoryBinding(checker, callee.expression);
      if (binding) {
        const record = readPackageFactoryModule(this.project, bag, call, binding, callee.name.text);
        return record ? { call, declaration: binding.declaration, package: record } : null;
      }
    }
    if (owner && isFromPackage(owner)) {
      // A supported package's module: its package module reads the call.
      // A package's `registerAsync()` makes an options provider and imports modules the
      // way the application's own providers and imports are read.
      if (refusedRelease(bag, call, owner, `\`${owner.name.text}.${callee.name.text}()\``)) return null;
      const hooks = { factoryProvider: (token, fn, list, source) => this.factoryProvider(host, token, fn, list, [], source) };
      const record = readPackageModule(this.project, bag, call, owner, callee.name.text, hooks);
      if (record) return { call, declaration: owner, package: record };
      if (record === null) return null;
    }
    if (!owner || isFromPackage(owner)) {
      const name = callee.getText();
      return fail(node, `dynamic modules of packages are not supported yet (\`${name}()\`)`);
    }
    const value = this.loads.valueAt(host, owner);
    if (value !== 'class') {
      if (value === 'ReferenceError') this.referenceError(callee.expression);
      else fail(callee.expression, `\`${owner.name.text}\` is \`undefined\` here (a circular import): calling \`${callee.name.text}()\` on it would throw`);
      return null;
    }
    const method = owner.members.find(
      (m) =>
        ts.isMethodDeclaration(m) &&
        m.body &&
        ts.isIdentifier(m.name) &&
        m.name.text === callee.name.text &&
        (ts.getModifiers(m) ?? []).some((mod) => mod.kind === ts.SyntaxKind.StaticKeyword),
    );
    if (!method) return fail(callee.name, `\`${callee.getText()}\` is not a static method of \`${owner.name.text}\` with a body`);
    if (isAsync(method)) return fail(method, 'async dynamic modules are not supported yet');
    const [only, ...rest] = method.body.statements;
    const returned = rest.length === 0 && only && ts.isReturnStatement(only) && only.expression ? unwrapExpression(only.expression) : null;
    if (!returned || !ts.isObjectLiteralExpression(returned)) {
      return fail(only ?? method, 'a dynamic module\'s method must be a single `return { module: ..., ... }` here');
    }
    // The parameters and the call's arguments, evaluated once (by the call).
    const locals = [];
    const args = [];
    for (const [index, parameter] of method.parameters.entries()) {
      if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer || !parameterName(parameter.name)) {
        return fail(parameter, 'parameters of a dynamic module\'s method must be plain names (no defaults, rest or destructuring) here');
      }
      const arg = call.arguments[index];
      if (arg && ts.isSpreadElement(arg)) return fail(arg, 'spread arguments are not supported yet');
      const value = arg ? compileExpression(this.project, arg, bag, [], call) : { kind: 'undefined' };
      if (!value) return null;
      locals.push([resolveSymbol(checker, parameter.name), parameter.name.text]);
      args.push({ name: parameter.name.text, value });
    }
    for (const extra of call.arguments.slice(method.parameters.length)) {
      if (!compileExpression(this.project, extra, bag, [], call)) return null;
    }
    let declaration = null;
    let global = false;
    const lists = [];
    for (const property of returned.properties) {
      const name = ts.isPropertyAssignment(property) && ts.isIdentifier(property.name) ? property.name.text : null;
      if (name === 'module') {
        declaration = classDeclarationOf(checker, unwrapExpression(property.initializer));
        if (!declaration || isFromPackage(declaration) || !this.decorators(declaration).some((d) => d.nest?.name === 'Module')) {
          return fail(property.initializer, '`module` must be a @Module() class of this application');
        }
      } else if (name === 'global') {
        const flag = unwrapExpression(property.initializer);
        if (flag.kind !== ts.SyntaxKind.TrueKeyword && flag.kind !== ts.SyntaxKind.FalseKeyword) return fail(flag, '`global` must be `true` or `false` here');
        global = flag.kind === ts.SyntaxKind.TrueKeyword;
      } else if (['imports', 'providers', 'controllers', 'exports'].includes(name)) {
        const list = unwrapExpression(property.initializer);
        if (!ts.isArrayLiteralExpression(list)) return fail(property.initializer, `\`${name}\` must be an array literal here`);
        lists.push({ key: name, list: list.elements });
      } else {
        return fail(property, name ? `\`${name}\` in a dynamic module is not supported yet` : 'dynamic module properties must be `key: value` entries here');
      }
    }
    if (!declaration) return fail(returned, 'a dynamic module needs `module: <the module class>`');
    return { call, declaration, global, lists, method, locals, args };
  }

  /**
   * `{ provide: token, useClass | useValue | useFactory (with inject) | useExisting }`
   * in `providers`, as IR; null after a diagnostic.
   */
  customProvider(host, element, locals) {
    const { bag, checker } = this;
    const fail = (node, message) => {
      bag.at(node, Code.MODULE_METADATA, message, { help: DI_HELP });
      return null;
    };
    const properties = new Map();
    for (const property of element.properties) {
      const name = ts.isPropertyAssignment(property) && ts.isIdentifier(property.name) ? property.name.text : null;
      if (!name || !['provide', 'useClass', 'useValue', 'useFactory', 'useExisting', 'inject'].includes(name)) {
        return fail(property, name ? `\`${name}\` in a custom provider is not supported yet` : 'custom provider properties must be `key: value` entries here');
      }
      properties.set(name, property.initializer);
    }
    const provide = properties.get('provide');
    if (!provide) return fail(element, 'a custom provider needs `provide`');
    const core = packageExport(checker, unwrapExpression(provide), ['@nestjs/core']);
    if (core && core.name.startsWith('APP_')) return fail(provide, `\`${core.name}\` providers are not supported yet`);
    const kinds = ['useClass', 'useValue', 'useFactory', 'useExisting'].filter((k) => properties.has(k));
    if (kinds.length !== 1) return fail(element, 'a custom provider takes exactly one of `useClass`, `useValue`, `useFactory` and `useExisting`');
    const [kind] = kinds;
    if (properties.has('inject') && kind !== 'useFactory') return fail(properties.get('inject'), '`inject` belongs to `useFactory`');
    const token = this.tokenOf(host, provide);
    if (!token) return null;
    if (token.kind === 'undefined') return fail(provide, 'a provider token that is `undefined` here (a circular import) is not supported');
    const source = bag.source(element);
    const value = properties.get(kind);
    if (kind === 'useClass') {
      const target = classDeclarationOf(checker, unwrapExpression(value));
      if (!target || isFromPackage(target)) return fail(value, '`useClass` takes a class of this application');
      const loaded = this.loads.valueAt(host, target);
      if (loaded === 'ReferenceError') {
        this.referenceError(value);
        return null;
      }
      if (loaded !== 'class') return fail(value, 'a `useClass` class that is `undefined` here (a circular import) is not supported');
      this.provider(target, value, { requireInjectable: false });
      return { kind: 'useClass', token, class: this.ids.idOf(target), source };
    }
    if (kind === 'useValue') {
      const compiled = compileExpression(this.project, value, bag, locals, value);
      return compiled && { kind: 'useValue', token, value: compiled, source };
    }
    if (kind === 'useExisting') {
      const existing = this.tokenOf(host, value);
      return existing && { kind: 'useExisting', token, existing, source };
    }
    return this.factoryProvider(host, token, value, properties.get('inject'), locals, source);
  }

  /**
   * `{ provide: token, useFactory: value, inject: list }` as IR (`list` may be
   * undefined); null after a diagnostic. Also the options provider of a package's
   * `registerAsync()` (`JwtModule`).
   */
  factoryProvider(host, token, value, list, locals, source) {
    const { bag } = this;
    const fail = (node, message) => {
      bag.at(node, Code.MODULE_METADATA, message, { help: DI_HELP });
      return null;
    };
    const fn = unwrapExpression(value);
    if (!ts.isArrowFunction(fn) && !ts.isFunctionExpression(fn)) return fail(value, '`useFactory` takes an arrow function or a function expression here');
    const inject = [];
    if (list) {
      const array = unwrapExpression(list);
      if (!ts.isArrayLiteralExpression(array)) return fail(list, '`inject` must be an array literal here');
      for (const item of array.elements) {
        const node = unwrapExpression(item);
        if (ts.isObjectLiteralExpression(node)) {
          // `{ token, optional: true }`
          const get = (name) => node.properties.find((p) => ts.isPropertyAssignment(p) && ts.isIdentifier(p.name) && p.name.text === name);
          const tokenProperty = get('token');
          const optional = get('optional');
          const flag = optional && unwrapExpression(optional.initializer);
          if (!tokenProperty || !optional || node.properties.length !== 2 || (flag.kind !== ts.SyntaxKind.TrueKeyword && flag.kind !== ts.SyntaxKind.FalseKeyword)) {
            return fail(item, '`inject` entries are tokens or `{ token, optional: true | false }` here');
          }
          const dep = this.tokenOf(host, tokenProperty.initializer);
          if (!dep) return null;
          inject.push({ token: dep, optional: flag.kind === ts.SyntaxKind.TrueKeyword, source: bag.source(item) });
        } else {
          const dep = this.tokenOf(host, item);
          if (!dep) return null;
          inject.push({ token: dep, optional: false, source: bag.source(item) });
        }
      }
    }
    // What each parameter is, from its declared type (as a constructor's): an object
    // whose methods the factory calls (a class instance `inject` gives it), or a value.
    const uses = fn.parameters.map((parameter) => {
      const usage = this.usage(parameter);
      if (usage.kind !== 'object') return { kind: 'value' };
      const packageType = parameter.type && ts.isTypeReferenceNode(parameter.type) ? packageTypeMethods(this.checker, parameter.type.typeName) : undefined;
      return { kind: 'object', target: usage.declaration ?? null, classId: usage.class ?? null, packageType };
    });
    const factory = compileFactory(this.project, fn, bag, locals, uses);
    return factory && { kind: 'useFactory', token, factory, inject, source };
  }

  /**
   * An injection token as the IR's `Token`: a class, a string (literal or `const`), or a
   * symbol (`Symbol('x')`, or a `const` holding one). Null after a diagnostic.
   */
  tokenOf(host, original) {
    const { bag, checker } = this;
    const node = unwrapExpression(original);
    const literal = stringLiteral(node);
    if (literal !== null) return { kind: 'string', value: literal };
    if (isSymbolCall(this.project, node)) return this.symbolToken(node, node);
    if (ts.isIdentifier(node) || ts.isPropertyAccessExpression(node)) {
      const symbol = resolveSymbol(checker, node);
      const declaration = symbol?.declarations?.[0];
      const target = symbol?.declarations?.find(ts.isClassDeclaration);
      if (target) {
        if (isFromPackage(target)) {
          const exported = readPackageToken(checker, bag, node);
          if (exported !== undefined) return exported;
          return { kind: 'class', id: this.ids.idOf(target), name: target.name.text };
        }
        const value = this.loads.valueAt(host, target);
        if (value === 'ReferenceError') {
          this.referenceError(node);
          return null;
        }
        if (value === 'undefined') return { kind: 'undefined' };
        return { kind: 'class', id: this.ids.idOf(target), name: target.name.text };
      }
      if (declaration && ts.isVariableDeclaration(declaration) && declaration.parent.flags & ts.NodeFlags.Const && declaration.initializer) {
        const init = unwrapExpression(declaration.initializer);
        const text = stringLiteral(init);
        if (text !== null) return { kind: 'string', value: text };
        if (isSymbolCall(this.project, init)) return this.symbolToken(declaration, init);
      }
      // `EventEmitter2` of @nestjs/event-emitter: a value that is no class declaration.
      const exported = symbol && symbol.flags & ts.SymbolFlags.Value ? readPackageToken(checker, bag, node) : undefined;
      if (exported !== undefined) return exported;
    }
    bag.at(original, Code.MODULE_METADATA, 'this token is not supported yet', { help: TOKEN_HELP });
    return null;
  }

  /** A symbol token: one per `Symbol()` call, named after its description. */
  symbolToken(key, call) {
    const description = stringLiteral(call.arguments[0]) ?? '';
    if (!this.symbols.has(key)) {
      this.symbols.set(key, { kind: 'symbol', id: this.ids.idFor(key, `Symbol(${description})`), description });
    }
    return this.symbols.get(key);
  }

  /**
   * One element of a `@Module()` array: a class of the application, and what it is
   * when the decorator runs (`undefined` with a circular import).
   */
  entry(host, key, element) {
    const { bag } = this;
    element = unwrapExpression(element);
    if (ts.isSpreadElement(element)) {
      bag.at(element, Code.MODULE_METADATA, `spread elements in \`${key}\` are not supported yet`, { help: DI_HELP });
      return null;
    }
    if (ts.isCallExpression(element)) {
      const what = packageExport(this.checker, element.expression, ['@nestjs/common'])?.name === 'forwardRef' ? '`forwardRef()`' : 'dynamic modules';
      bag.at(element, Code.MODULE_METADATA, `${what} are not supported yet`, { help: DI_HELP });
      return null;
    }
    if (ts.isObjectLiteralExpression(element)) {
      bag.at(element, Code.MODULE_METADATA, `custom providers (\`{ provide, useClass/useValue/useFactory }\`) are not supported yet`, {
        help: `${DI_HELP}; a class provider listed by its class works`,
      });
      return null;
    }
    const target = classDeclarationOf(this.checker, element);
    if (!target || isFromPackage(target)) {
      bag.at(element, Code.MODULE_METADATA, `\`${key}\` entries must be classes declared in this application`, { help: DI_HELP });
      return null;
    }
    const value = this.loads.valueAt(host, target);
    if (value === 'ReferenceError') {
      this.referenceError(element);
      return null;
    }
    const defined = value === 'class';
    return {
      target: defined ? target : null,
      ir: { class: defined ? this.ids.idOf(target) : null, name: element.getText(), source: bag.source(element) },
    };
  }

  /** What Node throws when a decorator names a class that is not initialized yet. */
  referenceError(node) {
    this.bag.at(node, Code.WIRING, `ReferenceError: Cannot access '${node.getText()}' before initialization`, {
      help: 'the class is used before its declaration runs: it is declared further down the same file, or its file is still loading (a circular import between ES modules)',
    });
  }

  /** An entry of `imports`: a module, read in Nest's scan order. */
  imported(target, element, scope, index, host) {
    const decorators = this.decorators(target);
    const kind = decorators.find((d) => ['Injectable', 'Controller'].includes(d.nest?.name))?.nest.name;
    if (kind && !decorators.some((d) => d.nest?.name === 'Module')) {
      // Nest's InvalidClassModuleException (USING_INVALID_CLASS_AS_A_MODULE_MESSAGE).
      const quoted = `"${target.name.text}"`;
      const [decorator, list] = kind === 'Injectable' ? ['@Injectable()', 'providers'] : ['@Controller()', 'controllers'];
      this.bag.at(
        element,
        Code.WIRING,
        `${quoted} is decorated with ${decorator} and cannot appear in the "imports" array of a module. Please move ${quoted} to the "${list}" array of the importing module instead.`,
        { help: `Scope [${scope.join(' -> ')}]` },
      );
      return;
    }
    this.module(target, scope);
  }

  /**
   * An entry of `providers`: an `@Injectable()` class. A `useClass` class needs no
   * decorator when its constructor takes nothing (Nest needs none then).
   */
  provider(declaration, element, { requireInjectable = true } = {}) {
    if (this.providers.has(declaration)) return;
    this.providers.set(declaration, null);
    const { bag } = this;
    const decorators = this.decorators(declaration);
    const injectable = decorators.find((d) => d.nest?.name === 'Injectable');
    const takesParameters = declaration.members.some((m) => ts.isConstructorDeclaration(m) && m.parameters.length > 0);
    const gatewayNode = gatewayDecorator(this.checker, decorators);
    const catchNode = decorators.find((d) => d.nest?.name === 'Catch');
    if (!injectable && !gatewayNode && !catchNode && (requireInjectable || takesParameters)) {
      bag.at(element, Code.MODULE_METADATA, `\`${declaration.name.text}\` is not an @Injectable() class`, { help: DI_HELP });
      return;
    }
    const gateway = gatewayNode ? this.gateway(declaration, gatewayNode, decorators) : null;
    if (gatewayNode && !gateway) return;
    if (!gateway) rejectOtherDecorators(decorators.filter((d) => d !== catchNode), injectable, bag);
    const catches = catchNode ? this.caughtClasses(catchNode) : null;
    if (catchNode && !catches) return;
    if (!injectable) {
      // A plain class under `useClass`, a gateway or an exception filter.
    } else if (injectable.args === null) {
      bag.at(injectable.node, Code.DECORATOR, '`@Injectable` must be called: `@Injectable()`');
    } else if (injectable.args.length > 0) {
      bag.at(injectable.args[0], Code.DECORATOR, '`@Injectable()` options (scopes) are not supported yet', {
        help: 'M2 translates default (singleton) scoped providers',
      });
    }
    const members = this.classMembers(declaration, { routes: false, gateway, catches });
    if (members) {
      const { id, name, source, deps, fields, methods, constructorBody, base, streams } = members;
      if (base?.aroundMessages) this.skippable.set(id, { ...base.aroundMessages, why: `extends \`${base.text}\`, which ${base.aroundMessages.why}` });
      else if (base && base.kind !== 'filter') this.httpOnly.set(id, `it extends \`${base.text}\`, which reads an HTTP request`);
      if (streams) this.gatewayOnly.set(id, 'it makes an Observable of its own (`of()`, `from()`, ...) or uses `filter()` or `take()`, which is supported around the message handlers of a gateway only');
      this.providers.set(declaration, {
        id,
        name,
        source,
        deps,
        fields,
        methods,
        ...(constructorBody?.length ? { constructor: constructorBody } : {}),
        ...(catches ? { catches } : {}),
        ...(gateway ? { gateway: gateway.ir } : {}),
      });
    }
  }

  /**
   * What the decorators of a `@WebSocketGateway()` class say (M24): `{ ir, servers }`,
   * filled in further while its members are read; null after a diagnostic.
   */
  gateway(declaration, decorator, decorators) {
    const { bag, checker, project } = this;
    for (const type of checker.getBaseTypes(checker.getTypeAtLocation(declaration)).flatMap((base) => base.symbol?.declarations ?? []).concat(declaration)) {
      const held = type.members?.find((m) => ts.isPropertyDeclaration(m) && isStaticMember(m) && this.decorators(m).some((d) => websocketsDecorator(checker, d) === 'WebSocketServer'));
      if (held) bag.at(held, Code.DECORATOR, '`@WebSocketServer()` on a static property is not supported: Nest gives the server to a property of the instance and leaves `null` in this one', { help: gatewayHelp() });
    }
    this.gateways.push({ node: decorator.node, dir: packageDirOf(resolveSymbol(checker, decorator.callee).declarations[0].getSourceFile().fileName, WEBSOCKETS.specifier) });
    const enhanced = { guards: [], interceptors: [], pipes: [], filters: [], metadata: [] };
    for (const other of decorators) {
      if (other === decorator || other.nest?.name === 'Injectable') continue;
      if (!this.enhancerDecorator(other, enhanced, 'class')) bag.at(other.node, Code.DECORATOR, `\`@${other.text}\` is not supported yet`);
    }
    const args = readGatewayArguments(project, bag, decorator, (node) => compileInitializer(project, node, bag, decorator.node));
    return args && { ir: { ...args, ...enhanced, handlers: [], hookFilters: [] }, servers: [], pipes: enhanced.pipes, declaration };
  }

  /** The classes of `@Catch(...)`, by name, or null after a diagnostic. */
  caughtClasses(decorator) {
    const { bag, checker } = this;
    const names = [];
    for (const arg of decorator.args ?? []) {
      const node = unwrapExpression(arg);
      const nest = ts.isIdentifier(node) ? packageExport(checker, node, ['@nestjs/common']) : null;
      const known = ts.isIdentifier(node) && ((nest && /(Exception|^HttpException)$/.test(nest.name)) || packageErrorClass(checker, node)?.fields || (node.text === 'Error' && resolveSymbol(checker, node)?.declarations?.some((d) => /\/lib\.[^/]*\.d\.ts$/.test(d.getSourceFile().fileName))));
      if (!known) {
        bag.at(arg, Code.DECORATOR, '`@Catch()` takes `Error`, exception classes of @nestjs/common and `WsException` here', { help: ENHANCER_HELP });
        return null;
      }
      names.push(nest?.name ?? resolveSymbol(checker, node).name);
    }
    return names;
  }

  /**
   * A method of a gateway with decorators: a `@SubscribeMessage()` handler, a hook with
   * `@UseFilters()`, or one that a package calls (`@OnEvent()`, `@Cron()`). The IR of the
   * method, or null after a diagnostic.
   */
  gatewayMethod(member, owner, gateway) {
    const ofPackage = (d) => isPackageMethodDecorator(this.checker, d);
    const all = this.decorators(member);
    const method = this.messageMethod(member, all.filter((d) => !ofPackage(d)), owner, gateway);
    const packaged = this.packageDecorators(all.filter(ofPackage));
    if (method && packaged.length > 0) method.decorators = packaged;
    return method;
  }

  messageMethod(member, decorators, owner, gateway) {
    const { bag, checker, project } = this;
    const name = member.name.text;
    const subscribe = decorators.filter((d) => websocketsDecorator(checker, d) === 'SubscribeMessage');
    const enhanced = { guards: [], interceptors: [], pipes: [], filters: [], metadata: [] };
    for (const decorator of decorators) {
      if (subscribe.includes(decorator)) continue;
      if (!this.enhancerDecorator(decorator, enhanced)) {
        const known = websocketsDecorator(checker, decorator);
        bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` is not supported ${known ? `on a method${known === 'WebSocketServer' ? ': Nest sets a property' : ' yet'}` : 'on a method of a gateway yet'}`, { help: gatewayHelp() });
        return null;
      }
    }
    if (subscribe.length === 0) {
      // Nest runs a hook with the exception filters only; its other decorators do nothing.
      if (HOOKS.has(name) && enhanced.filters.length > 0) gateway.ir.hookFilters.push({ method: name, filters: enhanced.filters });
      return this.method(member, owner, { clients: HOOKS.has(name) ? 1 : 0, servers: name === 'afterInit' ? 1 : 0 });
    }
    const [decorator, ...more] = subscribe;
    const fail = (node, message) => {
      bag.at(node, Code.DECORATOR, message, { help: gatewayHelp() });
      return null;
    };
    // (The decorators run bottom up, so the top one's message stays.)
    if (more.length > 0) return fail(more[0].node, 'a method may have only one `@SubscribeMessage()`: Nest keeps the message of the first');
    if (decorator.args?.length !== 1) return fail(decorator.node, '`@SubscribeMessage()` takes one message');
    const message = compileInitializer(project, decorator.args[0], bag, decorator.node);
    const params = readMessageParams(this, member, owner.declaration, [...gateway.pipes, ...enhanced.pipes]);
    if (!message || !params) return null;
    const locals = params.locals;
    const body = compileFunction(project, member, locals, bag, owner, { message: true, clients: params.clients, acks: params.acks });
    if (!body) return null;
    gateway.ir.handlers.push({ method: name, message, params: params.ir, ...enhanced, ...(params.acknowledges ? { acknowledges: true } : {}) });
    return { name, params: locals.map(([, local]) => local), async: isAsync(member), body, source: bag.source(member.name) };
  }

  /** A `@WebSocketServer()` field of a gateway: whether `member` is one. */
  serverField(member, owner, gateway) {
    const decorators = gateway ? this.decorators(member) : [];
    const server = decorators.find((d) => websocketsDecorator(this.checker, d) === 'WebSocketServer');
    if (!server) return false;
    const fail = (node, message) => this.bag.at(node, Code.DECORATOR, message, { help: gatewayHelp() });
    if (server.args?.length !== 0) fail(server.node, '`@WebSocketServer` must be called without arguments: `@WebSocketServer()`');
    else if (decorators.length > 1) fail(decorators.find((d) => d !== server).node, 'a property with `@WebSocketServer()` may have no other decorator here');
    else if (!ts.isIdentifier(member.name) || !parameterName(member.name)) fail(member.name, 'fields need a plain ASCII identifier name here');
    // Nest sets the property while it reads the instance's own ones: without a value
    // assigned in the class, that takes class fields that are defined.
    else if (member.initializer) fail(member.initializer, 'a property with `@WebSocketServer()` may have no value here: Nest replaces it');
    else {
      owner.fields.add(member.name.text);
      gateway.servers.push(member.name.text);
    }
    return true;
  }

  /**
   * The methods behind the `@WebSocketServer()` fields: the one that gives them their value,
   * and one for each that other providers read it with (`this.gateway.server`).
   */
  serverMethods(gateway, source) {
    if (!gateway || gateway.servers.length === 0) return [];
    gateway.ir.setServer = '#gateway.setServer';
    const value = { kind: 'local', name: 'server' };
    const body = gateway.servers.map((name) => ({ kind: 'expression', value: { kind: 'assign', target: { kind: 'field', name }, op: '=', value } }));
    return [
      { name: gateway.ir.setServer, params: ['server'], async: false, body, source },
      ...gateway.servers.map((name) => ({ name: serverReader(name), params: [], async: false, body: [{ kind: 'return', value: { kind: 'field', name } }], source })),
    ];
  }

  /** The name of a method that returns `value`, for `this.gateway.clients` of a service. */
  fieldMethod(target, name, params, value) {
    this.fieldMethods.set(name, { field: value.name ?? value.target.name, name, params, async: false, body: [{ kind: 'return', value }], source: this.bag.source(target.name) });
    return name;
  }

  /**
   * Gives those methods to the classes, and to every other provider with such a field: a
   * token may stand for another class (`{ provide: Service, useClass: Fake }`).
   */
  addFieldMethods() {
    const used = [...this.fieldMethods.values()];
    for (const ir of this.providers.values()) {
      if (ir) ir.methods.push(...used.filter((method) => ir.fields.some((field) => field.name === method.field)).map(({ field, ...method }) => method));
    }
  }

  /** An entry of `controllers`: a `@Controller()` class and its routes. */
  controller(declaration) {
    if (this.controllers.has(declaration)) return;
    this.controllers.set(declaration, null);
    const { bag } = this;
    const decorators = this.decorators(declaration);
    const controllerDecorator = decorators.find((d) => d.nest?.name === 'Controller');
    if (!controllerDecorator) {
      bag.at(declaration.name ?? declaration, Code.DECORATOR, `\`${declaration.name?.text}\` has no @Controller() decorator`);
      return;
    }
    const enhanced = { guards: [], interceptors: [], pipes: [], metadata: [] };
    for (const decorator of decorators) {
      if (decorator !== controllerDecorator && !this.enhancerDecorator(decorator, enhanced, 'class')) {
        bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` is not supported yet`);
      }
    }
    const path = readPathArgument(controllerDecorator, bag);
    const sseBefore = this.sseRoutes.length;
    const members = this.classMembers(declaration, { routes: true, controllerParams: path?.params ?? [], controllerPipes: enhanced.pipes });
    if (enhanced.interceptors.length > 0) {
      for (const node of this.sseRoutes.slice(sseBefore)) {
        bag.at(node, Code.DECORATOR, 'an `@Sse()` route of a controller with `@UseInterceptors()` is not supported yet', { help: SSE_HELP });
      }
    }
    if (members) {
      const { id, name, source, deps, fields, methods, routes, constructorBody } = members;
      this.controllers.set(declaration, {
        id,
        name,
        source,
        path: path?.text ?? null,
        deps,
        fields,
        methods,
        routes,
        ...enhanced,
        ...(constructorBody?.length ? { constructor: constructorBody } : {}),
      });
    }
  }

  /**
   * The constructor's injected parameters, the fields and the methods of a provider or
   * controller (and its routes, for a controller).
   */
  classMembers(declaration, { routes: withRoutes, controllerParams = [], controllerPipes = [], gateway = null, catches = null }) {
    const { bag, project } = this;
    const chain = classChain(this.checker, declaration, (node, message) => bag.at(node, Code.CLASS_MEMBER, message), (expression) => readPackageBase(project, bag, expression));
    if (!chain) return null;
    const owner = {
      id: this.ids.idOf(declaration),
      name: declaration.name.text,
      declaration,
      fields: new Set(),
      deps: new Map(),
      /** Dependencies typed with a package's injectable: name -> `{ specifier, name, methods }`. */
      packageTypes: new Map(),
      /** Fields `logger = new Logger(...)` of @nestjs/common: name -> `{ context, timestamp }`. */
      loggers: new Map(),
      methods: new Map(),
      /** `get name() { ... }` accessors, by name. */
      getters: new Map(),
      idOf: (target) => this.ids.idOf(target),
      /** The methods that read and write a field of another provider ([`addFieldMethods`]). */
      fieldReader: (target, name) => this.fieldMethod(target, `#field.get_${name}`, [], { kind: 'field', name }),
      fieldWriter: (target, name) => this.fieldMethod(target, `#field.set_${name}`, ['value'], { kind: 'assign', target: { kind: 'field', name }, op: '=', value: { kind: 'local', name: 'value' } }),
      /** A package's class the chain ends with (`AuthGuard('jwt')`), if any. */
      base: chain.base ?? null,
      /** The class has `@Catch()`: `catch()` gets what was thrown. */
      catches: catches !== null,
    };
    if (chain.length > 1 || chain.base) return this.inheritedMembers(declaration, chain, owner, { withRoutes, controllerParams, controllerPipes, gateway });
    const deps = [];
    const propertyDeps = [];
    const fieldMembers = [];
    const loggerMembers = [];
    const methodMembers = [];
    const getterMembers = [];
    let constructorMember = null;
    const constructorParams = [];
    for (const member of declaration.members) {
      // Static fields and methods belong to the module scope: read when code uses them.
      if (isStaticMember(member) && !ts.isClassStaticBlockDeclaration(member)) continue;
      if (ts.isConstructorDeclaration(member)) {
        if (!member.body) continue;
        if (member.body.statements.length) constructorMember = member;
        for (const parameter of member.parameters) {
          const dep = this.dependency(declaration, parameter);
          if (!dep) continue;
          deps.push(dep.ir);
          if (isParameterProperty(parameter)) this.ownDependency(owner, dep);
          else if (dep.usage === 'object' && !dep.logger) {
            // A plain parameter: the constructor's body calls its methods.
            owner.deps.set(dep.ir.name, dep.target);
            if (dep.packageType) owner.packageTypes.set(dep.ir.name, dep.packageType);
          }
          constructorParams.push([resolveSymbol(this.checker, parameter.name), dep.ir.name, dep.usage === 'object' && !dep.logger ? 'dependency' : 'depValue']);
        }
      } else if (ts.isGetAccessorDeclaration(member)) {
        if (!member.body || !this.checkMember(member, 'getters')) continue;
        owner.getters.set(member.name.text, member);
        getterMembers.push(member);
      } else if (ts.isSetAccessorDeclaration(member)) {
        bag.at(member, Code.CLASS_MEMBER, 'setters are not supported yet');
      } else if (ts.isPropertyDeclaration(member) && ts.getDecorators(member)?.length) {
        // `@Inject(TOKEN) private readonly x: T;`: set by Nest after the constructor.
        if (this.serverField(member, owner, gateway)) fieldMembers.push(member);
        else propertyDeps.push(member);
      } else if (ts.isPropertyDeclaration(member)) {
        if (!this.checkMember(member, 'fields')) continue;
        // `private readonly logger = new Logger(Cats.name)`: its lines are written by
        // the runtime's logger, so it is no field of the instance.
        if (member.initializer && newNestLogger(this.checker, member.initializer)) {
          loggerMembers.push(member);
          continue;
        }
        owner.fields.add(member.name.text);
        fieldMembers.push(member);
      } else if (ts.isMethodDeclaration(member)) {
        if (!member.body) continue; // an overload signature
        if (!this.checkMember(member, 'methods')) continue;
        owner.methods.set(member.name.text, member);
        methodMembers.push(member);
      } else if (!ts.isSemicolonClassElement(member)) {
        bag.at(member, Code.CLASS_MEMBER, 'only fields, methods, getters, static fields and methods and a constructor are supported in classes yet');
      }
    }

    for (const member of propertyDeps) {
      const dep = this.dependency(declaration, member);
      if (!dep) {
        // It has its diagnostic: reading it needs no other.
        if (ts.isIdentifier(member.name)) owner.fields.add(member.name.text);
        continue;
      }
      deps.push(dep.ir);
      this.ownDependency(owner, dep);
    }
    for (const member of loggerMembers) {
      const logger = compileLogger(project, newNestLogger(this.checker, member.initializer), bag);
      // After a diagnostic, its lines are still read (their own diagnostics).
      owner.loggers.set(member.name.text, logger ?? { context: { kind: 'undefined' }, timestamp: false });
    }
    const fields = [];
    for (const member of fieldMembers) {
      if (member.initializer) {
        const value = compileInitializer(project, member.initializer, bag);
        if (value) fields.push({ name: member.name.text, value, source: bag.source(member) });
      } else {
        fields.push({ name: member.name.text, value: this.unsetField(member, gateway), source: bag.source(member) });
      }
    }
    const methods = [];
    const routes = [];
    for (const member of methodMembers) {
      const decorators = this.decorators(member);
      if (gateway && decorators.length > 0) {
        const method = this.gatewayMethod(member, owner, gateway);
        if (method) methods.push(method);
        continue;
      }
      // A controller's method with a decorator is a route handler, unless its only
      // decorators are a package's method decorators (`@OnEvent()`).
      if (withRoutes && decorators.some((d) => !isPackageMethodDecorator(this.checker, d))) {
        const route = readRoute(this, member, controllerParams, owner, controllerPipes);
        if (route) routes.push(route);
        continue;
      }
      const packageDecorators = this.packageDecorators(decorators);
      const method = this.method(member, owner, { clients: gateway && HOOKS.has(member.name.text) ? 1 : 0, servers: gateway && member.name.text === 'afterInit' ? 1 : 0 });
      if (method && packageDecorators.length > 0) method.decorators = packageDecorators;
      if (method) methods.push(method);
    }
    for (const member of getterMembers) {
      for (const decorator of this.decorators(member)) bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` is not supported on a getter`);
      const body = compileFunction(project, member, [], bag, owner);
      if (body) methods.push({ name: member.name.text, params: [], async: false, body, source: bag.source(member.name), getter: true });
    }
    const constructorBody = constructorMember ? compileConstructor(project, constructorMember, constructorParams, bag, owner) : null;
    methods.push(...this.serverMethods(gateway, bag.source(declaration.name)));
    return { id: owner.id, name: owner.name, source: bag.source(declaration.name), deps, fields, methods, routes, constructorBody, streams: owner.streams };
  }

  /**
   * The members of a provider or controller that extends classes of the application
   * (M10), as one class: the constructor that runs (the nearest one) gives the injected
   * parameters, Nest reading its `design:paramtypes` through the prototype chain; fields,
   * getters and methods come from the whole chain (a subclass's override wins); a base
   * class's parameter property is the provider passed on under its name, or a field.
   * `super.method()` calls get the base method compiled for this class under a hidden
   * name. The construction is one constructor body (`compileInheritedConstructor`).
   */
  inheritedMembers(declaration, chain, owner, { withRoutes, controllerParams, controllerPipes, gateway }) {
    const { bag, project } = this;
    owner.chain = chain;
    owner.superMethods = new Map();
    owner.superMethod = (member) => {
      if (!owner.superMethods.has(member)) owner.superMethods.set(member, `#super:${member.parent.name?.text}.${member.name.text}`);
      return owner.superMethods.get(member);
    };
    const constructorOf = (c) => c.members.find((m) => ts.isConstructorDeclaration(m) && m.body) ?? null;
    const runs = [...chain].reverse().find(constructorOf) ?? null;
    // TypeScript writes `design:paramtypes` only for a decorated class: without it Nest
    // would inject nothing into an inherited constructor.
    if (runs && runs !== declaration && constructorOf(runs).parameters.length > 0 && !ts.getDecorators(runs)?.length) {
      bag.at(runs.name ?? runs, Code.CLASS_MEMBER, `\`${owner.name}\` uses the constructor of \`${runs.name?.text}\`, which has no decorator: TypeScript records no parameter types for it, so Nest would inject nothing; add \`@Injectable()\` to \`${runs.name?.text}\``, { help: DI_HELP });
      return null;
    }
    const deps = [];
    const params = [];
    const byName = new Map();
    for (const parameter of runs ? constructorOf(runs).parameters : []) {
      const dep = this.dependency(runs, parameter);
      if (!dep) continue;
      deps.push(dep.ir);
      byName.set(dep.ir.name, dep);
      if (isParameterProperty(parameter)) this.ownDependency(owner, dep);
      else if (dep.usage === 'object' && !dep.logger) {
        owner.deps.set(dep.ir.name, dep.target);
        if (dep.packageType) owner.packageTypes.set(dep.ir.name, dep.packageType);
      }
      params.push([resolveSymbol(this.checker, parameter.name), dep.ir.name, dep.usage === 'object' && !dep.logger ? 'dependency' : 'depValue']);
    }
    // A package's base class whose constructor Nest injects into (`ThrottlerGuard`): the
    // class inherits it when no class of the chain has a constructor.
    if (!runs && owner.base?.deps) deps.push(...owner.base.deps(bag.source(declaration.name)));
    for (const c of chain) {
      if (c === runs || !constructorOf(c)) continue;
      for (const parameter of constructorOf(c).parameters) {
        if (!isParameterProperty(parameter) || !ts.isIdentifier(parameter.name)) continue;
        const dep = byName.get(parameter.name.text);
        if (!dep) owner.fields.add(parameter.name.text);
        else if (dep.ir.kind === 'parameter') {
          dep.ir.kind = 'parameterProperty';
          this.ownDependency(owner, dep);
        }
      }
    }
    const propertyDeps = [];
    const loggerMembers = [];
    const fields = new Map();
    for (const c of chain) {
      for (const member of c.members) {
        if (isStaticMember(member) && !ts.isClassStaticBlockDeclaration(member)) continue;
        if (ts.isConstructorDeclaration(member) || ts.isSemicolonClassElement(member)) continue;
        if (ts.isPropertyDeclaration(member) && ts.getDecorators(member)?.length) {
          if (!this.serverField(member, owner, gateway)) propertyDeps.push([c, member]);
          else if (!fields.has(member.name.text)) fields.set(member.name.text, member);
        } else if (ts.isPropertyDeclaration(member)) {
          if (!this.checkMember(member, 'fields')) continue;
          if (member.initializer && newNestLogger(this.checker, member.initializer)) {
            loggerMembers.push(member);
            continue;
          }
          owner.fields.add(member.name.text);
          if (!fields.has(member.name.text)) fields.set(member.name.text, member);
        } else if (ts.isMethodDeclaration(member)) {
          if (!member.body || !this.checkMember(member, 'methods')) continue;
          if (c !== declaration && !gateway && this.decorators(member).length > 0) {
            bag.at(member.name, Code.CLASS_MEMBER, 'decorated methods of a base class (route handlers, package listeners) are not supported yet');
            continue;
          }
          if (gateway) this.checkOverride(owner.methods.get(member.name.text), member);
          owner.methods.delete(member.name.text);
          owner.methods.set(member.name.text, member);
        } else if (ts.isGetAccessorDeclaration(member)) {
          if (!member.body || !this.checkMember(member, 'getters')) continue;
          owner.getters.set(member.name.text, member);
        } else if (ts.isSetAccessorDeclaration(member)) {
          bag.at(member, Code.CLASS_MEMBER, 'setters are not supported yet');
        } else {
          bag.at(member, Code.CLASS_MEMBER, 'only fields, methods, getters, static fields and methods and a constructor are supported in classes yet');
        }
      }
    }
    for (const [c, member] of propertyDeps) {
      const dep = this.dependency(c, member);
      if (!dep) continue;
      deps.push(dep.ir);
      this.ownDependency(owner, dep);
    }
    const base = owner.base;
    if (base) {
      // Members of the package's class that its code calls or reads in ways not
      // reproduced here, and the methods it calls on the class.
      for (const c of chain) {
        for (const member of c.members) {
          const name = member.name && ts.isIdentifier(member.name) ? member.name.text : null;
          if (name && !isStaticMember(member) && base.members.has(name)) {
            bag.at(member.name, Code.CLASS_MEMBER, `\`${name}\` of \`${base.text}\` cannot be replaced here${base.memberReasons?.[name] ? `: ${base.memberReasons[name]}` : ''}`, { help: base.help });
          }
        }
      }
      for (const name of base.requires) {
        if (!owner.methods.has(name)) bag.at(declaration.name, Code.CLASS_MEMBER, `\`${owner.name}\` extends \`${base.text}\` and needs a \`${name}()\` method: passport calls it`, { help: base.help });
      }
    }
    for (const member of loggerMembers) {
      const logger = compileLogger(project, newNestLogger(this.checker, member.initializer), bag);
      owner.loggers.set(member.name.text, logger ?? { context: { kind: 'undefined' }, timestamp: false });
    }
    const methods = [];
    const routes = [];
    // Nest's scanner goes from the class to its bases, which is the order of the handlers.
    const members = [...owner.methods.values()];
    if (gateway) members.sort((a, b) => chain.indexOf(b.parent) - chain.indexOf(a.parent));
    for (const member of members) {
      const decorators = this.decorators(member);
      if (gateway && decorators.length > 0) {
        const method = this.gatewayMethod(member, owner, gateway);
        if (method) methods.push(method);
        continue;
      }
      if (withRoutes && decorators.some((d) => !isPackageMethodDecorator(this.checker, d))) {
        const route = readRoute(this, member, controllerParams, owner, controllerPipes);
        if (route) routes.push(route);
        continue;
      }
      const packageDecorators = this.packageDecorators(decorators);
      const method = this.method(member, owner, { clients: gateway && HOOKS.has(member.name.text) ? 1 : 0, servers: gateway && member.name.text === 'afterInit' ? 1 : 0 });
      if (method && packageDecorators.length > 0) method.decorators = packageDecorators;
      if (method) methods.push(method);
    }
    for (const member of owner.getters.values()) {
      for (const decorator of this.decorators(member)) bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` is not supported on a getter`);
      const body = compileFunction(project, member, [], bag, owner);
      if (body) methods.push({ name: member.name.text, params: [], async: false, body, source: bag.source(member.name), getter: true });
    }
    const constructorBody = compileInheritedConstructor(project, chain, params, bag, owner);
    // `super.method()` targets, which may call further ones.
    for (const [member, name] of owner.superMethods) {
      const method = this.method(member, owner, { called: true });
      if (method) methods.push({ ...method, name });
    }
    // The methods the class inherits from the package's class (`AuthGuard('jwt')`'s
    // `canActivate` and `handleRequest`, unless the class has its own).
    if (base) {
      for (const method of base.methods(owner.id, new Set(owner.methods.keys()))) methods.push({ ...method, source: bag.source(declaration.name) });
    }
    methods.push(...this.serverMethods(gateway, bag.source(declaration.name)));
    return {
      id: owner.id,
      name: owner.name,
      source: bag.source(declaration.name),
      deps,
      fields: [...fields].map(([name, member]) => ({ name, value: this.unsetField(member, gateway), source: bag.source(member) })),
      methods,
      routes,
      constructorBody,
      base,
      streams: owner.streams,
    };
  }

  /**
   * The parameters' decorators of a method of a gateway stay when a subclass overrides it:
   * TypeScript's helper adds those of the override to them. Refused unless the override
   * repeats them.
   */
  checkOverride(base, member) {
    const decorated = (method) => method.parameters.flatMap((parameter, i) => (ts.getDecorators(parameter) ?? []).map((d) => `${i} ${d.expression.getText()}`));
    if (!base || !ts.getDecorators(member)?.length) return;
    const own = new Set(decorated(member));
    if (decorated(base).some((d) => !own.has(d))) this.bag.at(member.name, Code.DECORATOR, `\`${member.name.text}()\` overrides a method whose parameters have decorators, which Nest reads here too: write the same ones`, { help: gatewayHelp() });
  }

  /**
   * Whether code under `node` reads `symbol`, other than passing it on in its place to
   * `super.<method>(...)` (which gets the same `undefined`).
   */
  references(node, symbol, method) {
    let found = false;
    const visit = (n) => {
      if (found) return;
      if (ts.isIdentifier(n) && resolveSymbol(this.checker, n) === symbol) {
        const call = n.parent;
        const passedOn =
          ts.isCallExpression(call) &&
          ts.isPropertyAccessExpression(call.expression) &&
          call.expression.expression.kind === ts.SyntaxKind.SuperKeyword &&
          call.expression.name.text === method &&
          call.arguments[symbol.valueDeclaration?.parent?.parameters?.indexOf(symbol.valueDeclaration)] === n;
        if (!passedOn) found = true;
      } else {
        ts.forEachChild(n, visit);
      }
    };
    visit(node);
    return found;
  }

  /**
   * What a package's decorators record on a method (`@OnEvent()`, `@Cron()`): the IR's
   * `decorators`. They apply bottom up, and each appends its entry to the metadata.
   */
  packageDecorators(decorators) {
    const found = [];
    for (const decorator of decorators) {
      const read = readPackageDecorator(this.project, this.bag, decorator, 'method');
      if (read === undefined) this.bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` is not supported yet`);
      else if (read?.metadata) this.bag.at(decorator.node, Code.PACKAGE, `\`@${decorator.text}\` is supported on controllers and route handlers only`);
      else if (read) found.push(read.method);
    }
    return found.reverse();
  }

  /** Static, abstract, private-named, decorated-field and accessor members are not supported. */
  checkMember(member, what) {
    const modifiers = ts.getModifiers(member) ?? [];
    const unsupported = modifiers.find((m) =>
      [ts.SyntaxKind.StaticKeyword, ts.SyntaxKind.AbstractKeyword, ts.SyntaxKind.DeclareKeyword].includes(m.kind),
    );
    if (unsupported) {
      this.bag.at(unsupported, Code.CLASS_MEMBER, `\`${unsupported.getText()}\` ${what} are not supported yet`);
      return false;
    }
    if (!ts.isIdentifier(member.name) || !parameterName(member.name)) {
      this.bag.at(member.name, Code.CLASS_MEMBER, `${what} need a plain ASCII identifier name here`);
      return false;
    }
    if (ts.isPropertyDeclaration(member) && ts.getDecorators(member)?.length) {
      this.bag.at(ts.getDecorators(member)[0], Code.DECORATOR, 'decorators on fields are not supported yet');
      return false;
    }
    return true;
  }

  /** A method without a route decorator: a helper, a service method or a lifecycle hook. */
  method(member, owner, { clients = 0, servers = 0, called = false } = {}) {
    const params = [];
    const kinds = [];
    let rest = null;
    for (const parameter of member.parameters) {
      // Nest passes a hook of a gateway its arguments by position, whatever decorates them.
      const inert = (d) => (called || clients + servers > 0) && websocketsDecorator(this.checker, describeDecorator(this.checker, d));
      const decorator = ts.getDecorators(parameter)?.find((d) => !inert(d));
      if (decorator) {
        this.bag.at(decorator, Code.DECORATOR, 'parameter decorators are supported on route handlers and message handlers only');
        return null;
      }
      // `handleConnection(client, ...args)` as Nest declares it. The adapter passes a hook
      // the client and one more: the request, but on Socket.IO, or why the client left.
      if (clients > 0 && parameter.dotDotDotToken) {
        const passed = member.name.text === 'handleConnection' && !runsOnWs(this.project.program) ? 1 : 2;
        const names = Array.from({ length: Math.max(0, passed - params.length) }, (_, i) => `#p${params.length + i}`);
        const request = member.name.text === 'handleConnection' && params.length === 1 && ts.isIdentifier(parameter.name) ? resolveSymbol(this.checker, parameter.name) : null;
        rest = { parameter, names, request };
        for (const name of names) {
          kinds.push('value');
          params.push([null, name, 'value']);
        }
        continue;
      }
      // A default value or a pattern: a hidden parameter that the body's prologue binds.
      const hidden = hiddenParameter(parameter, params.length);
      if (hidden) {
        kinds.push('value');
        params.push([null, hidden, 'value', parameter]);
        continue;
      }
      if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || !parameterName(parameter.name)) {
        this.bag.at(parameter, Code.HANDLER_BODY, 'method parameters must be plain ASCII names (no rest parameters) here');
        return null;
      }
      // What a package's base class passes this method (`handleRequest()` of `AuthGuard()`).
      const given = owner?.base?.paramKinds?.[member.name.text]?.[params.length];
      const symbol = resolveSymbol(this.checker, parameter.name);
      if (given === 'unused' && member.body && this.references(member.body, symbol, member.name.text)) {
        this.bag.at(parameter, Code.HANDLER_BODY, `\`${parameter.name.text}\` is not supported here: the \`ExecutionContext\` that \`${owner.base.text}\` passes \`${member.name.text}()\` is not passed on yet`, { help: owner.base.help });
        return null;
      }
      let kind = given ?? parameterKind(this.checker, parameter);
      // `catch(exception, host)` of an exception filter gets what was thrown.
      if (owner?.catches && member.name.text === 'catch' && params.length === 0) kind = 'caught';
      // A helper's parameter typed with Express's `Request`: its callers pass the request.
      if (kind === 'value' && !given && isExpressRequestParameter(this.checker, parameter)) kind = 'request';
      kinds.push(['passportCaught', 'unused', 'request', 'caught'].includes(kind) ? 'value' : kind);
      params.push([symbol, parameter.name.text, kind]);
    }
    const body = compileFunction(this.project, member, params, this.bag, owner, {
      hook: clients > 0,
      clients: params.slice(0, clients).map(([symbol]) => symbol),
      // `afterInit(server)`
      servers: params.slice(0, servers).map(([symbol]) => symbol),
      // `handleConnection(client, request)`
      requests: clients > 0 && member.name.text === 'handleConnection' && !rest ? params.slice(1, 2).map(([symbol]) => symbol) : [],
      rest,
    });
    if (!body) return null;
    const method = { name: member.name.text, params: params.map(([, name]) => name), async: isAsync(member), body, source: this.bag.source(member.name) };
    if (kinds.some((kind) => kind !== 'value')) method.paramKinds = kinds;
    return method;
  }

  /**
   * `@UseGuards()`, `@UseInterceptors()`, `@UsePipes()`, `@SetMetadata()` or a metadata
   * decorator of the application, added to `target`. False for any other decorator.
   */
  enhancerDecorator(decorator, target, where = 'route') {
    const kind = ENHANCER_DECORATORS[decorator.nest?.name];
    // Exception filters of an HTTP route are not supported yet.
    if (kind === 'filter' && !target.filters) return false;
    if (kind) {
      if (decorator.args === null) {
        this.bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` must be called`);
        return true;
      }
      for (const arg of decorator.args) {
        const enhancer = this.enhancer(kind, arg, Code.DECORATOR);
        if (enhancer && this.enhancerFits(enhancer, arg, Boolean(target.filters))) target[`${kind}s`].push(enhancer);
        if (this.skippable.has(enhancer?.class)) this.skippableNodes.set(enhancer, arg);
      }
      return true;
    }
    if (decorator.nest?.name === 'SerializeOptions') {
      // `@SerializeOptions({ schema })`: what `StandardSchemaSerializerInterceptor` reads
      // (the handler's, else the class's). Other options are class-transformer's, which
      // `ClassSerializerInterceptor` would read: not supported.
      const fail = (node, message) => {
        this.bag.at(node, Code.DECORATOR, message, { help: SCHEMA_HELP });
        return true;
      };
      const options = decorator.args?.length === 1 ? unwrapExpression(decorator.args[0]) : null;
      const only = options && ts.isObjectLiteralExpression(options) && options.properties.length === 1 ? options.properties[0] : null;
      const named = only && (ts.isPropertyAssignment(only) || ts.isShorthandPropertyAssignment(only)) && ts.isIdentifier(only.name) && only.name.text === 'schema' ? only : null;
      if (!named) return fail(decorator.args?.[0] ?? decorator.node, '`@SerializeOptions()` takes `{ schema }` here (the options of class-transformer and `validateOptions` are not supported yet)');
      if (target.serializeSchema !== undefined) return fail(decorator.node, 'only one `@SerializeOptions()` is supported here');
      const host = where === 'class' ? decorator.node.parent : decorator.node.parent.parent;
      const schema = readSchema(this.project, this.bag, ts.isShorthandPropertyAssignment(named) ? named.name : named.initializer, { code: Code.DECORATOR, host: ts.isClassDeclaration(host) ? host : null });
      if (schema !== null) target.serializeSchema = schema;
      return true;
    }
    const metadata = this.metadataDecorator(decorator, where);
    if (metadata === false) return false;
    if (Array.isArray(metadata)) target.metadata.push(...metadata);
    else if (metadata) target.metadata.push(metadata);
    return true;
  }

  /**
   * `@SetMetadata(key, value)`, `@Roles(value)` of `Roles = Reflector.createDecorator()`
   * or of `Roles = (...roles) => SetMetadata('roles', roles)`: `{ key, value }`, null
   * after a diagnostic, false for any other decorator.
   */
  metadataDecorator(decorator, where) {
    const { bag, checker } = this;
    // `@CacheTTL(5000)`: a `SetMetadata` helper of a package.
    const exported = readPackageDecorator(this.project, bag, decorator, where);
    if (exported === null) return null;
    // `@ApiTags()`: metadata nothing reads while the application runs, checked where it is.
    if (exported?.inert) return null;
    // A helper that writes several keys (`@Throttle()`: one per option and throttler).
    if (exported && Array.isArray(exported.metadata)) return exported.metadata.map((entry) => ({ key: { kind: 'string', value: entry.key }, value: literalExpression(entry.value) }));
    if (exported) return { key: { kind: 'string', value: exported.metadata.key }, value: literalExpression(exported.metadata.value) };
    const fail = (node, message) => {
      bag.at(node, Code.DECORATOR, message, {
        help: 'metadata decorators are `SetMetadata(key, value)`, decorators made with `Reflector.createDecorator()`, or functions that return `SetMetadata(key, parameter)`',
      });
      return null;
    };
    const args = decorator.args;
    if (decorator.nest?.name === 'SetMetadata') {
      if (!args || args.length !== 2) return fail(decorator.node, '`@SetMetadata()` takes a key and a value');
      const key = metadataKeyOf(checker, args[0]);
      if (key?.kind !== 'string') return fail(args[0], 'the metadata key must be a string literal or a `const` string here');
      const value = compileInitializer(this.project, args[1], bag, decorator.node);
      return value && { key, value };
    }
    if (!ts.isIdentifier(decorator.callee)) return false;
    const created = createdDecorator(checker, decorator.callee);
    if (created) {
      if (!args) return fail(decorator.node, `\`@${decorator.text}\` must be called`);
      if (args.length > 1) return fail(args[1], 'a decorator made with `Reflector.createDecorator()` takes one value');
      // `SetMetadata(key, value === undefined ? {} : value)`
      const value = args.length === 0 ? { kind: 'object', properties: [] } : compileInitializer(this.project, args[0], bag, decorator.node);
      return value && { key: { kind: 'decorator', id: decoratorId(created) }, value };
    }
    const helper = metadataHelper(checker, decorator.callee);
    if (!helper) return false;
    if (!args) return fail(decorator.node, `\`@${decorator.text}\` must be called`);
    if (helper.problem) return fail(helper.problem.node, helper.problem.message);
    let value;
    if (helper.param === null) {
      value = compileInitializer(this.project, helper.value, bag, decorator.node);
    } else if (helper.rest) {
      const items = args.slice(helper.param).map((arg) => compileInitializer(this.project, arg, bag, decorator.node));
      value = items.every(Boolean) ? { kind: 'array', items } : null;
    } else {
      value = args[helper.param] ? compileInitializer(this.project, args[helper.param], bag, decorator.node) : { kind: 'undefined' };
    }
    return value && { key: helper.key, value };
  }

  /** The value of a field without an initializer: `@WebSocketServer()` puts `null` on the prototype. */
  unsetField(member, gateway) {
    const unset = gateway?.servers.includes(member.name.text) && !definesFields(this.project.program);
    return unset ? { kind: 'null' } : null;
  }

  /**
   * Whether an enhancer can run where `node` names it: around a gateway's messages
   * (`gateway`), or around HTTP routes. Reports it if not.
   */
  enhancerFits(enhancer, node, gateway) {
    const why = gateway
      ? { package: 'it is part of a package that reads an HTTP request', parseFilePipe: 'a message has no uploaded files', standardSchemaSerializer: 'it is reproduced for HTTP routes only' }[enhancer.kind] ?? this.httpOnly.get(enhancer.class)
      : this.gatewayOnly.get(enhancer.class);
    if (!why) return true;
    this.bag.at(node, Code.DECORATOR, `\`${unwrapExpression(node).getText()}\` is not supported ${gateway ? 'on a gateway' : 'on an HTTP route'}: ${why}`, { help: gateway ? gatewayHelp() : ENHANCER_HELP });
    return false;
  }

  /**
   * Refuses a guard of a package that reads HTTP requests (`ThrottlerGuard`) around a
   * message, unless decorators of the gateway leave it out there (`@SkipThrottle()`).
   */
  checkSkippedGuards() {
    const reported = new Set();
    for (const provider of this.providers.values()) {
      const gateway = provider?.gateway;
      for (const handler of gateway?.handlers ?? []) {
        const own = [...gateway.guards, ...handler.guards].map((enhancer) => ({ enhancer, node: this.skippableNodes.get(enhancer) }));
        for (const { enhancer, node } of [...this.globalEnhancers, ...own]) {
          const guard = this.skippable.get(enhancer.class);
          if (!guard || reported.has(node) || guard.skippedBy(handler.metadata, gateway.metadata)) continue;
          reported.add(node);
          this.bag.at(node, Code.DECORATOR, `\`${unwrapExpression(node).getText()}\` is not supported on a gateway: it ${guard.why}; put ${guard.skip()} on \`${provider.name}\` to leave its messages out`, { help: gatewayHelp() });
        }
      }
    }
  }

  /**
   * A guard, interceptor or pipe as the application names it (`kind` is `guard`,
   * `interceptor` or `pipe`): IR `{ kind: 'class' | 'instance' | 'validationPipe' |
   * 'parsePipe', ... }`, or null after a diagnostic.
   */
  enhancer(kind, original, code, { instanceOnly = false } = {}) {
    const { bag, checker } = this;
    const fail = (node, message) => {
      bag.at(node, code, message, { help: ENHANCER_HELP });
      return null;
    };
    const node = unwrapExpression(original);
    if (kind === 'pipe') {
      const file = readParseFilePipe(
        this.project,
        node,
        (at, message) => {
          bag.at(at, code, message, { help: PARSE_FILE_HELP });
          return null;
        },
        (at, message, help = FILE_TYPE_HELP) => {
          bag.at(at, Code.PACKAGE, message, { help });
          return null;
        },
      );
      if (file !== undefined) return file;
    }
    const isNew = ts.isNewExpression(node);
    const reference = isNew ? node.expression : node;
    const args = isNew ? [...(node.arguments ?? [])] : [];
    // A guard class a package makes (`@UseGuards(AuthGuard('jwt'))`): Nest creates it as
    // the class it is, one per name (`AuthGuard()` memoizes it).
    if (ts.isCallExpression(node)) {
      // An interceptor class a package makes per call (`FileInterceptor('file')`).
      const factory = resolveSymbol(checker, unwrapExpression(node.expression))?.declarations?.[0];
      if (factory && refusedRelease(bag, node, factory, `\`${unwrapExpression(node.expression).getText()}()\``)) return null;
      const made = readPackageEnhancerFactory(this.project, bag, node, kind, { instanceOnly });
      if (made !== undefined) return made;
      const base = readPackageBase(this.project, bag, node);
      if (base === null) return null;
      if (base) {
        if (base.kind !== 'guard' || kind !== 'guard') return fail(node, `\`${base.text}\` is not ${kind === 'interceptor' ? 'an' : 'a'} ${kind}`);
        if (instanceOnly) return fail(node, `a global guard must be an instance here: \`${base.text}\` is a class (provide it with \`{ provide: APP_GUARD, useClass: JwtAuthGuard }\` and a class that extends it)`);
        const key = `${base.specifier}:${base.key}`;
        if (!this.providers.has(key)) {
          const id = this.ids.idFor(key, base.className);
          const source = bag.source(node);
          this.httpOnly.set(id, 'it reads an HTTP request');
          this.providers.set(key, { id, name: base.className, source, deps: [], fields: [], methods: base.methods(id, new Set()).map((method) => ({ ...method, source })) });
        }
        return { kind: 'class', class: this.providers.get(key).id };
      }
    }
    if (!ts.isIdentifier(reference)) return fail(node, `this ${kind} is not supported yet`);
    // A guard class of a package used as it is (`@UseGuards(ThrottlerGuard)`): Nest creates
    // it with its dependencies, which the package's reader names.
    const classBase = readPackageBase(this.project, bag, reference);
    if (classBase === null) return null;
    if (classBase) {
      if (!['guard', 'filter'].includes(classBase.kind) || classBase.kind !== kind) return fail(node, `\`${classBase.text}\` is not ${kind === 'interceptor' ? 'an' : 'a'} ${kind}`);
      if (kind === 'filter' && args.length > 0) return fail(args[0], `constructor arguments of \`${classBase.text}\` are not supported yet`);
      if (kind === 'guard' && (isNew || instanceOnly)) return fail(node, `\`${classBase.text}\` is supported by class only (\`@UseGuards(${classBase.text})\` or \`{ provide: APP_GUARD, useClass: ${classBase.text} }\`): Nest creates it with its dependencies`);
      const key = `${classBase.specifier}:${classBase.key}`;
      if (!this.providers.has(key)) {
        const id = this.ids.idFor(key, classBase.className);
        const source = bag.source(node);
        const methods = classBase.methods(id, new Set()).map((method) => ({ ...method, source }));
        if (classBase.aroundMessages) this.skippable.set(id, classBase.aroundMessages);
        this.providers.set(key, { id, name: classBase.className, source, deps: classBase.deps?.(source) ?? [], fields: [], methods, ...(kind === 'filter' ? { catches: [] } : {}) });
      }
      return { kind: isNew ? 'instance' : 'class', class: this.providers.get(key).id };
    }
    if (instanceOnly && !isNew) return fail(node, `a global ${kind} must be an instance (\`new ${reference.text}()\`)`);
    const nest = packageExport(checker, reference, ['@nestjs/common']);
    if (nest) {
      if (kind === 'pipe' && PIPES.has(nest.name)) {
        if (args.length === 0) return { kind: 'parsePipe', pipe: nest.name };
        const options = this.parsePipeOptions(nest.name, args, fail);
        if (options && nest.name === 'ParseUUIDPipe' && this.uuidVersionRefused(options, reference, args[0])) return null;
        return options && { kind: 'parsePipe', pipe: nest.name, options };
      }
      if (kind === 'pipe' && nest.name === 'ValidationPipe') {
        if (!this.nestRunsSupported(VALIDATION_PIPE, reference, node)) return null;
        const options = this.validationOptions(args, fail, reference);
        return options && { kind: 'validationPipe', options };
      }
      if (kind === 'pipe' && nest.name === 'StandardSchemaValidationPipe') {
        const options = this.standardSchemaPipeOptions(args, reference);
        return options && { kind: 'standardSchemaPipe', options };
      }
      if (kind === 'interceptor' && nest.name === 'StandardSchemaSerializerInterceptor') {
        // `new StandardSchemaSerializerInterceptor(app.get(Reflector), { schema })`, or the
        // class, which Nest creates with the Reflector and no default options.
        if (args.length > 2) return fail(args[2], '`StandardSchemaSerializerInterceptor` takes a reflector and options');
        if (args.length >= 1 && !this.isReflectorLookup(args[0])) {
          return fail(args[0], '`new StandardSchemaSerializerInterceptor()` takes `app.get(Reflector)` here');
        }
        let schema = null;
        if (args.length === 2) {
          const options = unwrapExpression(args[1]);
          const only = ts.isObjectLiteralExpression(options) && options.properties.length === 1 ? options.properties[0] : null;
          const named = only && (ts.isPropertyAssignment(only) || ts.isShorthandPropertyAssignment(only)) && ts.isIdentifier(only.name) && only.name.text === 'schema' ? only : null;
          if (!named) return fail(args[1], 'the options of `StandardSchemaSerializerInterceptor` must be `{ schema }` here (`validateOptions` is not supported yet)');
          schema = readSchema(this.project, bag, ts.isShorthandPropertyAssignment(named) ? named.name : named.initializer, { code });
          if (schema === null) return null;
        }
        return { kind: 'standardSchemaSerializer', schema };
      }
      if (kind === 'interceptor' && nest.name === 'ClassSerializerInterceptor') {
        // `new ClassSerializerInterceptor(app.get(Reflector))`: the reflector only reads
        // `@SerializeOptions()`, which is not supported; default options only.
        if (args.length > 1) return fail(args[1], 'options of `ClassSerializerInterceptor` are not supported yet');
        if (args.length === 1 && !this.isReflectorLookup(args[0])) {
          return fail(args[0], '`new ClassSerializerInterceptor()` takes `app.get(Reflector)` here');
        }
        if (!this.nestRunsSupported(CLASS_SERIALIZER, reference, node)) return null;
        return { kind: 'classSerializer' };
      }
      return fail(node, `\`${nest.name}\` is not supported yet`);
    }
    const exported = readPackageEnhancer(checker, bag, node, reference, kind, { isNew, instanceOnly });
    if (exported !== undefined) return exported;
    const declaration = classDeclarationOf(checker, reference);
    const article = kind === 'interceptor' ? 'an' : 'a';
    if (!declaration || isFromPackage(declaration)) {
      return fail(node, `${article} ${kind} must be a class of this application${kind === 'pipe' ? " or one of Nest's pipes" : ''}`);
    }
    if (args.length > 0) return fail(args[0], `constructor arguments of a ${kind} are not supported yet`);
    if (kind === 'filter' && !(ts.getDecorators(declaration) ?? []).some((d) => describeDecorator(checker, d).nest?.name === 'Catch')) return fail(node, `\`${declaration.name?.text ?? 'the class'}\` has no \`@Catch()\` decorator: Nest calls it for every exception, which must be written as \`@Catch()\` here`);
    this.provider(declaration, reference);
    const ir = this.providers.get(declaration);
    if (!ir) return null;
    if (isNew && ir.deps.length > 0) return fail(node, `\`new ${reference.text}()\` of a class with constructor parameters is not supported`);
    const methodName = ENHANCER_METHODS[kind];
    const method = ir.methods.find((m) => m.name === methodName);
    if (!method) {
      // A method that did not translate has its own diagnostic already.
      const declared = declaration.members.some((m) => ts.isMethodDeclaration(m) && ts.isIdentifier(m.name) && m.name.text === methodName);
      return declared ? null : fail(node, `\`${ir.name}\` has no \`${methodName}()\` method to use as ${article} ${kind}`);
    }
    const kinds = method.paramKinds ?? method.params.map(() => 'value');
    const expected = { guard: ['context'], interceptor: ['context', 'callHandler'], pipe: ['value', 'value'], filter: ['value', 'context'] }[kind];
    if (kinds.length > expected.length || kinds.some((k, i) => k !== expected[i])) {
      const types = { guard: '`(context: ExecutionContext)`', interceptor: '`(context: ExecutionContext, next: CallHandler)`', pipe: '`(value, metadata: ArgumentMetadata)`', filter: '`(exception, host: ArgumentsHost)`' }[kind];
      return fail(node, `\`${ir.name}.${methodName}()\` must take ${types} here`);
    }
    return { kind: isNew ? 'instance' : 'class', class: ir.id };
  }

  /**
   * The version policy for what a Nest class (`ValidationPipe`) loads from its package
   * (`spec`, ../versions.mjs): false after reporting it at `node`.
   */
  nestRunsSupported(spec, reference, node) {
    const declaration = resolveSymbol(this.checker, reference).declarations[0];
    const problem = checkVersions(spec, packageDirOf(declaration.getSourceFile().fileName, spec.specifier));
    if (problem) this.bag.at(node, Code.PACKAGE, problem, { help: NEST_HELP });
    return !problem;
  }

  /**
   * `new StandardSchemaValidationPipe({ ... })` (or the class: the defaults): IR
   * `StandardSchemaPipeOptions`, or null after a diagnostic. `maxErrorMessagesLength` is
   * resolved as Nest does (1,000,000 when not given, `null` for `Infinity`); below
   * @nestjs/common 12.5.0 the option does not exist and the runtime cuts nothing.
   */
  standardSchemaPipeOptions(args, reference) {
    const { bag } = this;
    const fail = (node, message) => {
      bag.at(node, Code.DECORATOR, message, { help: SCHEMA_HELP });
      return null;
    };
    const options = { maxErrorMessagesLength: 1_000_000 };
    if (args.length > 1) return fail(args[1], '`StandardSchemaValidationPipe` takes one options object');
    if (args.length === 0) return options;
    const literal = unwrapExpression(args[0]);
    if (!ts.isObjectLiteralExpression(literal)) return fail(args[0], 'the options of `StandardSchemaValidationPipe` must be an object literal here');
    for (const property of literal.properties) {
      const name = property.name && ts.isIdentifier(property.name) ? property.name.text : null;
      if (!ts.isPropertyAssignment(property) || !name) return fail(property, 'the options of `StandardSchemaValidationPipe` must be `name: literal` properties here');
      const value = unwrapExpression(property.initializer);
      if (name === 'transform' || name === 'validateCustomDecorators') {
        if (value.kind !== ts.SyntaxKind.TrueKeyword && value.kind !== ts.SyntaxKind.FalseKeyword) return fail(value, `\`${name}\` must be \`true\` or \`false\` here`);
        options[name] = value.kind === ts.SyntaxKind.TrueKeyword;
      } else if (name === 'errorHttpStatusCode') {
        const status = constantStatus(this.checker, value);
        if (status === null || !HTTP_ERROR_BY_CODE.has(status)) return fail(value, '`errorHttpStatusCode` must be a status of `HttpErrorByCode` (a number or an `HttpStatus` member) here');
        options.errorHttpStatusCode = status;
      } else if (name === 'maxErrorMessagesLength') {
        const infinity = ts.isIdentifier(value) && value.text === 'Infinity' && !resolveSymbol(this.checker, value)?.declarations?.some((d) => !d.getSourceFile().isDeclarationFile);
        const number = infinity ? Infinity : numberLiteral(value);
        if (number === null || Number.isNaN(number) || number === -Infinity) return fail(value, '`maxErrorMessagesLength` must be a number literal or `Infinity` here');
        options.maxErrorMessagesLength = number === Infinity ? null : number;
      } else {
        return fail(property, `the option \`${name}\` of \`StandardSchemaValidationPipe\` is not supported yet (supported: transform, validateCustomDecorators, errorHttpStatusCode, maxErrorMessagesLength)`);
      }
    }
    return options;
  }

  /** `x.get(Reflector)` with `Reflector` of `@nestjs/core`. */
  isReflectorLookup(node) {
    const call = unwrapExpression(node);
    if (!ts.isCallExpression(call) || call.arguments.length !== 1) return false;
    const callee = unwrapExpression(call.expression);
    if (!ts.isPropertyAccessExpression(callee) || callee.name.text !== 'get') return false;
    return packageExport(this.checker, unwrapExpression(call.arguments[0]), ['@nestjs/core'])?.name === 'Reflector';
  }

  /**
   * `ParseUUIDPipe`'s `version` 1, 2, 6, 8 or `'all'` below @nestjs/common 12.1.2
   * (`FIXED_IN.uuidVersions`, reachable only through a cast: the older .d.ts types it as
   * `'3' | '4' | '5' | '7'`): reported at the option, naming both releases.
   */
  uuidVersionRefused(options, reference, object) {
    if (!['1', '2', '6', '8', 'all'].includes(options.version)) return false;
    const fix = FIXED_IN.uuidVersions;
    const declaration = resolveSymbol(this.checker, reference).declarations[0];
    const older = installedBefore(packageDirOf(declaration.getSourceFile().fileName, fix.specifier), fix.version);
    if (!older) return false;
    const property = unwrapExpression(object).properties.find((p) => ts.isPropertyAssignment(p) && ts.isIdentifier(p.name) && p.name.text === 'version');
    const why =
      options.version === 'all'
        ? 'rejects a value with `Validation failed (uuid v all is expected)`'
        : `has no pattern for it, so every value fails with \`Validation failed (uuid v ${options.version} is expected)\``;
    this.bag.at(property ?? object, Code.PACKAGE, `\`ParseUUIDPipe\` \`version: '${options.version}'\` of ${fix.specifier} ${older}, before ${fix.version}, ${why}, which nest-ultrafast does not reproduce: update ${fix.specifier} to ${fix.version} or later`, { help: NEST_HELP });
    return true;
  }

  /**
   * `new ParseIntPipe({ errorHttpStatusCode: HttpStatus.NOT_ACCEPTABLE, optional: true })`,
   * `new ParseUUIDPipe({ version: '4' })`: literal options, null after a diagnostic.
   */
  parsePipeOptions(pipe, args, fail) {
    const [object, ...rest] = args.map(unwrapExpression);
    if (rest.length > 0 || !ts.isObjectLiteralExpression(object)) return fail(args[0], `\`${pipe}\` options must be one object literal`);
    const supported = pipe === 'ParseUUIDPipe' ? 'errorHttpStatusCode, optional, version' : 'errorHttpStatusCode, optional';
    const options = {};
    for (const property of object.properties) {
      const name = ts.isPropertyAssignment(property) && ts.isIdentifier(property.name) ? property.name.text : null;
      const value = name && unwrapExpression(property.initializer);
      if (name === 'errorHttpStatusCode') {
        const status = constantStatus(this.checker, value);
        if (!HTTP_ERROR_BY_CODE.has(status)) {
          return fail(property.initializer, '`errorHttpStatusCode` must be a status of Nest\'s `HttpErrorByCode` here (a number or an `HttpStatus` member)');
        }
        options.errorHttpStatusCode = status;
      } else if (name === 'optional') {
        if (value.kind !== ts.SyntaxKind.TrueKeyword && value.kind !== ts.SyntaxKind.FalseKeyword) {
          return fail(property.initializer, '`optional` must be `true` or `false` here');
        }
        options.optional = value.kind === ts.SyntaxKind.TrueKeyword;
      } else if (name === 'version' && pipe === 'ParseUUIDPipe') {
        const version = ts.isNumericLiteral(value) ? String(Number(value.text)) : stringLiteral(value);
        if (!UUID_VERSIONS.has(version)) return fail(property.initializer, '`version` must be `\'1\'` to `\'8\'` (or the number) or `\'all\'` here');
        options.version = version;
      } else if (name === 'exceptionFactory') {
        return fail(property, `\`exceptionFactory\` of \`${pipe}\` is not supported yet (supported: ${supported})`);
      } else {
        return fail(property, `this \`${pipe}\` option is not supported yet (supported: ${supported})`);
      }
    }
    return options;
  }

  /**
   * The factory of a decorator made with `createParamDecorator()` (`call`), read for
   * one `data`: the IR, or null after a diagnostic (reported once per factory and data).
   */
  paramFactory({ declaration, call }, data) {
    if (!this.paramFactories.has(call)) this.paramFactories.set(call, new Map());
    const byData = this.paramFactories.get(call);
    if (byData.has(data)) return byData.get(data);
    byData.set(data, null);
    const { bag } = this;
    const [fn, enhancers, ...rest] = call.arguments;
    let ir = null;
    if (!fn) {
      bag.at(call, Code.HANDLER_PARAMETERS, '`createParamDecorator()` needs a factory', { help: CUSTOM_PARAM_HELP });
    } else if (enhancers || rest.length > 0) {
      bag.at(enhancers ?? rest[0], Code.HANDLER_PARAMETERS, 'the enhancers of `createParamDecorator()` are not supported yet', { help: CUSTOM_PARAM_HELP });
    } else {
      const factory = compileParamFactory(this.project, unwrapExpression(fn), data, bag);
      if (factory) ir = { name: declaration.name.getText(), source: bag.source(fn), ...factory };
    }
    byData.set(data, ir);
    return ir;
  }

  /** `new ValidationPipe({ whitelist: true, ... })`: boolean literal options. */
  validationOptions(args, fail, reference) {
    if (args.length === 0) return {};
    const [object, ...rest] = args.map(unwrapExpression);
    if (rest.length > 0 || !ts.isObjectLiteralExpression(object)) return fail(args[0], '`ValidationPipe` options must be one object literal');
    const options = {};
    for (const property of object.properties) {
      const name = ts.isPropertyAssignment(property) && ts.isIdentifier(property.name) ? property.name.text : null;
      if (name === 'exceptionFactory') {
        // Before, the errors hold the whole object (`target`).
        const older = installedBefore(packageDirOf(resolveSymbol(this.checker, reference).declarations[0].getSourceFile().fileName, VALIDATION_PIPE.specifier), '12.2.0');
        if (older) return fail(property, `\`exceptionFactory\` of \`ValidationPipe\` is supported from ${VALIDATION_PIPE.specifier} 12.2.0 (installed: ${older})`);
        const factory = compileExceptionFactory(this.project, property.initializer, this.bag);
        if (!factory) return null;
        options.exceptionFactory = factory;
        continue;
      }
      if (!name || !VALIDATION_OPTIONS.has(name)) {
        return fail(property, `this \`ValidationPipe\` option is not supported yet (supported: ${[...VALIDATION_OPTIONS, 'exceptionFactory'].join(', ')})`);
      }
      const value = unwrapExpression(property.initializer);
      if (value.kind !== ts.SyntaxKind.TrueKeyword && value.kind !== ts.SyntaxKind.FalseKeyword) {
        return fail(property.initializer, `\`${name}\` must be \`true\` or \`false\` here`);
      }
      options[name] = value.kind === ts.SyntaxKind.TrueKeyword;
    }
    return options;
  }

  /**
   * `{ provide: APP_GUARD, useClass: RolesGuard }`: the IR, null after a diagnostic,
   * false for any other object.
   */
  appEnhancer(element) {
    const property = (name) =>
      element.properties.find((p) => ts.isPropertyAssignment(p) && ts.isIdentifier(p.name) && p.name.text === name);
    const provide = property('provide');
    const token = provide && packageExport(this.checker, unwrapExpression(provide.initializer), ['@nestjs/core']);
    const kind = token && APP_TOKENS[token.name];
    if (!kind) return false;
    const useClass = property('useClass');
    const useValue = property('useValue');
    const others = element.properties.filter((p) => p !== provide && p !== useClass && p !== useValue);
    if (others.length > 0 || Boolean(useClass) === Boolean(useValue)) {
      this.bag.at(element, Code.MODULE_METADATA, `\`${token.name}\` providers are supported with one \`useClass\` or \`useValue: new X()\` yet`, { help: ENHANCER_HELP });
      return null;
    }
    const value = unwrapExpression((useClass ?? useValue).initializer);
    if (useClass ? ts.isNewExpression(value) : !ts.isNewExpression(value)) {
      this.bag.at(value, Code.MODULE_METADATA, useClass ? '`useClass` takes a class' : '`useValue` takes `new X()` here', { help: ENHANCER_HELP });
      return null;
    }
    const enhancer = this.enhancer(kind, value, Code.MODULE_METADATA);
    if (!enhancer || !this.enhancerFits(enhancer, value, false)) return null;
    this.globalEnhancers.push({ enhancer, node: value });
    return { kind, enhancer, source: this.bag.source(element) };
  }

  /**
   * The metatype of a handler parameter that `pipes` (its own and the handler's) and the
   * global pipes run on (null: none do). `custom`: Nest names it so, and a `ValidationPipe` lets it pass
   * without `validateCustomDecorators`. `primitive`: its value is a string, or missing.
   */
  pipedMetatype(host, parameter, pipes, { custom = false, primitive = false } = {}) {
    const { declaration, owns, ...metatype } = this.metatype(host, parameter);
    if (owns && pipes) this.typedParams.push({ node: parameter.type, owns, name: metatype.name, pipes, custom });
    else if (pipes && (declaration || (metatype.kind === 'global' && !primitive))) {
      this.typedParams.push({ node: parameter.type ?? parameter, declaration, name: metatype.name, pipes, custom });
    }
    return metatype;
  }

  /** `design:paramtypes` of a handler parameter, with the DTO class it names. */
  metatype(host, parameter) {
    const type = designType(this.project, parameter.type, host);
    if (type === 'undefined') return { kind: 'undefined' };
    if (typeof type === 'string') return { kind: 'global', name: type };
    if (ownsValue(type)) return { kind: 'global', name: OWN_VALUE, owns: type.owns };
    const target = type.declarations?.find(ts.isClassDeclaration);
    if (!target || isFromPackage(target)) return { kind: 'global', name: type.name };
    if (this.loads.valueAt(host, target) !== 'class') return { kind: 'undefined' };
    return { kind: 'class', id: this.dto(target).ir.id, declaration: target };
  }

  /** A class used as a parameter type: its class-validator rules, or why it has none. */
  dto(declaration) {
    if (this.dtos.has(declaration)) return this.dtos.get(declaration);
    const { checker } = this;
    let problem = null;
    const flag = (node, message) => {
      problem ??= { node, message };
    };
    const properties = [];
    if (declaration.heritageClauses?.length) flag(declaration.heritageClauses[0], 'class inheritance');
    // A package's decorator that only records metadata (`@ApiProperty()`) changes nothing
    // here: it is checked where it is (packages/index.mjs `checkInertDecorators`).
    const recorded = (node) => (ts.getDecorators(node) ?? []).filter((d) => !isInertPackageDecorator(checker, describeDecorator(checker, d)));
    if (recorded(declaration).length) flag(recorded(declaration)[0], 'class decorators');
    for (const member of declaration.members) {
      if (ts.isSemicolonClassElement(member)) continue;
      if (!ts.isPropertyDeclaration(member) || !ts.isIdentifier(member.name) || !parameterName(member.name)) {
        flag(member, 'members other than plain fields');
        continue;
      }
      if (member.initializer) flag(member.initializer, 'field initializers');
      if ((ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword)) flag(member, 'static fields');
      const rules = [];
      for (const decorator of recorded(member)) {
        const rule = this.validationRule(describeDecorator(checker, decorator));
        if (rule.problem) flag(decorator, rule.problem);
        else rules.push(rule);
      }
      // Decorators apply bottom up, and class-validator keeps that order. Every field is
      // listed: `plainToInstance()` creates the instance with `new`, which defines the
      // fields (without rules too) when the class defines them (`defineFields`).
      const declared = !(ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.DeclareKeyword);
      if (rules.length > 0 || declared) properties.push({ name: member.name.text, rules: rules.reverse() });
    }
    const printed = classText(checker, declaration);
    const dto = {
      ir: { id: this.ids.idOf(declaration), name: declaration.name?.text ?? 'Anonymous', ...(printed === null ? {} : { printed }), source: this.bag.source(declaration.name ?? declaration), defineFields: definesFields(this.project.program), properties },
      problem,
    };
    this.dtos.set(declaration, dto);
    return dto;
  }

  /** A class-validator decorator as a rule, or `{ problem }`. */
  validationRule(decorator) {
    const exported = packageExport(this.checker, decorator.callee, ['class-validator']);
    if (!exported || !VALIDATORS.has(exported.name)) return { problem: `\`@${decorator.text}\`` };
    const args = decorator.args;
    if (!args) return { problem: `\`@${decorator.text}\` without a call` };
    const numbers = args.map(numberLiteral);
    const name = exported.name;
    const kind = name[0].toLowerCase() + name.slice(1);
    if (['IsString', 'IsInt', 'IsBoolean', 'IsNotEmpty', 'IsOptional'].includes(name)) {
      return args.length === 0 ? { kind } : { problem: `options of \`@${name}()\`` };
    }
    if (name === 'IsNumber') {
      const empty = args.length === 0 || (args.length === 1 && ts.isObjectLiteralExpression(unwrapExpression(args[0])) && unwrapExpression(args[0]).properties.length === 0);
      return empty ? { kind } : { problem: `options of \`@${name}()\`` };
    }
    if (name === 'Min' || name === 'Max') {
      return args.length === 1 && numbers[0] !== null ? { kind, value: numbers[0] } : { problem: `\`@${name}()\` without one number literal` };
    }
    // Length(min, max?)
    if (args.length < 1 || args.length > 2 || numbers.some((n) => n === null)) return { problem: '`@Length()` without number literals' };
    return { kind: 'length', min: numbers[0], max: numbers[1] ?? null };
  }

  /**
   * A parameter typed with a class that `ValidationPipe` would validate must be a DTO
   * nest-ultrafast can read; reported once all pipes are known.
   */
  checkValidatedTypes(globals, modules) {
    // A `ValidationPipe` validates a custom decorator's value only with `validateCustomDecorators`.
    const validating = (list, custom) => list.filter((e) => e.kind === 'validationPipe' && (!custom || e.options.validateCustomDecorators));
    const globalPipes = [
      ...globals.filter((g) => g.kind === 'pipe').map((g) => g.enhancer),
      ...modules.flatMap((m) => m.enhancers.filter((e) => e.kind === 'pipe').map((e) => e.enhancer)),
    ];
    const reported = new Set();
    for (const { node, declaration, owns, name, pipes, custom } of this.typedParams) {
      const validated = validating([...globalPipes, ...pipes], custom);
      if (owns) {
        // A pipe of the application may look at it; a `ValidationPipe` lets a primitive pass.
        const reads = [...globalPipes, ...pipes].some((pipe) => this.readsMetadata(pipe));
        if (reads || validated.some(({ options }) => options.forbidUnknownValues)) {
          this.bag.at(node, Code.HANDLER_PARAMETERS, `with the ${compiled(this.project.program).builder} builder the \`metatype\` of this parameter is \`${owns.name}\` itself, a value that is no class, which is not reproduced for this pipe`, { help: 'write the type the pipe is to see (`string`, `number`), or build with the tsc builder' });
        }
        continue;
      }
      if (!declaration) {
        // The pipe gives back the instance that class-transformer made, or a copy of it.
        const given = validated.some(({ options }) => options.transform || PLAIN_OPTIONS.some((option) => options[option] !== undefined));
        if (validated.length > 0 && !VALIDATED_GLOBALS.has(name) && (given || !CONSTRUCTIBLE_GLOBALS.has(name))) {
          this.bag.at(node, Code.HANDLER_PARAMETERS, `\`ValidationPipe\` cannot validate \`${name}\` yet: it makes a \`new ${name}()\` for the value, which is not reproduced`, { help: 'give the parameter a DTO class, or an interface, which is not validated' });
        }
        continue;
      }
      const { problem, ir } = this.dtos.get(declaration);
      if (problem && validated.length > 0 && !reported.has(declaration)) {
        reported.add(declaration);
        this.bag.at(problem.node, Code.HANDLER_PARAMETERS, `\`ValidationPipe\` cannot validate \`${ir.name}\` yet: it has ${problem.message}`, { help: DTO_HELP });
      }
    }
  }

  /** Whether a pipe is the application's, with a `transform()` that takes the metadata. */
  readsMetadata(pipe) {
    if (pipe.kind !== 'class' && pipe.kind !== 'instance') return false;
    const [declaration] = [...this.providers].find(([, provider]) => provider?.id === pipe.class) ?? [];
    if (!declaration?.members) return true;
    const transform = this.checker.getTypeAtLocation(declaration).getProperty('transform')?.valueDeclaration;
    const parameters = transform?.parameters;
    return !parameters || parameters.length > 1 || parameters.some((p) => p.dotDotDotToken) || /\barguments\b/.test(transform.getText());
  }

  /**
   * A constructor parameter or an `@Inject()` property: its name, its token (what
   * `@Inject()` names, else what TypeScript writes into `design:paramtypes` for its
   * type), `@Optional()`, and how the code uses it (`usage`).
   */
  dependency(host, node) {
    const { bag } = this;
    const property = ts.isPropertyDeclaration(node);
    const fail = (at, message) => {
      bag.at(at, Code.CLASS_MEMBER, message, { help: DI_HELP });
      return null;
    };
    let injected = null;
    let optional = false;
    let inject = null;
    let logger = false;
    for (const decorator of (ts.getDecorators(node) ?? []).map((d) => describeDecorator(this.checker, d))) {
      const name = decorator.nest?.name;
      // A package's decorator that names a token (`@InjectDataSource()`).
      const packaged = name ? undefined : readPackageInjector(this.project, bag, decorator);
      if (packaged === null) return null;
      if (packaged) {
        inject = decorator;
        injected = packaged;
        continue;
      }
      if (name !== 'Inject' && name !== 'Optional') {
        if (websocketsDecorator(this.checker, decorator) === 'WebSocketServer') return fail(decorator.node, '`@WebSocketServer()` in a class without `@WebSocketGateway()` is not supported: Nest leaves the property `null` or `undefined` there; inject the gateway and read its server');
        return fail(decorator.node, `\`@${decorator.text}\` on ${property ? 'properties' : 'constructor parameters'} is not supported yet`);
      }
      if (decorator.args === null) return fail(decorator.node, `\`@${name}\` must be called: \`@${name}()\``);
      if (name === 'Optional') {
        if (decorator.args.length > 0) return fail(decorator.args[0], '`@Optional()` takes no arguments');
        optional = true;
        continue;
      }
      if (decorator.args.length > 1) return fail(decorator.args[1], '`@Inject()` takes one token');
      inject = decorator;
      if (decorator.args.length === 1) {
        injected = this.tokenOf(host, decorator.args[0]);
        if (!injected) return null;
      }
    }
    const what = property ? 'injected properties' : 'constructor parameters';
    if (!ts.isIdentifier(node.name) || node.dotDotDotToken || !parameterName(node.name)) {
      return fail(node.name, `${what} must be plain ASCII names here`);
    }
    if (node.initializer) return fail(node.initializer, `default values of ${what} are not supported yet`);
    if (property) {
      if (!inject) return fail(node, '`@Optional()` on a property needs `@Inject()`');
      const modifiers = ts.getModifiers(node) ?? [];
      if (modifiers.some((m) => m.kind === ts.SyntaxKind.StaticKeyword)) return fail(node, 'static injected properties are not supported');
    }
    let token;
    let target = null;
    if (!injected && !compiled(this.project.program).metadata) {
      return fail(node, `\`emitDecoratorMetadata\` is off, so Nest does not see the type of \`${node.name.text}\` and does not inject it: turn it on in tsconfig.json, or name the token (\`@Inject(TOKEN)\`)`);
    }
    if (injected) {
      token = injected;
    } else if (property) {
      // `@Inject()` on a property: its `design:type`.
      const found = this.token(host, node);
      if (!found) return null;
      ({ ir: token, target = null } = found);
    } else {
      const found = this.token(host, node);
      if (!found) return null;
      ({ ir: token, target = null } = found);
      if (found.logger) logger = true;
    }
    // An injected `Logger` is a value nothing reads: its lines are compiled where written.
    const usage = logger ? { kind: 'value' } : token.kind === 'builtin' ? { kind: 'object', class: null } : this.usage(node);
    const kind = property ? 'property' : isParameterProperty(node) ? 'parameterProperty' : 'parameter';
    // A package's injectable (`EventEmitter2`): which of its methods the code may call.
    const packageType = usage.kind === 'object' && node.type && ts.isTypeReferenceNode(node.type) ? packageTypeMethods(this.checker, node.type.typeName) : undefined;
    return {
      target: usage.declaration ?? target,
      usage: usage.kind,
      logger,
      packageType,
      ir: {
        name: node.name.text,
        token,
        optional,
        kind,
        usage: usage.kind === 'object' ? { kind: 'object', class: usage.class } : { kind: 'value' },
        source: bag.source(node),
      },
    };
  }

  /** A dependency the class's code reaches as `this.name`. */
  ownDependency(owner, dep) {
    // An injected `Logger` of @nestjs/common: its lines are written as a field's
    // `new Logger()` writes them (no context).
    if (dep.logger) owner.loggers.set(dep.ir.name, { context: { kind: 'undefined' }, timestamp: false });
    else if (dep.usage === 'value') owner.fields.add(dep.ir.name);
    else owner.deps.set(dep.ir.name, dep.target);
    if (dep.packageType) owner.packageTypes.set(dep.ir.name, dep.packageType);
  }

  /**
   * How the class uses a dependency, from its declared type: an instance of a class of
   * the application or another object with methods (`object`: its methods are
   * called), or a plain value (`value`: read and written like a field).
   */
  usage(node) {
    const { checker } = this;
    const typeNode = node.type;
    if (!typeNode) return { kind: 'value' };
    if (ts.isTypeReferenceNode(typeNode)) {
      const local = checker.getSymbolAtLocation(typeNode.typeName);
      const typeOnly = local?.declarations?.some(
        (d) => (ts.isImportSpecifier(d) && (d.isTypeOnly || d.parent.parent.isTypeOnly)) || (ts.isImportClause(d) && d.isTypeOnly),
      );
      const declaration = resolveSymbol(checker, typeNode.typeName)?.declarations?.find(ts.isClassDeclaration);
      if (declaration && !typeOnly && !isFromPackage(declaration) && !this.decorators(declaration).some((d) => d.nest?.name === 'Module')) {
        return { kind: 'object', class: this.ids.idOf(declaration), declaration };
      }
    }
    const type = checker.getTypeFromTypeNode(typeNode);
    const parts = type.isUnion() ? type.types : [type];
    const hasMethods = (t) =>
      !(t.flags & (ts.TypeFlags.Primitive | ts.TypeFlags.Any | ts.TypeFlags.Unknown | ts.TypeFlags.Never)) &&
      !checker.isArrayType(t) &&
      !checker.isTupleType(t) &&
      t.getProperties().some((p) => checker.getTypeOfSymbol(p).getCallSignatures().length > 0);
    return parts.some(hasMethods) ? { kind: 'object', class: null } : { kind: 'value' };
  }

  /** `design:paramtypes` for a parameter's type annotation, as TypeScript serializes it. */
  token(host, parameter) {
    const typeNode = parameter.type;
    if (!typeNode) return { ir: { kind: 'global', name: 'Object' } };
    if (ts.isTypeReferenceNode(typeNode)) {
      const local = this.checker.getSymbolAtLocation(typeNode.typeName);
      // `import type { X }`: there is no value at run time, so TypeScript writes `Object`.
      const typeOnly = local?.declarations?.some(
        (d) => (ts.isImportSpecifier(d) && (d.isTypeOnly || d.parent.parent.isTypeOnly)) || (ts.isImportClause(d) && d.isTypeOnly),
      );
      const symbol = resolveSymbol(this.checker, typeNode.typeName);
      const target = symbol?.declarations?.find(ts.isClassDeclaration);
      if (target && !typeOnly) {
        if (isFromPackage(target)) {
          if (this.project.program.isSourceFileDefaultLibrary(target.getSourceFile())) return { ir: { kind: 'global', name: symbol.name } };
          // `logger: Logger` of @nestjs/common: a provider the module lists (`providers: [Logger]`).
          if (nestLoggerClass(this.checker, typeNode.typeName)) return { logger: true, ir: { kind: 'class', id: this.ids.idOf(target), name: target.name.text } };
          const exported = readPackageToken(this.checker, this.bag, typeNode.typeName);
          if (exported === null) return null;
          if (exported) return { ir: exported };
          // Nest's global core module provides `Reflector` to every module.
          if (symbol.name === 'Reflector' && packageExport(this.checker, typeNode.typeName, ['@nestjs/core'])) {
            return { target, ir: { kind: 'builtin', name: 'Reflector' } };
          }
          this.bag.at(typeNode, Code.CLASS_MEMBER, `injecting \`${symbol.name}\` from a package is not supported yet`, { help: DI_HELP });
          return null;
        }
        if (this.decorators(target).some((d) => d.nest?.name === 'Module')) {
          this.bag.at(typeNode, Code.CLASS_MEMBER, 'injecting a module class is not supported yet', { help: DI_HELP });
          return null;
        }
        const value = this.loads.valueAt(host, target);
        if (value === 'ReferenceError') {
          this.referenceError(typeNode.typeName);
          return null;
        }
        if (value === 'undefined') return { ir: { kind: 'undefined' } };
        return { target, ir: { kind: 'class', id: this.ids.idOf(target), name: target.name.text } };
      }
      if (symbol && !typeOnly && symbol.flags & ts.SymbolFlags.Value && this.project.program.isSourceFileDefaultLibrary(symbol.declarations[0].getSourceFile())) {
        // A global class such as `Date` or `Map`.
        return { ir: { kind: 'global', name: symbol.name } };
      }
      if (symbol && !typeOnly && symbol.flags & ts.SymbolFlags.Value) {
        // A package's value that is also a type (`EventEmitter2`): TypeScript writes
        // the value into `design:paramtypes`.
        const exported = readPackageToken(this.checker, this.bag, typeNode.typeName);
        if (exported === null) return null;
        if (exported) return { ir: exported };
      }
    }
    return { ir: serializeType(this.checker, typeNode) };
  }
}

/**
 * Whether `declaration` (a module class or an export of a registered package) comes from
 * a release before the one its package module reads from (`refusedBefore`, a
 * versions.mjs `FIXED_IN` entry of that package with `why`): then the form `what` at
 * `node` is reported naming both releases (`<package> <installed>, before <fix>,`, the
 * text scripts/ci/drift.mjs leaves the floors' apps out by), before the version range
 * would refuse the release without them.
 */
function refusedRelease(bag, node, declaration, what) {
  const found = packageOf(declaration);
  const fixed = found?.pkg.refusedBefore;
  const older = fixed ? installedBefore(found.dir, fixed.version) : null;
  if (!older) return false;
  bag.at(node, Code.PACKAGE, `${what} of ${fixed.specifier} ${older}, before ${fixed.version}, ${fixed.why}, which nest-ultrafast does not reproduce: update ${fixed.specifier} to ${fixed.version} or later`, { help: found.pkg.help });
  return true;
}

/**
 * R7 below @nestjs/common 12.1.1 (`FIXED_IN.loggerInstances`): each `Logger` keeps the
 * levels its own `ConsoleLogger` got at its first call, and the runtime reproduces that
 * per context and `timestamp` option (it has no `Logger` identity). Two instances with one
 * context and option can therefore not be told apart, which only shows once the
 * application sets log levels (`Logger.logLevels`, set by an array given to the `logger`
 * option, `useLogger()` or `Logger.overrideLogger()`; without one every `ConsoleLogger`
 * gets every level). Then every instance after the first of a context and option is
 * reported, naming both releases: a second `new Logger(...)`, a field of a class two
 * modules provide, a `Logger` a module provides (`providers: [Logger]`, no context), and a
 * `new Logger(...)` made anew on each call (in a method, a constructor or a callback).
 * One made in a top-level function (a declaration, or a `const` holding an arrow or a
 * function expression) counts once: the bootstrap and its helpers run once.
 * `useLogger(new Logger(...))` is not counted: the runtime keeps that one apart.
 */
function checkLoggerInstances({ program, checker }, bag) {
  const files = program.getSourceFiles().filter((file) => !file.isDeclarationFile && !file.fileName.split('\\').join('/').includes('/node_modules/'));
  const sites = [];
  const classUses = new Map();
  let levels = false;
  let commonDir = null;
  const isArray = (node) => {
    const type = checker.getTypeAtLocation(node);
    return checker.isArrayType(type) || checker.isTupleType(type);
  };
  const named = (node) => (ts.isPropertyAssignment(node) || ts.isShorthandPropertyAssignment(node)) && ts.isIdentifier(node.name) ? node.name.text : null;
  const countClass = (node) => {
    const declaration = node && ts.isIdentifier(unwrapExpression(node)) ? classDeclarationOf(checker, unwrapExpression(node)) : null;
    if (declaration) classUses.set(declaration, (classUses.get(declaration) ?? 0) + 1);
  };
  // How many times one evaluation of `node` can run: once at the top level of a file, in a
  // static field, in a top-level function; per instance in a field or the constructor;
  // else on each call.
  const runs = (node) => {
    for (let at = node.parent; at; at = at.parent) {
      if (ts.isSourceFile(at)) return { once: true };
      if (ts.isPropertyDeclaration(at) && at.initializer && node.pos >= at.initializer.pos && node.end <= at.initializer.end) {
        const owner = at.parent;
        const isStatic = ts.getModifiers(at)?.some((m) => m.kind === ts.SyntaxKind.StaticKeyword);
        return isStatic || !ts.isClassDeclaration(owner) ? { once: true } : { perInstanceOf: owner };
      }
      if (ts.isFunctionDeclaration(at) && ts.isSourceFile(at.parent)) return { once: true };
      // `const bootstrap = async () => { ... }` at the top level: a top-level function too.
      if ((ts.isArrowFunction(at) || ts.isFunctionExpression(at)) && ts.isVariableDeclaration(at.parent) && at.parent.initializer === at && ts.isSourceFile(at.parent.parent?.parent?.parent)) return { once: true };
      if (ts.isConstructorDeclaration(at) && ts.isClassDeclaration(at.parent)) return { perInstanceOf: at.parent };
      if (ts.isFunctionLike(at)) return { once: false };
    }
    return { once: true };
  };
  const contextOf = (created) => {
    const arg = created.arguments?.[0] && unwrapExpression(created.arguments[0]);
    if (!arg) return { key: 'none', text: '' };
    const literal = stringLiteral(arg);
    if (literal !== null && literal !== undefined) return { key: `string:${literal}`, text: arg.getText() };
    if (ts.isPropertyAccessExpression(arg) && arg.name.text === 'name') {
      const declaration = classDeclarationOf(checker, unwrapExpression(arg.expression));
      if (declaration?.name) return { key: `string:${declaration.name.text}`, text: arg.getText() };
    }
    if (ts.isIdentifier(arg)) {
      const declaration = resolveSymbol(checker, arg)?.declarations?.[0];
      const value = declaration && ts.isVariableDeclaration(declaration) && declaration.initializer ? stringLiteral(unwrapExpression(declaration.initializer)) : null;
      if (value !== null && value !== undefined) return { key: `string:${value}`, text: arg.getText() };
    }
    // Another context is refused where the logger is read: never the same as another.
    return { key: `site:${created.pos}:${created.getSourceFile().fileName}`, text: arg.getText() };
  };
  const timestampOf = (created) => {
    const options = created.arguments?.[1] && unwrapExpression(created.arguments[1]);
    const property = options && ts.isObjectLiteralExpression(options) ? options.properties.find((p) => named(p) === 'timestamp') : null;
    return Boolean(property && ts.isPropertyAssignment(property) && unwrapExpression(property.initializer).kind === ts.SyntaxKind.TrueKeyword);
  };
  const visit = (node) => {
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)) {
      const method = node.expression.name.text;
      if (['useLogger', 'overrideLogger'].includes(method) && node.arguments[0] && isArray(node.arguments[0])) levels = true;
      if (['create', 'createApplicationContext'].includes(method)) {
        for (const arg of node.arguments) {
          const object = unwrapExpression(arg);
          if (!ts.isObjectLiteralExpression(object)) continue;
          const logger = object.properties.find((p) => named(p) === 'logger');
          if (logger && ts.isPropertyAssignment(logger) && isArray(logger.initializer)) levels = true;
        }
      }
    }
    if (ts.isDecorator(node) && ts.isCallExpression(node.expression) && ts.isIdentifier(node.expression.expression) && node.expression.expression.text === 'Module') {
      const object = node.expression.arguments[0] && unwrapExpression(node.expression.arguments[0]);
      for (const property of object && ts.isObjectLiteralExpression(object) ? object.properties : []) {
        const key = named(property);
        if (!['providers', 'controllers'].includes(key) || !ts.isPropertyAssignment(property)) continue;
        const list = unwrapExpression(property.initializer);
        for (const element of ts.isArrayLiteralExpression(list) ? list.elements : []) {
          const entry = unwrapExpression(element);
          const logger = key === 'providers' ? nestLoggerClass(checker, entry) : null;
          if (logger) {
            commonDir ??= packageDirOf(logger.getSourceFile().fileName, '@nestjs/common');
            sites.push({ node: entry, what: '`Logger` provided by a module', key: 'none', timestamp: false, runs: { once: true } });
          } else if (ts.isObjectLiteralExpression(entry)) {
            const useClass = entry.properties.find((p) => named(p) === 'useClass');
            if (useClass && ts.isPropertyAssignment(useClass)) countClass(useClass.initializer);
          } else countClass(entry);
        }
      }
    }
    if (ts.isNewExpression(node) && nestLoggerClass(checker, node.expression)) {
      const parent = node.parent;
      const target = ts.isCallExpression(parent) && ts.isPropertyAccessExpression(parent.expression) && parent.expression.name.text === 'useLogger' && parent.arguments[0] === node;
      if (!target) {
        commonDir ??= packageDirOf(nestLoggerClass(checker, node.expression).getSourceFile().fileName, '@nestjs/common');
        const context = contextOf(node);
        sites.push({ node, what: `\`new Logger(${context.text})\``, key: context.key, timestamp: timestampOf(node), runs: runs(node) });
      }
    }
    ts.forEachChild(node, visit);
  };
  for (const file of files) visit(file);
  if (!levels || sites.length === 0) return;
  const fix = FIXED_IN.loggerInstances;
  const older = installedBefore(commonDir, fix.version);
  if (!older) return;
  const first = new Map();
  for (const site of sites) {
    const key = `${site.key}|${site.timestamp}`;
    const instances = site.runs.perInstanceOf ? Math.max(1, classUses.get(site.runs.perInstanceOf) ?? 0) : 1;
    let why = null;
    if (!site.runs.once && !site.runs.perInstanceOf) {
      why = 'is made anew on each call here, and each keeps the log levels its first call finds';
    } else if (first.has(key)) {
      const other = bag.source(first.get(key).node);
      why = `is another \`Logger\` with the context and \`timestamp\` option of the one at ${other.file}:${other.line}:${other.column}, and each keeps the log levels its first call finds`;
    } else if (instances > 1) {
      why = `is made once per instance of \`${site.runs.perInstanceOf.name?.text}\`, which ${instances} modules provide, and each keeps the log levels its first call finds`;
    }
    if (!first.has(key)) first.set(key, site);
    if (why) bag.at(site.node, Code.PACKAGE, `${site.what} of ${fix.specifier} ${older}, before ${fix.version}, ${why} (the application sets log levels), which nest-ultrafast does not reproduce: update ${fix.specifier} to ${fix.version} or later`, { help: NEST_HELP });
  }
}

/** The `Logger` class of @nestjs/common that `node` names, or null. */
function nestLoggerClass(checker, node) {
  node = unwrapExpression(node);
  if (!ts.isIdentifier(node) && !ts.isPropertyAccessExpression(node) && !ts.isQualifiedName(node)) return null;
  if (packageExport(checker, node, ['@nestjs/common'])?.name !== 'Logger') return null;
  return resolveSymbol(checker, node)?.declarations?.find(ts.isClassDeclaration) ?? null;
}

/** A JavaScript literal (a package decorator's value) as an IR expression. */
function literalExpression(value) {
  if (typeof value === 'number') return { kind: 'number', value: String(value) };
  if (typeof value === 'string') return { kind: 'string', value };
  if (typeof value === 'boolean') return { kind: 'bool', value };
  if (value === null) return { kind: 'null' };
  return { kind: 'undefined' };
}

/** TypeScript's serialization of an injected parameter's type that is not a class reference. */
function serializeType(checker, typeNode) {
  const type = checker.getTypeFromTypeNode(typeNode);
  const one = (t) => {
    const f = t.flags;
    if (f & (ts.TypeFlags.Void | ts.TypeFlags.Undefined | ts.TypeFlags.Null | ts.TypeFlags.Never)) return 'undefined';
    if (f & ts.TypeFlags.StringLike) return 'String';
    if (f & ts.TypeFlags.NumberLike) return 'Number';
    if (f & ts.TypeFlags.BooleanLike) return 'Boolean';
    if (f & ts.TypeFlags.BigIntLike) return 'BigInt';
    if (f & ts.TypeFlags.ESSymbolLike) return 'Symbol';
    if (checker.isArrayType(t) || checker.isTupleType(t)) return 'Array';
    if (t.getCallSignatures().length > 0 && t.getProperties().length === 0) return 'Function';
    return 'Object';
  };
  let name;
  if (type.isUnion()) {
    const parts = type.types
      .filter((t) => !(t.flags & (ts.TypeFlags.Undefined | ts.TypeFlags.Null | ts.TypeFlags.Never)))
      .map(one);
    name = parts.length > 0 && parts.every((p) => p === parts[0]) ? parts[0] : 'Object';
  } else {
    name = one(type);
  }
  return name === 'undefined' ? { kind: 'undefined' } : { kind: 'global', name };
}

/** `Symbol('description')` of the global `Symbol`. */
function isSymbolCall({ program, checker }, node) {
  if (!ts.isCallExpression(node) || !ts.isIdentifier(node.expression) || node.expression.text !== 'Symbol') return false;
  const declaration = resolveSymbol(checker, node.expression)?.declarations?.[0];
  return Boolean(declaration) && program.isSourceFileDefaultLibrary(declaration.getSourceFile()) && node.arguments.length <= 1;
}

function isParameterProperty(parameter) {
  return (ts.getModifiers(parameter) ?? []).some((m) =>
    [ts.SyntaxKind.PublicKeyword, ts.SyntaxKind.PrivateKeyword, ts.SyntaxKind.ProtectedKeyword, ts.SyntaxKind.ReadonlyKeyword].includes(m.kind),
  );
}

function unwrapExpression(node) {
  while (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isSatisfiesExpression(node)) node = node.expression;
  return node;
}

function readRoute(reader, method, controllerParams, owner, controllerPipes) {
  const { project, bag } = reader;
  const { checker } = project;
  const decorators = (ts.getDecorators(method) ?? []).map((d) => describeDecorator(checker, d));
  if (decorators.length === 0) return null; // a plain helper method, not a route

  const modifiers = ts.getModifiers(method) ?? [];
  if (modifiers.some((m) => m.kind === ts.SyntaxKind.StaticKeyword || m.kind === ts.SyntaxKind.AbstractKeyword)) {
    bag.at(method, Code.CLASS_MEMBER, 'static and abstract route handlers are not supported');
    return null;
  }
  const routeDecorators = decorators.filter((d) => ROUTE_DECORATORS.has(d.nest?.name));
  let httpCode = null;
  let httpCodeSeen = false;
  let render = null;
  const headers = [];
  const enhanced = { guards: [], interceptors: [], pipes: [], metadata: [] };
  for (const decorator of decorators) {
    if (routeDecorators.includes(decorator)) continue;
    if (reader.enhancerDecorator(decorator, enhanced)) continue;
    if (decorator.nest?.name === 'HttpCode') {
      if (httpCodeSeen) {
        bag.at(decorator.node, Code.DECORATOR, 'a handler may have only one `@HttpCode()`');
        continue;
      }
      httpCodeSeen = true;
      httpCode = readHttpCode(checker, decorator, bag);
    } else if (decorator.nest?.name === 'Header') {
      const header = readHeader(decorator, bag);
      if (header) headers.push(header);
    } else if (decorator.nest?.name === 'Render') {
      // The top one wins: decorators run bottom up, and each replaces the metadata.
      const view = readRender(decorator, bag);
      if (view) render ??= view;
    } else {
      bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` is not supported yet`);
    }
  }
  if (routeDecorators.length !== 1) {
    if (routeDecorators.length > 1) {
      bag.at(routeDecorators[1].node, Code.DECORATOR, 'a handler may have only one route decorator');
    }
    return null;
  }
  const decorator = routeDecorators[0];
  const sse = decorator.nest.name === 'Sse';
  if (sse && onFastify()) {
    bag.at(decorator.node, Code.DECORATOR, '`@Sse()` is not supported on Fastify yet', { help: FASTIFY_HELP });
    return null;
  }
  if (sse) {
    // `@Sse(path, { maxPendingDataLength })` (12.2.0+): the limit only acts on a client
    // that stops reading, which is not reproduced.
    if ((decorator.args?.length ?? 0) > 1) {
      bag.at(decorator.args[1], Code.DECORATOR, 'the options of `@Sse()` are not supported yet', { help: SSE_HELP });
      return null;
    }
    reader.sseRoutes.push(decorator.node);
    if (enhanced.interceptors.length > 0) {
      bag.at(decorator.node, Code.DECORATOR, 'an `@Sse()` route with `@UseInterceptors()` is not supported yet', { help: SSE_HELP });
      return null;
    }
  }
  const path = readPathArgument(decorator, bag);
  const duplicate = (path?.params ?? []).find((name, i, names) => controllerParams.includes(name) || names.indexOf(name) !== i);
  if (duplicate) {
    bag.at(decorator.args[0], Code.ROUTE_PATH, `route parameter \`:${duplicate}\` appears twice in the path`);
  }

  if (!ts.isIdentifier(method.name)) {
    bag.at(method.name, Code.CLASS_MEMBER, 'route handlers need a plain identifier name');
    return null;
  }
  const params = readParams(reader, method, owner.declaration, [...controllerPipes, ...enhanced.pipes]);
  if (!params) return null;
  const locals = params.map((param) => [param.symbol, param.ir.name, param.kind ?? 'value', param.pattern]);
  const response = params.find((param) => param.response)?.response ?? null;
  if (sse && response) {
    const param = params.find((p) => p.response);
    bag.at(param.node ?? method.name, Code.HANDLER_PARAMETERS, '`@Res()` on an `@Sse()` route is not supported yet', { help: SSE_HELP });
    return null;
  }
  if (render && (sse || response)) {
    bag.at(render.node, Code.DECORATOR, `\`@Render()\` on a route with \`${sse ? '@Sse()' : '@Res()'}\` is not supported yet`, { help: VIEW_HELP });
    return null;
  }
  if (render) reader.renders.push(render);
  const body = compileFunction(project, method, locals, bag, owner, { route: true, response, sse });
  if (!body) return null;
  return {
    handler: method.name.text,
    httpMethod: ROUTE_DECORATORS.get(decorator.nest.name),
    path: path?.text ?? null,
    source: bag.source(method.name),
    httpCode,
    headers,
    params: params.map((param) => param.ir),
    async: isAsync(method),
    body,
    ...enhanced,
    ...(response ? { response } : {}),
    ...(sse ? { sse: true } : {}),
    ...(render ? { render: render.name } : {}),
  };
}

/** `@Render('name')`: `{ node, name }`, or null after a diagnostic. */
function readRender(decorator, bag) {
  const args = decorator.args ?? [];
  const name = args.length === 1 ? stringLiteral(args[0]) : null;
  if (!name) {
    bag.at(args[0] ?? decorator.node, Code.DECORATOR, "`@Render()` takes the name of a view here, a non-empty string literal", { help: onFastify() ? FASTIFY_VIEW_HELP : VIEW_HELP });
    return null;
  }
  // @fastify/view renders a file of any extension with its one engine.
  if (onFastify()) return { node: args[0], name };
  const extension = posix.extname(name);
  if (extension !== '' && extension !== '.hbs') {
    bag.at(args[0], Code.DECORATOR, `\`@Render('${name}')\`: Express takes the extension \`${extension}\` for the name of another view engine, and only hbs is supported`, { help: VIEW_HELP });
    return null;
  }
  return { node: args[0], name };
}

/** `@HttpCode(204)` or `@HttpCode(HttpStatus.NO_CONTENT)`. */
function readHttpCode(checker, decorator, bag) {
  const args = decorator.args ?? [];
  const status = args.length === 1 ? constantStatus(checker, args[0]) : null;
  if (status === null) {
    bag.at(args[0] ?? decorator.node, Code.DECORATOR, '`@HttpCode()` takes one status between 200 and 599 (a number or an `HttpStatus` member)');
  }
  return status;
}

/** `@Header('Cache-Control', 'no-store')` */
function readHeader(decorator, bag) {
  const args = decorator.args ?? [];
  const name = stringLiteral(args[0]);
  const value = stringLiteral(args[1]);
  if (args.length !== 2 || name === null || value === null) {
    bag.at(decorator.node, Code.DECORATOR, '`@Header()` takes two string literals here: a name and a value');
    return null;
  }
  if (!/^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/.test(name)) {
    bag.at(args[0], Code.DECORATOR, `\`${name}\` is not a valid header name`);
    return null;
  }
  if (RESERVED_HEADERS.has(name.toLowerCase())) {
    bag.at(args[0], Code.DECORATOR, `\`@Header('${name}', ...)\` is not supported yet`, {
      help: `${onFastify() ? 'Fastify' : 'Express'} sets or reads this header itself; M1 translates other response headers`,
    });
    return null;
  }
  if (!/^[\t\x20-\x7e]*$/.test(value)) {
    bag.at(args[1], Code.DECORATOR, 'header values must be printable ASCII here');
    return null;
  }
  return { name, value };
}

/** The handler's parameters: one `@Param`/`@Query`/`@Body`/`@Headers` decorator each. */
/**
 * The parameters of a `@SubscribeMessage()` method (M24): `{ ir, locals, clients, acks,
 * acknowledges }`, by position. Without a decorator on any of them, Nest passes the client, the data and an
 * acknowledgement (`undefined` with `ws`); beside a decorated one, the others get nothing.
 */
function readMessageParams(reader, method, host, pipes) {
  const { checker, bag } = reader;
  const fail = (node, message) => {
    bag.at(node, Code.HANDLER_PARAMETERS, message, { help: gatewayHelp() });
    return null;
  };
  const decorated = method.parameters.some((p) => ts.getDecorators(p)?.length);
  const ir = [];
  const locals = [];
  const clients = [];
  const acks = [];
  const ws = runsOnWs(reader.project.program);
  let acknowledges = false;
  let ok = true;
  for (const [index, parameter] of method.parameters.entries()) {
    const decorators = (ts.getDecorators(parameter) ?? []).map((d) => describeDecorator(checker, d));
    if (parameter.dotDotDotToken) return fail(parameter, 'rest parameters of a message handler are not supported yet');
    const hidden = hiddenParameter(parameter, index);
    const name = hidden ?? parameterName(parameter.name);
    if (!name) return fail(parameter.name, 'non-ASCII parameter names are not supported yet');
    const symbol = hidden ? null : resolveSymbol(checker, parameter.name);
    const place = decorated ? null : ['ConnectedSocket', 'MessageBody', 'Acknowledgement'][index];
    let param = null;
    if (decorators.length > 1) return fail(decorators[1].node, 'a parameter may have only one decorator');
    if (decorators.length === 1) {
      const [decorator] = decorators;
      const custom = decorator.nest ? null : paramDecoratorOf(checker, decorator.callee);
      const kind = custom ? 'Custom' : websocketsDecorator(checker, decorator);
      if (kind === 'Ack' && ws) return fail(decorator.node, '`@Ack()` is not supported: an acknowledgement is part of Socket.IO, and with `WsAdapter` the parameter is `undefined`');
      if (kind === 'Ack') {
        if (decorator.args === null || decorator.args.length > 0) return fail(decorator.node, '`@Ack()` is called without arguments: `@Ack()`');
        // Nest hands it to the pipes of the method as a `custom` parameter.
        const metatype = reader.pipedMetatype(host, parameter, pipes, { custom: true });
        acknowledges = true;
        if (symbol) acks.push(symbol);
        ir.push({ name, decorator: 'Acknowledgement', key: null, pipes: [], metatype });
        locals.push([symbol, name, 'value', hidden ? parameter : undefined]);
        continue;
      }
      if (!custom && !['MessageBody', 'ConnectedSocket'].includes(kind)) {
        return fail(decorator.node, `\`@${decorator.text}()\` reads an HTTP request: the parameters of a message handler take \`@MessageBody()\`${ws ? '' : ', `@Ack()`'} and \`@ConnectedSocket()\``);
      }
      if (decorator.args === null) return fail(decorator.node, `\`@${decorator.text}\` must be called: \`@${decorator.text}()\``);
      if (kind === 'ConnectedSocket' && decorator.args.length > 0) return fail(decorator.args[0], 'pipes of `@ConnectedSocket()` are not supported yet');
      const read = readParamAs(reader, parameter, { ...decorator, nest: custom ? null : { pkg: WEBSOCKETS.specifier, name: kind } }, custom, name, host, pipes);
      if (!read) {
        ok = false;
        continue;
      }
      param = read.ir;
    } else if (place) {
      // Nest names every parameter but the data `custom`.
      const metatype = reader.pipedMetatype(host, parameter, pipes, { custom: place !== 'MessageBody' });
      param = { name, decorator: place, key: null, pipes: [], metatype };
    }
    if (param?.decorator === 'ConnectedSocket' && symbol) clients.push(symbol);
    if (param?.decorator === 'Acknowledgement' && symbol && !ws) acks.push(symbol);
    ir.push(param);
    locals.push([symbol, name, 'value', hidden ? parameter : undefined]);
  }
  if (!decorated) {
    for (const [index, decorator] of ['ConnectedSocket', 'MessageBody', 'Acknowledgement'].entries()) {
      ir[index] ??= { name: `#p${index}`, decorator, key: null, pipes: [], metatype: { kind: 'undefined' } };
    }
  }
  // A class of a package as a type (`client: WebSocket` of a value import) is what a
  // `ValidationPipe` would validate the client as.
  return ok ? { ir, locals, clients, acks, acknowledges } : null;
}

function readParams(reader, method, host, routePipes) {
  const params = [];
  let ok = true;
  for (const parameter of method.parameters) {
    const param = readParam(reader, parameter, host, routePipes);
    if (param) params.push(param);
    else ok = false;
  }
  return ok ? params : null;
}

function readParam(reader, parameter, host, routePipes) {
  const { checker, bag } = reader;
  const fail = (node, message, help = PARAM_HELP) => {
    bag.at(node, Code.HANDLER_PARAMETERS, message, { help });
    return null;
  };
  const decorators = (ts.getDecorators(parameter) ?? []).map((d) => describeDecorator(checker, d));
  if (decorators.length === 0) return fail(parameter, 'handler parameters without a decorator are not supported');
  if (decorators.length > 1) return fail(decorators[1].node, 'a parameter may have only one decorator');
  const [decorator] = decorators;
  if (REQUEST_DECORATORS.has(decorator.nest?.name)) return readRequestParam(reader, parameter, decorator);
  const custom = decorator.nest ? null : paramDecoratorOf(checker, decorator.callee);
  const kind = custom ? 'Custom' : decorator.nest?.name;
  if (!PARAM_DECORATORS.has(kind) && !custom) return fail(decorator.node, `\`@${decorator.text}\` is not supported yet`);
  if (decorator.args === null) return fail(decorator.node, `\`@${decorator.text}\` must be called: \`@${decorator.text}()\``);
  if (parameter.dotDotDotToken) return fail(parameter.name, 'rest parameters are not supported yet');
  // A default value or a pattern (`@Query('page') page = 1`, `@Body() { name }: Dto`):
  // the handler gets the value as a hidden parameter that its body's prologue binds.
  const hidden = hiddenParameter(parameter, parameter.parent.parameters.indexOf(parameter));
  const name = hidden ?? parameterName(parameter.name);
  if (!name) return fail(parameter.name, 'non-ASCII parameter names are not supported yet');
  if (hidden) {
    const param = readParamAs(reader, parameter, decorator, custom, name, host, routePipes);
    return param && { ...param, symbol: null, pattern: parameter };
  }
  return readParamAs(reader, parameter, decorator, custom, name, host, routePipes);
}

function readParamAs(reader, parameter, decorator, custom, name, host, routePipes) {
  const { checker, bag } = reader;
  const fail = (node, message, help = PARAM_HELP) => {
    bag.at(node, Code.HANDLER_PARAMETERS, message, { help });
    return null;
  };
  const kind = custom ? 'Custom' : decorator.nest?.name;

  if (custom) return readCustomParam(reader, parameter, decorator, custom, name, host, routePipes);
  const args = [...decorator.args];
  // `@Ip()`: `req.ip`, which Nest pipes not.
  if (kind === 'Ip' && args.length > 0) return fail(args[0], '`@Ip()` takes no arguments');
  let key = null;
  if (args.length > 0 && stringLiteral(args[0]) !== null) {
    key = stringLiteral(args.shift());
    if (INHERITED_NAMES.has(key)) {
      return fail(decorator.args[0], `\`${key}\` is inherited from a JavaScript prototype; reading it is not supported`);
    }
    if (kind === 'Headers' && !/^[\x21-\x7e]+$/.test(key)) {
      return fail(decorator.args[0], 'header names must be ASCII here');
    }
    // `req[data || 'file']`: multer sets `req.file` only.
    if (kind === 'UploadedFile' && key !== 'file') {
      return fail(decorator.args[0], `\`@UploadedFile('${key}')\` reads \`req.${key}\`, which multer does not set: nest-ultrafast reads \`@UploadedFile()\` (\`req.file\`)`);
    }
    if (kind === 'UploadedFiles') return fail(decorator.args[0], '`@UploadedFiles()` takes pipes only (a string would be one)');
  } else if (args.length > 0 && kind === 'Headers') {
    return fail(args[0], '`@Headers()` takes a header name as a string literal');
  }
  // `@Body({ schema, pipes })`, `@Body('key', { schema, pipes }, ...pipes)`
  // (`isParameterDecoratorOptions`: an object that is no pipe, with `schema` or `pipes`).
  let schema = null;
  const pipeArgs = [];
  if (args.length > 0 && ts.isObjectLiteralExpression(unwrapExpression(args[0]))) {
    if (!['Body', 'Query', 'Param'].includes(kind)) return fail(args[0], `the options of \`@${decorator.text}()\` are not supported yet`);
    const options = unwrapExpression(args.shift());
    // Options in place of the key: Nest ignores what follows them.
    if (key === null && args.length > 0) return fail(args[0], `\`@${decorator.text}()\` ignores the arguments after its options: Nest reads only the options' \`pipes\``);
    let named = false;
    for (const property of options.properties) {
      const name = property.name && ts.isIdentifier(property.name) ? property.name.text : null;
      if (!(ts.isPropertyAssignment(property) || ts.isShorthandPropertyAssignment(property)) || (name !== 'schema' && name !== 'pipes')) {
        return fail(property, `the options of \`@${decorator.text}()\` take \`schema\` and \`pipes\` here`);
      }
      named = true;
      const value = ts.isShorthandPropertyAssignment(property) ? property.name : property.initializer;
      if (name === 'schema') {
        schema = readSchema(reader.project, bag, value, { code: Code.HANDLER_PARAMETERS, host: ts.isClassDeclaration(host) ? host : null });
        if (schema === null) return null;
      } else {
        const list = unwrapExpression(value);
        if (!ts.isArrayLiteralExpression(list)) return fail(value, '`pipes` must be an array literal here');
        pipeArgs.push(...list.elements);
      }
    }
    if (!named) return fail(options, `\`@${decorator.text}({})\`: an object without \`schema\` or \`pipes\` is taken as a pipe by Nest, which is not supported`);
  }
  const pipes = [];
  for (const arg of [...pipeArgs, ...args]) {
    if (kind === 'Headers') return fail(arg, '`@Headers()` takes no pipes');
    const pipe = reader.enhancer('pipe', arg, Code.HANDLER_PARAMETERS);
    if (!pipe || !reader.enhancerFits(pipe, arg, kind === 'MessageBody')) return null;
    pipes.push(pipe);
  }
  // Nest runs no pipes on `@Headers()` and `@Ip()`.
  const piped = kind === 'Headers' || kind === 'Ip' ? null : [...routePipes, ...pipes];
  const metatype = reader.pipedMetatype(host, parameter, piped, { custom: kind === 'ConnectedSocket', primitive: key !== null && (kind === 'Query' || kind === 'Param') });
  return { symbol: resolveSymbol(checker, parameter.name), ir: { name, decorator: kind, key, pipes, metatype, ...(schema === null ? {} : { schema }) } };
}

/**
 * `@Req()` (`@Request()`) or `@Res()` (`@Response()`, `@Res({ passthrough: true })`):
 * the handler gets Express's request or response object. Nest runs no pipes on them.
 */
function readRequestParam(reader, parameter, decorator) {
  const { checker, bag } = reader;
  const fail = (node, message) => {
    bag.at(node, Code.HANDLER_PARAMETERS, message, { help: RESPONSE_PARAM_HELP });
    return null;
  };
  const kind = REQUEST_DECORATORS.get(decorator.nest.name);
  if (kind === 'Res' && onFastify()) {
    bag.at(decorator.node, Code.HANDLER_PARAMETERS, `\`@${decorator.text}()\` is not supported on Fastify yet: what a handler does with Fastify's reply is not reproduced`, { help: FASTIFY_HELP });
    return null;
  }
  if (decorator.args === null) return fail(decorator.node, `\`@${decorator.text}\` must be called: \`@${decorator.text}()\``);
  if (parameter.dotDotDotToken || parameter.initializer || !ts.isIdentifier(parameter.name)) {
    return fail(parameter.name, `the parameter of \`@${decorator.text}()\` must be a plain name here (no default, rest or destructuring)`);
  }
  const name = parameterName(parameter.name);
  if (!name) return fail(parameter.name, 'non-ASCII parameter names are not supported yet');
  let response = null;
  if (kind === 'Req') {
    if (decorator.args.length > 0) return fail(decorator.args[0], `\`@${decorator.text}()\` takes no arguments`);
  } else {
    response = 'owned';
    if (decorator.args.length > 1) return fail(decorator.args[1], `\`@${decorator.text}()\` takes one options object`);
    if (decorator.args.length === 1) {
      const options = unwrapExpression(decorator.args[0]);
      const only = ts.isObjectLiteralExpression(options) && options.properties.length === 1 ? options.properties[0] : null;
      const flag = only && ts.isPropertyAssignment(only) && ts.isIdentifier(only.name) && only.name.text === 'passthrough' ? unwrapExpression(only.initializer) : null;
      if (!flag || (flag.kind !== ts.SyntaxKind.TrueKeyword && flag.kind !== ts.SyntaxKind.FalseKeyword)) {
        return fail(decorator.args[0], `\`@${decorator.text}()\` takes \`{ passthrough: true }\` or \`{ passthrough: false }\` here`);
      }
      if (flag.kind === ts.SyntaxKind.TrueKeyword) response = 'passthrough';
    }
    const others = parameter.parent.parameters.filter((p) => p !== parameter && (ts.getDecorators(p) ?? []).some((d) => REQUEST_DECORATORS.get(describeDecorator(checker, d).nest?.name) === 'Res'));
    if (others.length > 0 && parameter.parent.parameters.indexOf(others[0]) < parameter.parent.parameters.indexOf(parameter)) {
      return fail(decorator.node, 'a handler may have only one `@Res()` parameter here');
    }
  }
  return {
    symbol: resolveSymbol(checker, parameter.name),
    kind: kind === 'Req' ? 'request' : 'response',
    response,
    node: decorator.node,
    ir: { name, decorator: kind, key: null, pipes: [], metatype: { kind: 'undefined' } },
  };
}

/**
 * `@CurrentUser()`, `@CurrentUser('email')`, `@CurrentUser('id', ParseIntPipe)` of
 * `CurrentUser = createParamDecorator(factory)`: Nest calls `factory(data, ctx)` for
 * the value (after the guards and the interceptors, with the other parameters), then
 * the global, controller, handler and own pipes, with `metadata.type` `custom`. The
 * first argument is `data` unless it is a pipe.
 */
function readCustomParam(reader, parameter, decorator, custom, name, host, routePipes) {
  const { checker, bag } = reader;
  const fail = (node, message) => {
    bag.at(node, Code.HANDLER_PARAMETERS, message, { help: CUSTOM_PARAM_HELP });
    return null;
  };
  const args = [...decorator.args];
  let data;
  if (args.length > 0) {
    const first = unwrapExpression(args[0]);
    const isPipe = ts.isNewExpression(first) || (ts.isIdentifier(first) && classDeclarationOf(checker, first));
    if (stringLiteral(first) !== null) {
      data = stringLiteral(first);
      args.shift();
      if (INHERITED_NAMES.has(data) || data === '__proto__') {
        return fail(decorator.args[0], `\`${data}\` is inherited from a JavaScript prototype; reading it is not supported`);
      }
    } else if (!isPipe) {
      return fail(args[0], `the data of \`@${decorator.text}()\` must be a string literal here`);
    }
  }
  const pipes = [];
  for (const arg of args) {
    const pipe = reader.enhancer('pipe', arg, Code.HANDLER_PARAMETERS);
    if (!pipe) return null;
    pipes.push(pipe);
  }
  const factory = reader.paramFactory(custom, data);
  if (!factory) return null;
  const metatype = reader.pipedMetatype(host, parameter, [...routePipes, ...pipes], { custom: true });
  return {
    symbol: resolveSymbol(checker, parameter.name),
    ir: { name, decorator: 'Custom', key: data ?? null, pipes, metatype, factory },
  };
}

/** A number literal, possibly negative, or null. */
function numberLiteral(node) {
  node = unwrapExpression(node);
  if (ts.isNumericLiteral(node)) return Number(node.text);
  if (ts.isPrefixUnaryExpression(node) && node.operator === ts.SyntaxKind.MinusToken && ts.isNumericLiteral(node.operand)) {
    return -Number(node.operand.text);
  }
  return null;
}

/**
 * `const Roles = (...roles: string[]) => SetMetadata('roles', roles)` (or a function
 * declaration that returns it): `{ key, param, rest, value }` with the parameter whose
 * argument is the value (`param` null for a constant `value`), `{ problem }` when the
 * helper is something else that calls `SetMetadata`, null when it is no metadata helper.
 */
function metadataHelper(checker, callee) {
  const declaration = resolveSymbol(checker, callee)?.declarations?.[0];
  if (!declaration || isFromPackage(declaration)) return null;
  let fn = null;
  if (ts.isFunctionDeclaration(declaration)) fn = declaration;
  else if (ts.isVariableDeclaration(declaration) && declaration.initializer) {
    const init = unwrapExpression(declaration.initializer);
    if (ts.isArrowFunction(init) || ts.isFunctionExpression(init)) fn = init;
  }
  if (!fn?.body) return null;
  let returned = fn.body;
  if (ts.isBlock(returned)) {
    const [only, ...rest] = returned.statements;
    returned = rest.length === 0 && only && ts.isReturnStatement(only) ? only.expression : null;
  }
  const call = returned && unwrapExpression(returned);
  const isSetMetadata = call && ts.isCallExpression(call) && packageExport(checker, call.expression, ['@nestjs/common'])?.name === 'SetMetadata';
  if (!isSetMetadata) {
    const usesSetMetadata = fn.body.getText().includes('SetMetadata');
    return usesSetMetadata ? { problem: { node: fn, message: 'this metadata decorator is not supported yet: it must return `SetMetadata(key, parameter)`' } } : null;
  }
  const [keyNode, valueNode] = call.arguments;
  const key = keyNode && metadataKeyOf(checker, keyNode);
  if (key?.kind !== 'string' || !valueNode) {
    return { problem: { node: call, message: '`SetMetadata()` needs a string key and a value here' } };
  }
  const value = unwrapExpression(valueNode);
  const param = ts.isIdentifier(value)
    ? fn.parameters.findIndex((p) => ts.isIdentifier(p.name) && resolveSymbol(checker, p.name) === resolveSymbol(checker, value))
    : -1;
  if (param < 0) return { key, param: null, value: valueNode };
  return { key, param, rest: Boolean(fn.parameters[param].dotDotDotToken) };
}

/**
 * `@Controller()` / `@Get('path')`: no argument or one string literal made of literal
 * segments and whole-segment `:name` parameters. Returns `{ text, params }`.
 */
function readPathArgument(decorator, bag) {
  const args = decorator.args ?? [];
  if (decorator.args === null) {
    bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` must be called: \`@${decorator.text}()\``);
    return null;
  }
  if (args.length === 0) return null;
  const text = args.length === 1 ? stringLiteral(args[0]) : null;
  if (text === null) {
    bag.at(args[0], Code.ROUTE_PATH, 'only a single string literal path is supported yet');
    return null;
  }
  if (onFastify() && text.includes('//')) {
    bag.at(args[0], Code.ROUTE_PATH, 'a route path with `//` is not supported on Fastify yet: find-my-way matches both slashes there', { help: FASTIFY_HELP });
    return null;
  }
  const params = [];
  for (const segment of text.split('/')) {
    if (segment.startsWith(':') && /^:[A-Za-z_$][A-Za-z0-9_$]*$/.test(segment)) {
      params.push(segment.slice(1));
    } else if (/[:*?()+!{}[\]\\]/.test(segment)) {
      bag.at(args[0], Code.ROUTE_PATH, 'wildcards, optional parts and parameters inside a segment are not supported yet', {
        help: 'M1 translates literal segments and whole-segment parameters such as `:id`',
      });
      return null;
    }
  }
  const inherited = params.find((name) => INHERITED_NAMES.has(name));
  if (inherited) {
    bag.at(args[0], Code.ROUTE_PATH, `\`:${inherited}\` is inherited from a JavaScript prototype; it is not supported as a parameter name`);
    return null;
  }
  return { text, params };
}

function rejectOtherDecorators(decorators, accepted, bag) {
  for (const decorator of decorators) {
    if (decorator !== accepted) {
      bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` is not supported yet`);
    }
  }
}
