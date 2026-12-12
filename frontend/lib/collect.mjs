// Modules, providers, controllers and their members, reachable from the root module.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import {
  compileFunction,
  compileInitializer,
  constantStatus,
  createdDecorator,
  decoratorId,
  INHERITED_NAMES,
  isAsync,
  metadataKeyOf,
  parameterKind,
  parameterName,
} from './handler.mjs';
import { LoadOrder } from './loadorder.mjs';
import { classDeclarationOf, describeDecorator, isFromPackage, packageExport, resolveSymbol, stringLiteral } from './symbols.mjs';

const ROUTE_DECORATORS = new Map([
  ['Get', 'GET'],
  ['Post', 'POST'],
  ['Put', 'PUT'],
  ['Patch', 'PATCH'],
  ['Delete', 'DELETE'],
]);

const PARAM_DECORATORS = new Set(['Param', 'Query', 'Body', 'Headers']);
const PIPES = new Set(['ParseIntPipe', 'ParseFloatPipe', 'ParseBoolPipe']);
const PARAM_HELP =
  'nest-ultrafast translates `@Param`, `@Query`, `@Body` and `@Headers`, with ParseIntPipe, ParseFloatPipe, ParseBoolPipe, ValidationPipe or a pipe class of the application';

const ENHANCER_DECORATORS = { UseGuards: 'guard', UseInterceptors: 'interceptor', UsePipes: 'pipe' };
const ENHANCER_METHODS = { guard: 'canActivate', interceptor: 'intercept', pipe: 'transform' };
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
]);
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

const DI_HELP = 'M2 translates `@Injectable()` class providers, constructor injection by type, and `imports`/`exports` of `@Module()` classes';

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
    if (enhancer) globals.push({ kind, enhancer, source: bag.source(node) });
  }
  reader.module(rootModule, []);
  const modules = [...reader.modules.values()].filter(Boolean);
  reader.checkValidatedTypes(globals, modules);
  return {
    globals,
    modules,
    controllers: [...reader.controllers.values()].filter(Boolean),
    providers: [...reader.providers.values()].filter(Boolean),
    dtos: [...reader.dtos.values()].map((dto) => dto.ir),
  };
}

class IdAllocator {
  constructor() {
    this.byClass = new Map();
    this.used = new Set();
  }

  idOf(declaration) {
    if (!this.byClass.has(declaration)) {
      const base = declaration.name?.text ?? 'Anonymous';
      let id = base;
      for (let n = 2; this.used.has(id); n++) id = `${base}_${n}`;
      this.used.add(id);
      this.byClass.set(declaration, id);
    }
    return this.byClass.get(declaration);
  }
}

class AppReader {
  constructor(project, bag) {
    this.project = project;
    this.checker = project.checker;
    this.bag = bag;
    this.loads = new LoadOrder(project);
    this.ids = new IdAllocator();
    /** declaration -> IR (null while being read or when it failed) */
    this.modules = new Map();
    this.controllers = new Map();
    this.providers = new Map();
    /** class declaration -> { ir, problem: { node, message } | null } */
    this.dtos = new Map();
    /** Handler parameters typed with a class: checked once every pipe is known. */
    this.typedParams = [];
  }

  decorators(declaration) {
    return (ts.getDecorators(declaration) ?? []).map((d) => describeDecorator(this.checker, d));
  }

