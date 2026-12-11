// Modules, controllers and route handlers reachable from the root module.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { compileHandler, constantStatus, INHERITED_NAMES, parameterName } from './handler.mjs';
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

const NEXT_MILESTONE = 'M1 translates controllers without providers; dependency injection comes next (M2)';

export function collectApp(project, rootModule, bag) {
  const { checker } = project;
  const ids = new IdAllocator();
  const module = readModule(checker, rootModule, bag, ids);
  if (!module) return { modules: [], controllers: [] };
  const controllers = module.controllerClasses
    .map((declaration) => readController(project, declaration, bag, ids))
    .filter(Boolean);
  const { controllerClasses, ...ir } = module;
  return { modules: [{ ...ir, controllers: controllers.map((c) => c.id) }], controllers };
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

function readModule(checker, declaration, bag, ids) {
  const decorators = (ts.getDecorators(declaration) ?? []).map((d) => describeDecorator(checker, d));
  const moduleDecorator = decorators.find((d) => d.nest?.name === 'Module');
  if (!moduleDecorator) {
    bag.at(declaration.name ?? declaration, Code.MODULE_METADATA, `\`${declaration.name?.text}\` is not a @Module() class`);
    return null;
  }
  rejectOtherDecorators(decorators, moduleDecorator, bag);

  const controllerClasses = [];
  const [metadata, ...extra] = moduleDecorator.args ?? [];
  if (extra.length > 0 || (metadata && !ts.isObjectLiteralExpression(metadata))) {
    bag.at(moduleDecorator.node, Code.MODULE_METADATA, '@Module() takes one object literal');
  } else if (metadata) {
    for (const property of metadata.properties) {
      const key = ts.isPropertyAssignment(property) ? stringLiteral(property.name) ?? property.name.getText() : null;
      const list = key && ts.isArrayLiteralExpression(property.initializer) ? property.initializer.elements : null;
      if (!list) {
        bag.at(property, Code.MODULE_METADATA, 'module metadata must be `key: [ ... ]` entries');
      } else if (key === 'controllers') {
        for (const element of list) {
          const controller = classDeclarationOf(checker, element);
          if (!controller || isFromPackage(controller)) {
            bag.at(element, Code.MODULE_METADATA, 'controllers must be classes declared in this application');
          } else {
            controllerClasses.push(controller);
          }
        }
      } else if (['imports', 'providers', 'exports'].includes(key)) {
        if (list.length > 0) {
          bag.at(property, Code.MODULE_METADATA, `\`${key}\` is not supported yet`, { help: NEXT_MILESTONE });
        }
      } else {
        bag.at(property, Code.MODULE_METADATA, `unknown module metadata \`${key}\``);
      }
    }
  }
  return { id: ids.idOf(declaration), name: declaration.name.text, source: bag.source(declaration), controllerClasses };
}

function readController(project, declaration, bag, ids) {
  const { checker } = project;
  const decorators = (ts.getDecorators(declaration) ?? []).map((d) => describeDecorator(checker, d));
  const controllerDecorator = decorators.find((d) => d.nest?.name === 'Controller');
  if (!controllerDecorator) {
    bag.at(declaration.name ?? declaration, Code.DECORATOR, `\`${declaration.name?.text}\` has no @Controller() decorator`);
    return null;
  }
  rejectOtherDecorators(decorators, controllerDecorator, bag);
  const path = readPathArgument(controllerDecorator, bag);

  if (declaration.heritageClauses?.length) {
    bag.at(declaration.heritageClauses[0], Code.CLASS_MEMBER, 'controller inheritance is not supported yet');
  }

  const routes = [];
  for (const member of declaration.members) {
    if (ts.isConstructorDeclaration(member)) {
      if (member.parameters.length > 0) {
        bag.at(member.parameters[0], Code.CLASS_MEMBER, 'constructor injection is not supported yet', {
          help: NEXT_MILESTONE,
        });
      } else if (member.body?.statements.length) {
        bag.at(member.body.statements[0], Code.CLASS_MEMBER, 'constructor bodies are not supported yet');
      }
    } else if (ts.isMethodDeclaration(member)) {
      const route = readRoute(project, member, path?.params ?? [], bag);
      if (route) routes.push(route);
    } else if (!ts.isSemicolonClassElement(member)) {
      bag.at(member, Code.CLASS_MEMBER, 'only methods and an empty constructor are supported in controllers yet');
    }
  }
  return { id: ids.idOf(declaration), name: declaration.name.text, source: bag.source(declaration), path: path?.text ?? null, routes };
}

function readRoute(project, method, controllerParams, bag) {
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
  const body = compileHandler(project, method, locals, bag);
  if (!body) return null;
  return {
    handler: method.name.text,
    httpMethod: ROUTE_DECORATORS.get(decorator.nest.name),
    path: path?.text ?? null,
    source: bag.source(method.name),
    httpCode,
    headers,
    params: params.map((param) => param.ir),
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
