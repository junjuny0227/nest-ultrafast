// Modules, controllers and route handlers reachable from the root module.

import ts from 'typescript';

import { evaluate, NotConstant } from './constant.mjs';
import { Code } from './diagnostics.mjs';
import { classDeclarationOf, describeDecorator, isFromPackage, stringLiteral } from './symbols.mjs';

const ROUTE_DECORATORS = new Map([
  ['Get', 'GET'],
  ['Post', 'POST'],
  ['Put', 'PUT'],
  ['Patch', 'PATCH'],
  ['Delete', 'DELETE'],
]);

const NEXT_MILESTONE = 'M0 translates controllers whose handlers return literals; dependency injection comes next';

export function collectApp({ checker }, rootModule, bag) {
  const ids = new IdAllocator();
  const module = readModule(checker, rootModule, bag, ids);
  if (!module) return { modules: [], controllers: [] };
  const controllers = module.controllerClasses
    .map((declaration) => readController(checker, declaration, bag, ids))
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

function readController(checker, declaration, bag, ids) {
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
      const route = readRoute(checker, member, bag);
      if (route) routes.push(route);
    } else if (!ts.isSemicolonClassElement(member)) {
      bag.at(member, Code.CLASS_MEMBER, 'only methods and an empty constructor are supported in controllers yet');
    }
  }
  return { id: ids.idOf(declaration), name: declaration.name.text, source: bag.source(declaration), path, routes };
}

function readRoute(checker, method, bag) {
  const decorators = (ts.getDecorators(method) ?? []).map((d) => describeDecorator(checker, d));
  if (decorators.length === 0) return null; // a plain helper method, not a route

  const modifiers = ts.getModifiers(method) ?? [];
  if (modifiers.some((m) => m.kind === ts.SyntaxKind.StaticKeyword || m.kind === ts.SyntaxKind.AbstractKeyword)) {
    bag.at(method, Code.CLASS_MEMBER, 'static and abstract route handlers are not supported');
    return null;
  }
  const routeDecorators = decorators.filter((d) => ROUTE_DECORATORS.has(d.nest?.name));
  for (const decorator of decorators) {
    if (!routeDecorators.includes(decorator)) {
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

  if (!ts.isIdentifier(method.name)) {
    bag.at(method.name, Code.CLASS_MEMBER, 'route handlers need a plain identifier name');
    return null;
  }
  if (method.parameters.length > 0) {
    bag.at(method.parameters[0], Code.HANDLER_PARAMETERS, 'route handler parameters are not supported yet', {
      help: 'M0 translates handlers without parameters; `@Param`/`@Query`/`@Body` come later',
    });
    return null;
  }
  const response = readResponse(method, bag);
  if (!response) return null;
  return {
    handler: method.name.text,
    httpMethod: ROUTE_DECORATORS.get(decorator.nest.name),
    path,
    source: bag.source(method.name),
    response,
  };
}

/** The handler must be `return <literal>;`, sync or async (Nest awaits the promise). */
function readResponse(method, bag) {
  if (method.asteriskToken) {
    bag.at(method, Code.HANDLER_BODY, 'generator handlers are not supported');
    return null;
  }
  const statements = method.body?.statements ?? [];
  const [statement] = statements;
  if (statements.length !== 1 || !ts.isReturnStatement(statement) || !statement.expression) {
    bag.at(statement ?? method.name, Code.HANDLER_BODY, 'the handler body must be a single `return <literal>;`');
    return null;
  }
  let value;
  try {
    value = evaluate(statement.expression);
  } catch (error) {
    if (!(error instanceof NotConstant)) throw error;
    bag.at(error.node, Code.HANDLER_BODY, error.message);
    return null;
  }
  if (value === null) {
    bag.at(statement.expression, Code.HANDLER_BODY, 'returning null/undefined is not supported yet');
    return null;
  }
  // ExpressAdapter.reply: `isObject(body) ? res.json(body) : res.send(String(body))`
  return typeof value === 'object'
    ? { kind: 'json', value: JSON.stringify(value) }
    : { kind: 'text', value: String(value) };
}

/** `@Controller()` / `@Get('path')`: no argument or one string literal. */
function readPathArgument(decorator, bag) {
  const args = decorator.args ?? [];
  if (decorator.args === null) {
    bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` must be called: \`@${decorator.text}()\``);
    return null;
  }
  if (args.length === 0) return null;
  const path = args.length === 1 ? stringLiteral(args[0]) : null;
  if (path === null) {
    bag.at(args[0], Code.ROUTE_PATH, 'only a single string literal path is supported yet');
    return null;
  }
  if (/[:*?()+{}[\]\\]/.test(path)) {
    bag.at(args[0], Code.ROUTE_PATH, 'route parameters and wildcards are not supported yet', {
      help: 'M0 translates literal paths only',
    });
  }
  return path;
}

function rejectOtherDecorators(decorators, accepted, bag) {
  for (const decorator of decorators) {
    if (decorator !== accepted) {
      bag.at(decorator.node, Code.DECORATOR, `\`@${decorator.text}\` is not supported yet`);
    }
  }
}