  /** A `@Module()` class. `scope` is the chain of modules that imported it (Nest's scope). */
  module(declaration, scope) {
    if (this.modules.has(declaration)) return;
    this.modules.set(declaration, null);
    const { bag } = this;
    const decorators = this.decorators(declaration);
    const moduleDecorator = decorators.find((d) => d.nest?.name === 'Module');
    if (!moduleDecorator) {
      bag.at(declaration.name ?? declaration, Code.MODULE_METADATA, `\`${declaration.name?.text}\` is not a @Module() class`);
      return;
    }
    rejectOtherDecorators(decorators, moduleDecorator, bag);
    for (const member of declaration.members) {
      if (!ts.isSemicolonClassElement(member)) {
        bag.at(member, Code.CLASS_MEMBER, 'module classes with members are not supported yet', { help: DI_HELP });
      }
    }
    const extendsClause = declaration.heritageClauses?.find((clause) => clause.token === ts.SyntaxKind.ExtendsKeyword);
    if (extendsClause) {
      bag.at(extendsClause, Code.CLASS_MEMBER, 'module inheritance is not supported yet');
    }

    const ir = {
      id: this.ids.idOf(declaration),
      name: declaration.name.text,
      source: bag.source(declaration.name),
      imports: [],
      providers: [],
      controllers: [],
      exports: [],
      enhancers: [],
    };
    this.modules.set(declaration, ir);
    const [metadata, ...extra] = moduleDecorator.args ?? [];
    if (extra.length > 0 || (metadata && !ts.isObjectLiteralExpression(metadata))) {
      bag.at(moduleDecorator.node, Code.MODULE_METADATA, '@Module() takes one object literal');
      return;
    }
    const inner = [...scope, declaration.name.text];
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
      list.forEach((element, index) => {
        if (key === 'providers' && ts.isObjectLiteralExpression(unwrapExpression(element))) {
          const enhancer = this.appEnhancer(unwrapExpression(element));
          if (enhancer !== false) {
            if (enhancer) ir.enhancers.push(enhancer);
            return;
          }
        }
        const entry = this.entry(declaration, key, element);
        if (!entry) return;
        ir[key].push(entry.ir);
        if (!entry.target) return;
        if (key === 'imports') this.imported(entry.target, element, inner, index, declaration);
        else if (key === 'providers') this.provider(entry.target, element);
        else if (key === 'controllers') this.controller(entry.target, element);
      });
    }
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

