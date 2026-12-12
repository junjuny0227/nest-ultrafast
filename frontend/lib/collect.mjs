// Modules, providers, controllers and their members, reachable from the root module.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { compileFunction, compileInitializer, constantStatus, INHERITED_NAMES, isAsync, parameterName } from './handler.mjs';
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
const PARAM_HELP = 'M1 translates `@Param`, `@Query`, `@Body` and `@Headers`, optionally with ParseIntPipe, ParseFloatPipe or ParseBoolPipe';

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
export function collectApp(project, rootModule, bag) {
  const reader = new AppReader(project, bag);
  reader.module(rootModule, []);
  return {
    modules: [...reader.modules.values()].filter(Boolean),
    controllers: [...reader.controllers.values()].filter(Boolean),
    providers: [...reader.providers.values()].filter(Boolean),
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
    rejectOtherDecorators(decorators, controllerDecorator, bag);
    const path = readPathArgument(controllerDecorator, bag);
    const members = this.classMembers(declaration, { routes: true, controllerParams: path?.params ?? [] });
    if (members) {
      const { id, name, source, deps, fields, methods, routes } = members;
      this.controllers.set(declaration, { id, name, source, path: path?.text ?? null, deps, fields, methods, routes });
    }
  }

  /**
   * The constructor's injected parameters, the fields and the methods of a provider or
   * controller (and its routes, for a controller).
   */
  classMembers(declaration, { routes: withRoutes, controllerParams = [] }) {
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
        const route = readRoute(project, member, controllerParams, bag, owner);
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
    for (const parameter of member.parameters) {
      if (ts.getDecorators(parameter)?.length) {
        this.bag.at(ts.getDecorators(parameter)[0], Code.DECORATOR, 'parameter decorators are supported on route handlers only');
        return null;
      }
      if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer || !parameterName(parameter.name)) {
        this.bag.at(parameter, Code.HANDLER_BODY, 'method parameters must be plain ASCII names (no defaults, rest or destructuring) here');
        return null;
      }
      params.push([resolveSymbol(this.checker, parameter.name), parameter.name.text]);
    }
    const body = compileFunction(this.project, member, params, this.bag, owner);
    if (!body) return null;
    return { name: member.name.text, params: params.map(([, name]) => name), async: isAsync(member), body, source: this.bag.source(member.name) };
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

function readRoute(project, method, controllerParams, bag, owner) {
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
  for (const decorator of decorators) {
    if (routeDecorators.includes(decorator)) continue;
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
  const params = readParams(checker, method, bag);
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
function readParams(checker, method, bag) {
  const params = [];
  let ok = true;
  for (const parameter of method.parameters) {
    const param = readParam(checker, parameter, bag);
    if (param) params.push(param);
    else ok = false;
  }
  return ok ? params : null;
}

function readParam(checker, parameter, bag) {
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
    const pipe = readPipe(checker, arg);
    if (!pipe) {
      return fail(arg, 'only ParseIntPipe, ParseFloatPipe and ParseBoolPipe (without options) are supported yet');
    }
    pipes.push(pipe);
  }
  return { symbol: resolveSymbol(checker, parameter.name), ir: { name, decorator: kind, key, pipes } };
}

/** `ParseIntPipe` or `new ParseIntPipe()`, imported from @nestjs/common. */
function readPipe(checker, node) {
  let reference = node;
  if (ts.isNewExpression(node)) {
    if ((node.arguments ?? []).length > 0) return null;
    reference = node.expression;
  }
  if (!ts.isIdentifier(reference)) return null;
  const exported = packageExport(checker, reference, ['@nestjs/common']);
  return exported && PIPES.has(exported.name) ? exported.name : null;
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