  /** An entry of `providers`: an `@Injectable()` class. */
  provider(declaration, element) {
    if (this.providers.has(declaration)) return;
    this.providers.set(declaration, null);
    const { bag } = this;
    const decorators = this.decorators(declaration);
    const injectable = decorators.find((d) => d.nest?.name === 'Injectable');
    if (!injectable) {
      bag.at(element, Code.MODULE_METADATA, `\`${declaration.name.text}\` is not an @Injectable() class`, { help: DI_HELP });
      return;
    }
    rejectOtherDecorators(decorators, injectable, bag);
    if (injectable.args === null) {
      bag.at(injectable.node, Code.DECORATOR, '`@Injectable` must be called: `@Injectable()`');
    } else if (injectable.args.length > 0) {
      bag.at(injectable.args[0], Code.DECORATOR, '`@Injectable()` options (scopes) are not supported yet', {
        help: 'M2 translates default (singleton) scoped providers',
      });
    }
    const members = this.classMembers(declaration, { routes: false });
    if (members) {
      const { id, name, source, deps, fields, methods } = members;
      this.providers.set(declaration, { id, name, source, deps, fields, methods });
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
      if (decorator !== controllerDecorator && !this.enhancerDecorator(decorator, enhanced)) {
        bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` is not supported yet`);
      }
    }
    const path = readPathArgument(controllerDecorator, bag);
    const members = this.classMembers(declaration, { routes: true, controllerParams: path?.params ?? [], controllerPipes: enhanced.pipes });
    if (members) {
      const { id, name, source, deps, fields, methods, routes } = members;
      this.controllers.set(declaration, { id, name, source, path: path?.text ?? null, deps, fields, methods, routes, ...enhanced });
    }
  }

  /**
   * The constructor's injected parameters, the fields and the methods of a provider or
   * controller (and its routes, for a controller).
   */
  classMembers(declaration, { routes: withRoutes, controllerParams = [], controllerPipes = [] }) {
    const { bag, project } = this;
    const extendsClause = declaration.heritageClauses?.find((clause) => clause.token === ts.SyntaxKind.ExtendsKeyword);
    if (extendsClause) {
      bag.at(extendsClause, Code.CLASS_MEMBER, 'class inheritance is not supported yet');
    }
    const owner = {
      id: this.ids.idOf(declaration),
      name: declaration.name.text,
      declaration,
      fields: new Set(),
      deps: new Map(),
      methods: new Map(),
      idOf: (target) => this.ids.idOf(target),
    };
    const deps = [];
    const fieldMembers = [];
    const methodMembers = [];
    for (const member of declaration.members) {
      if (ts.isConstructorDeclaration(member)) {
        if (!member.body) continue;
        if (member.body.statements.length) {
          bag.at(member.body.statements[0], Code.CLASS_MEMBER, 'constructor bodies are not supported yet', {
            help: 'initialize fields where they are declared, or in `onModuleInit()`',
          });
        }
        for (const parameter of member.parameters) {
          const dep = this.dependency(declaration, parameter);
          if (!dep) continue;
          deps.push(dep.ir);
          if (isParameterProperty(parameter)) owner.deps.set(dep.ir.name, dep.target);
        }
      } else if (ts.isPropertyDeclaration(member)) {
        if (!this.checkMember(member, 'fields')) continue;
        owner.fields.add(member.name.text);
        fieldMembers.push(member);
      } else if (ts.isMethodDeclaration(member)) {
        if (!member.body) continue; // an overload signature
        if (!this.checkMember(member, 'methods')) continue;
        owner.methods.set(member.name.text, member);
        methodMembers.push(member);
      } else if (!ts.isSemicolonClassElement(member)) {
        bag.at(member, Code.CLASS_MEMBER, 'only fields, methods and a constructor are supported in classes yet');
      }
    }

    const fields = [];
    for (const member of fieldMembers) {
      if (member.initializer) {
        const value = compileInitializer(project, member.initializer, bag);
        if (value) fields.push({ name: member.name.text, value, source: bag.source(member) });
      } else {
        fields.push({ name: member.name.text, value: null, source: bag.source(member) });
      }
    }
    const methods = [];
    const routes = [];
    for (const member of methodMembers) {
      const decorators = this.decorators(member);
      if (withRoutes && decorators.length > 0) {
        const route = readRoute(this, member, controllerParams, owner, controllerPipes);
        if (route) routes.push(route);
        continue;
      }
      for (const decorator of decorators) {
        bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` is not supported yet`);
      }
      const method = this.method(member, owner);
      if (method) methods.push(method);
    }
    return { id: owner.id, name: owner.name, source: bag.source(declaration.name), deps, fields, methods, routes };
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
  method(member, owner) {
    const params = [];
    const kinds = [];
    for (const parameter of member.parameters) {
      if (ts.getDecorators(parameter)?.length) {
        this.bag.at(ts.getDecorators(parameter)[0], Code.DECORATOR, 'parameter decorators are supported on route handlers only');
        return null;
      }
      if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer || !parameterName(parameter.name)) {
        this.bag.at(parameter, Code.HANDLER_BODY, 'method parameters must be plain ASCII names (no defaults, rest or destructuring) here');
        return null;
      }
      const kind = parameterKind(this.checker, parameter);
      kinds.push(kind === 'metadata' ? 'value' : kind);
      params.push([resolveSymbol(this.checker, parameter.name), parameter.name.text, kind]);
    }
    const body = compileFunction(this.project, member, params, this.bag, owner);
    if (!body) return null;
    const method = { name: member.name.text, params: params.map(([, name]) => name), async: isAsync(member), body, source: this.bag.source(member.name) };
    if (kinds.some((kind) => kind !== 'value')) method.paramKinds = kinds;
    return method;
  }

  /**
   * `@UseGuards()`, `@UseInterceptors()`, `@UsePipes()`, `@SetMetadata()` or a metadata
   * decorator of the application, added to `target`. False for any other decorator.
   */
  enhancerDecorator(decorator, target) {
    const kind = ENHANCER_DECORATORS[decorator.nest?.name];
    if (kind) {
      if (decorator.args === null) {
        this.bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` must be called`);
        return true;
      }
      for (const arg of decorator.args) {
        const enhancer = this.enhancer(kind, arg, Code.DECORATOR);
        if (enhancer) target[`${kind}s`].push(enhancer);
      }
      return true;
    }
    const metadata = this.metadataDecorator(decorator);
    if (metadata === false) return false;
    if (metadata) target.metadata.push(metadata);
    return true;
  }

  /**
   * `@SetMetadata(key, value)`, `@Roles(value)` of `Roles = Reflector.createDecorator()`
   * or of `Roles = (...roles) => SetMetadata('roles', roles)`: `{ key, value }`, null
   * after a diagnostic, false for any other decorator.
   */
  metadataDecorator(decorator) {
    const { bag, checker } = this;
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
      const value = compileInitializer(this.project, args[1], bag);
      return value && { key, value };
    }
    if (!ts.isIdentifier(decorator.callee)) return false;
    const created = createdDecorator(checker, decorator.callee);
    if (created) {
      if (!args) return fail(decorator.node, `\`@${decorator.text}\` must be called`);
      if (args.length > 1) return fail(args[1], 'a decorator made with `Reflector.createDecorator()` takes one value');
      // `SetMetadata(key, value === undefined ? {} : value)`
      const value = args.length === 0 ? { kind: 'object', properties: [] } : compileInitializer(this.project, args[0], bag);
      return value && { key: { kind: 'decorator', id: decoratorId(created) }, value };
    }
    const helper = metadataHelper(checker, decorator.callee);
    if (!helper) return false;
    if (!args) return fail(decorator.node, `\`@${decorator.text}\` must be called`);
    if (helper.problem) return fail(helper.problem.node, helper.problem.message);
    let value;
    if (helper.param === null) {
      value = compileInitializer(this.project, helper.value, bag);
    } else if (helper.rest) {
      const items = args.slice(helper.param).map((arg) => compileInitializer(this.project, arg, bag));
      value = items.every(Boolean) ? { kind: 'array', items } : null;
    } else {
      value = args[helper.param] ? compileInitializer(this.project, args[helper.param], bag) : { kind: 'undefined' };
    }
    return value && { key: helper.key, value };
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
    const isNew = ts.isNewExpression(node);
    const reference = isNew ? node.expression : node;
    const args = isNew ? [...(node.arguments ?? [])] : [];
    if (!ts.isIdentifier(reference)) return fail(node, `this ${kind} is not supported yet`);
    if (instanceOnly && !isNew) return fail(node, `a global ${kind} must be an instance (\`new ${reference.text}()\`)`);
    const nest = packageExport(checker, reference, ['@nestjs/common']);
    if (nest) {
      if (kind === 'pipe' && PIPES.has(nest.name)) {
        if (args.length > 0) return fail(args[0], `options of \`${nest.name}\` are not supported yet`);
        return { kind: 'parsePipe', pipe: nest.name };
      }
      if (kind === 'pipe' && nest.name === 'ValidationPipe') {
        const options = this.validationOptions(args, fail);
        return options && { kind: 'validationPipe', options };
      }
      return fail(node, `\`${nest.name}\` is not supported yet`);
    }
    const declaration = classDeclarationOf(checker, reference);
    const article = kind === 'interceptor' ? 'an' : 'a';
    if (!declaration || isFromPackage(declaration)) {
      return fail(node, `${article} ${kind} must be a class of this application${kind === 'pipe' ? " or one of Nest's pipes" : ''}`);
    }
    if (args.length > 0) return fail(args[0], `constructor arguments of a ${kind} are not supported yet`);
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
    const expected = { guard: ['context'], interceptor: ['context', 'callHandler'], pipe: ['value', 'value'] }[kind];
    if (kinds.length > expected.length || kinds.some((k, i) => k !== expected[i])) {
      const types = { guard: '`(context: ExecutionContext)`', interceptor: '`(context: ExecutionContext, next: CallHandler)`', pipe: '`(value, metadata: ArgumentMetadata)`' }[kind];
      return fail(node, `\`${ir.name}.${methodName}()\` must take ${types} here`);
    }
    return { kind: isNew ? 'instance' : 'class', class: ir.id };
  }

  /** `new ValidationPipe({ whitelist: true, ... })`: boolean literal options. */
  validationOptions(args, fail) {
    if (args.length === 0) return {};
    const [object, ...rest] = args.map(unwrapExpression);
    if (rest.length > 0 || !ts.isObjectLiteralExpression(object)) return fail(args[0], '`ValidationPipe` options must be one object literal');
    const options = {};
    for (const property of object.properties) {
      const name = ts.isPropertyAssignment(property) && ts.isIdentifier(property.name) ? property.name.text : null;
      if (!name || !VALIDATION_OPTIONS.has(name)) {
        return fail(property, `this \`ValidationPipe\` option is not supported yet (supported: ${[...VALIDATION_OPTIONS].join(', ')})`);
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
    return enhancer && { kind, enhancer, source: this.bag.source(element) };
  }

  /** `design:paramtypes` of a handler parameter, with the DTO class it names. */
  metatype(host, parameter) {
    const typeNode = parameter.type;
    if (!typeNode) return { kind: 'global', name: 'Object' };
    if (ts.isTypeReferenceNode(typeNode)) {
      const local = this.checker.getSymbolAtLocation(typeNode.typeName);
      const typeOnly = local?.declarations?.some(
        (d) => (ts.isImportSpecifier(d) && (d.isTypeOnly || d.parent.parent.isTypeOnly)) || (ts.isImportClause(d) && d.isTypeOnly),
      );
      const symbol = resolveSymbol(this.checker, typeNode.typeName);
      const target = symbol?.declarations?.find(ts.isClassDeclaration);
      if (target && !typeOnly) {
        if (isFromPackage(target)) return { kind: 'global', name: symbol.name };
        if (this.loads.valueAt(host, target) !== 'class') return { kind: 'undefined' };
        return { kind: 'class', id: this.dto(target).ir.id, declaration: target };
      }
    }
    return serializeType(this.checker, typeNode);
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
    if (ts.getDecorators(declaration)?.length) flag(ts.getDecorators(declaration)[0], 'class decorators');
    for (const member of declaration.members) {
      if (ts.isSemicolonClassElement(member)) continue;
      if (!ts.isPropertyDeclaration(member) || !ts.isIdentifier(member.name) || !parameterName(member.name)) {
        flag(member, 'members other than plain fields');
        continue;
      }
      if (member.initializer) flag(member.initializer, 'field initializers');
      if ((ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword)) flag(member, 'static fields');
      const rules = [];
      for (const decorator of ts.getDecorators(member) ?? []) {
        const rule = this.validationRule(describeDecorator(checker, decorator));
        if (rule.problem) flag(decorator, rule.problem);
        else rules.push(rule);
      }
      // Decorators apply bottom up, and class-validator keeps that order.
      if (rules.length > 0) properties.push({ name: member.name.text, rules: rules.reverse() });
    }
    const dto = {
      ir: { id: this.ids.idOf(declaration), name: declaration.name?.text ?? 'Anonymous', source: this.bag.source(declaration.name ?? declaration), properties },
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
    const validates = (list) => list.some((e) => e.kind === 'validationPipe');
    const global = validates(globals.filter((g) => g.kind === 'pipe').map((g) => g.enhancer)) ||
      modules.some((m) => validates(m.enhancers.filter((e) => e.kind === 'pipe').map((e) => e.enhancer)));
    const reported = new Set();
    for (const { declaration, pipes } of this.typedParams) {
      const { problem, ir } = this.dtos.get(declaration);
      if (problem && (global || validates(pipes)) && !reported.has(declaration)) {
        reported.add(declaration);
        this.bag.at(problem.node, Code.HANDLER_PARAMETERS, `\`ValidationPipe\` cannot validate \`${ir.name}\` yet: it has ${problem.message}`, { help: DTO_HELP });
      }
    }
  }

  /**
   * A constructor parameter: its name and its injection token, what TypeScript writes
   * into `design:paramtypes` for its type.
   */
  dependency(host, parameter) {
    const { bag } = this;
    const fail = (node, message) => {
      bag.at(node, Code.CLASS_MEMBER, message, { help: DI_HELP });
      return null;
    };
    if (ts.getDecorators(parameter)?.length) {
      const decorator = describeDecorator(this.checker, ts.getDecorators(parameter)[0]);
      return fail(decorator.node, `\`@${decorator.text}\` on constructor parameters is not supported yet`);
    }
    if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || !parameterName(parameter.name)) {
      return fail(parameter.name, 'constructor parameters must be plain ASCII names here');
    }
    if (parameter.initializer) return fail(parameter.initializer, 'default values of constructor parameters are not supported yet');
    const token = this.token(host, parameter);
    if (!token) return null;
    return {
      target: token.target ?? null,
      ir: { name: parameter.name.text, token: token.ir, source: bag.source(parameter) },
    };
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
    }
    return { ir: serializeType(this.checker, typeNode) };
  }
}

/** TypeScript's serialization of a type that is not a class reference. */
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
  const locals = params.map((param) => [param.symbol, param.ir.name]);
  const body = compileFunction(project, method, locals, bag, owner, { route: true });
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
  };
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
      help: 'Express sets or reads this header itself; M1 translates other response headers',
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
  const kind = decorator.nest?.name;
  if (!PARAM_DECORATORS.has(kind)) return fail(decorator.node, `\`@${decorator.text}\` is not supported yet`);
  if (decorator.args === null) return fail(decorator.node, `\`@${decorator.text}\` must be called: \`@${decorator.text}()\``);
  if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken) {
    return fail(parameter.name, 'destructured and rest parameters are not supported yet');
  }
  if (parameter.initializer) return fail(parameter.initializer, 'default parameter values are not supported yet');
  const name = parameterName(parameter.name);
  if (!name) return fail(parameter.name, 'non-ASCII parameter names are not supported yet');

  const args = [...decorator.args];
  let key = null;
  if (args.length > 0 && stringLiteral(args[0]) !== null) {
    key = stringLiteral(args.shift());
    if (INHERITED_NAMES.has(key)) {
      return fail(decorator.args[0], `\`${key}\` is inherited from a JavaScript prototype; reading it is not supported`);
    }
    if (kind === 'Headers' && !/^[\x21-\x7e]+$/.test(key)) {
      return fail(decorator.args[0], 'header names must be ASCII here');
    }
  } else if (args.length > 0 && kind === 'Headers') {
    return fail(args[0], '`@Headers()` takes a header name as a string literal');
  }
  const pipes = [];
  for (const arg of args) {
    if (kind === 'Headers') return fail(arg, '`@Headers()` takes no pipes');
    const pipe = reader.enhancer('pipe', arg, Code.HANDLER_PARAMETERS);
    if (!pipe) return null;
    pipes.push(pipe);
  }
  const { declaration, ...metatype } = reader.metatype(host, parameter);
  if (declaration && kind !== 'Headers') {
    reader.typedParams.push({ node: parameter, declaration, pipes: [...routePipes, ...pipes] });
  }
  return { symbol: resolveSymbol(checker, parameter.name), ir: { name, decorator: kind, key, pipes, metatype } };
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
