// Method bodies: the supported JavaScript subset, read into IR statements and
// expressions (crates/nest-ultrafast-translate/src/ir.rs). Anything outside the subset is
// an NU0004 diagnostic at its location, never an approximation.
//
// The subset: `const`, `let`, `if`/`else`, blocks, `return`, expression statements,
// `throw new <Nest HttpException>(...)`; literals, template literals, parameters and
// locals, `this.field`, `this.method(...)`, `this.dependency.method(...)`, `await`,
// property access with a constant key, assignment (`=`, `+=`, `-=`) and `++`/`--`,
// `+ - * / %`, `< <= > >=`, `===`, `!==`, `&&`, `||`, `??`, `!`, unary `-`/`+`, `?:`,
// array literals, object literals with spread, the array methods `push`, `find`,
// `findIndex`, `filter` and `map` (with an arrow function), and the calls `String(x)`,
// `Number(x)`, `JSON.stringify(x)`, `Promise.resolve(x)`, `Promise.all(array)` and
// `console.log(...)` (and `info`, `debug`, `error`, `warn`).
//
// Promises: a promise can only be awaited, returned (from a method whose return type
// is a promise, or a route handler, which Nest awaits), or passed to `Promise.all` /
// `Promise.resolve`. Anywhere else it could be dropped while rejected, which crashes
// Node (an unhandled rejection), and nest-ultrafast does not reproduce that.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { packageExport, resolveSymbol } from './symbols.mjs';

/**
 * Property names that some value a method can hold inherits (`toString`,
 * `constructor`, `toUpperCase`, ...). The runtime only models own properties, so these
 * are rejected rather than read as `undefined`. `length` is modelled.
 */
export const INHERITED_NAMES = new Set(
  [Object.prototype, String.prototype, Array.prototype, Number.prototype, Boolean.prototype, Promise.prototype]
    .flatMap((prototype) => Object.getOwnPropertyNames(prototype))
    .filter((name) => name !== 'length'),
);

const BINARY = new Map([
  [ts.SyntaxKind.PlusToken, ['binary', '+']],
  [ts.SyntaxKind.MinusToken, ['binary', '-']],
  [ts.SyntaxKind.AsteriskToken, ['binary', '*']],
  [ts.SyntaxKind.SlashToken, ['binary', '/']],
  [ts.SyntaxKind.PercentToken, ['binary', '%']],
  [ts.SyntaxKind.LessThanToken, ['binary', '<']],
  [ts.SyntaxKind.LessThanEqualsToken, ['binary', '<=']],
  [ts.SyntaxKind.GreaterThanToken, ['binary', '>']],
  [ts.SyntaxKind.GreaterThanEqualsToken, ['binary', '>=']],
  [ts.SyntaxKind.EqualsEqualsEqualsToken, ['binary', '===']],
  [ts.SyntaxKind.ExclamationEqualsEqualsToken, ['binary', '!==']],
  [ts.SyntaxKind.AmpersandAmpersandToken, ['logical', '&&']],
  [ts.SyntaxKind.BarBarToken, ['logical', '||']],
  [ts.SyntaxKind.QuestionQuestionToken, ['logical', '??']],
]);

const ASSIGNMENT = new Map([
  [ts.SyntaxKind.EqualsToken, '='],
  [ts.SyntaxKind.PlusEqualsToken, '+='],
  [ts.SyntaxKind.MinusEqualsToken, '-='],
]);

const UNARY = new Map([
  [ts.SyntaxKind.ExclamationToken, '!'],
  [ts.SyntaxKind.MinusToken, '-'],
  [ts.SyntaxKind.PlusToken, '+'],
]);

const UPDATE = new Map([
  [ts.SyntaxKind.PlusPlusToken, '++'],
  [ts.SyntaxKind.MinusMinusToken, '--'],
]);

const ARRAY_METHODS = new Set(['push', 'find', 'findIndex', 'filter', 'map']);

const CONSOLE_METHODS = new Set(['log', 'info', 'debug', 'error', 'warn']);

class Unsupported extends Error {
  constructor(node, message, help) {
    super(message);
    this.node = node;
    this.help = help;
  }
}

/**
 * Reads a method body. `params` are the method's parameters as `[symbol, name]`;
 * `owner` describes the class (see collect.mjs `classInfo`); `route` says whether
 * Nest calls the method as a route handler (it awaits what the handler returns).
 * Returns the IR statements, or null after reporting diagnostics.
 */
export function compileFunction({ program, checker }, method, params, bag, owner, { route = false } = {}) {
  if (method.asteriskToken) {
    bag.at(method, Code.HANDLER_BODY, 'generator methods are not supported');
    return null;
  }
  const async = isAsync(method);
  // A method whose return type is a promise may return one; its callers are checked.
  const signature = checker.getSignatureFromDeclaration(method);
  const returnsPromise = async || route || Boolean(signature && isPromiseType(checker.getReturnTypeOfSignature(signature)));
  const compiler = new Compiler(program, checker, owner, { async, route, returnsPromise });
  for (const [symbol, name] of params) compiler.declare(symbol, name);
  return compiler.run(bag, () => compiler.statements(method.body?.statements ?? []));
}

/** The method is declared `async`. */
export function isAsync(method) {
  return (ts.getModifiers(method) ?? []).some((m) => m.kind === ts.SyntaxKind.AsyncKeyword);
}

/** `Promise<T>` or `PromiseLike<T>` (or a union with one). */
function isPromiseType(type) {
  if (type.isUnion()) return type.types.some(isPromiseType);
  const name = type.getSymbol()?.name;
  return name === 'Promise' || name === 'PromiseLike';
}

/** Reads a field initializer: an expression without `this` and without locals. */
export function compileInitializer({ program, checker }, expression, bag) {
  const compiler = new Compiler(program, checker, null, { async: false, route: false, returnsPromise: false });
  return compiler.run(bag, () => compiler.expression(expression));
}

class Compiler {
  constructor(program, checker, owner, fn) {
    this.program = program;
    this.checker = checker;
    this.owner = owner;
    this.fn = fn;
    /** symbol -> { name, depth } */
    this.locals = new Map();
    /** How many arrow functions deep the code being read is. */
    this.depth = 0;
    /** The expression being read may be the promise of an async method. */
    this.promiseOk = false;
  }

  run(bag, read) {
    try {
      return read();
    } catch (error) {
      if (!(error instanceof Unsupported)) throw error;
      bag.at(error.node, Code.HANDLER_BODY, error.message, error.help ? { help: error.help } : undefined);
      return null;
    }
  }

  declare(symbol, name) {
    this.locals.set(symbol, { name, depth: this.depth });
  }

  statements(list) {
    return list.flatMap((statement) => this.statement(statement));
  }

  /** A statement as zero or more IR statements. */
  statement(node) {
    if (ts.isEmptyStatement(node)) return [];
    if (ts.isBlock(node)) return [{ kind: 'block', body: this.statements(node.statements) }];
    if (ts.isReturnStatement(node)) {
      if (!node.expression) return [{ kind: 'return', value: null }];
      // Nest awaits what a route handler returns, and so does whoever awaits an async
      // method (or calls a method typed to return a promise): they may return a promise.
      this.promiseOk = this.fn.returnsPromise;
      return [{ kind: 'return', value: this.expression(node.expression) }];
    }
    if (ts.isIfStatement(node)) {
      return [
        {
          kind: 'if',
          test: this.expression(node.expression),
          then: this.branch(node.thenStatement),
          otherwise: node.elseStatement ? this.branch(node.elseStatement) : [],
        },
      ];
    }
    if (ts.isVariableStatement(node)) return this.variables(node);
    if (ts.isThrowStatement(node)) return [this.throwStatement(node)];
    if (ts.isExpressionStatement(node)) return [{ kind: 'expression', value: this.expression(node.expression) }];
    throw new Unsupported(node, `${describeStatement(node)} statements are not supported yet`, SUBSET_HELP);
  }

  branch(node) {
    return ts.isBlock(node) ? this.statements(node.statements) : this.statement(node);
  }

  variables(node) {
    const flags = node.declarationList.flags;
    const kind = flags & ts.NodeFlags.Const ? 'const' : flags & ts.NodeFlags.Let ? 'let' : null;
    if (!kind) throw new Unsupported(node, 'only `const` and `let` declarations are supported', SUBSET_HELP);
    return node.declarationList.declarations.map((declaration) => {
      if (!ts.isIdentifier(declaration.name)) {
        throw new Unsupported(declaration.name, 'destructuring is not supported yet');
      }
      if (kind === 'const' && !declaration.initializer) {
        throw new Unsupported(declaration, 'a `const` needs an initializer');
      }
      const name = asciiName(declaration.name);
      const value = declaration.initializer ? this.expression(declaration.initializer) : null;
      this.declare(resolveSymbol(this.checker, declaration.name), name);
      return kind === 'const' ? { kind, name, value } : { kind, name, value };
    });
  }

  throwStatement(node) {
    const thrown = unwrap(node.expression);
    if (!ts.isNewExpression(thrown) || !ts.isIdentifier(thrown.expression)) {
      throw new Unsupported(node.expression, 'only `throw new <HttpException class>(...)` is supported yet', THROW_HELP);
    }
    const exported = packageExport(this.checker, thrown.expression, ['@nestjs/common']);
    if (!exported || !this.isHttpException(thrown.expression)) {
      throw new Unsupported(thrown.expression, `\`${thrown.expression.text}\` is not an HttpException of @nestjs/common`, THROW_HELP);
    }
    const args = [...(thrown.arguments ?? [])];
    for (const arg of args) {
      if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported');
    }
    let status = null;
    if (exported.name === 'HttpException') {
      if (args.length < 2 || args.length > 3) {
        throw new Unsupported(thrown, '`new HttpException()` takes a response, a status and optional options');
      }
      status = constantStatus(this.checker, args[1]);
      if (status === null) {
        throw new Unsupported(args[1], 'the status of `new HttpException()` must be a number between 200 and 599 or an `HttpStatus` member');
      }
    } else if (args.length > 2) {
      throw new Unsupported(thrown, `\`new ${exported.name}()\` takes at most two arguments`);
    }
    // HttpException's status is a constant, passed on as its value.
    const values = args.map((arg, i) => (status !== null && i === 1 ? { kind: 'number', value: String(status) } : this.expression(arg)));
    return { kind: 'throw', exception: exported.name, args: values, status };
  }

  /** The class is HttpException or extends it (as declared in @nestjs/common). */
  isHttpException(identifier) {
    const type = this.checker.getTypeAtLocation(identifier);
    const construct = type.getConstructSignatures()[0];
    if (!construct) return false;
    for (let instance = construct.getReturnType(); instance; ) {
      const symbol = instance.getSymbol();
      if (symbol?.name === 'HttpException' && symbol.declarations?.[0]?.getSourceFile().fileName.includes('/@nestjs/common/')) {
        return true;
      }
      instance = instance.isClassOrInterface() ? this.checker.getBaseTypes(instance)[0] : undefined;
    }
    return false;
  }

  expression(node) {
    node = unwrap(node);
    const promiseOk = this.promiseOk;
    this.promiseOk = false;
    if (!promiseOk && !ts.isAwaitExpression(node) && isPromiseType(this.checker.getTypeAtLocation(node))) {
      const method = this.calledAsyncMethod(node);
      throw new Unsupported(
        node,
        method ? `\`${method}\` is async: its promise must be awaited or returned here` : 'this promise must be awaited or returned here',
        PROMISE_HELP,
      );
    }
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return this.string(node, node.text);
    if (ts.isNumericLiteral(node)) return { kind: 'number', value: String(Number(node.text)) };
    if (ts.isBigIntLiteral(node)) throw new Unsupported(node, 'BigInt values cannot be serialized by Nest');
    switch (node.kind) {
      case ts.SyntaxKind.TrueKeyword:
        return { kind: 'bool', value: true };
      case ts.SyntaxKind.FalseKeyword:
        return { kind: 'bool', value: false };
      case ts.SyntaxKind.NullKeyword:
        return { kind: 'null' };
      case ts.SyntaxKind.ThisKeyword:
        throw new Unsupported(node, this.owner ? THIS_USE : '`this` is not supported here', this.owner ? THIS_HELP : undefined);
    }
    if (ts.isIdentifier(node)) return this.identifier(node);
    if (ts.isPropertyAccessExpression(node)) return this.member(node);
    if (ts.isElementAccessExpression(node)) return this.element(node);
    if (ts.isTemplateExpression(node)) {
      return {
        kind: 'template',
        quasis: [this.cooked(node.head), ...node.templateSpans.map((span) => this.cooked(span.literal))],
        values: node.templateSpans.map((span) => this.expression(span.expression)),
      };
    }
    if (ts.isBinaryExpression(node)) {
      const assignment = ASSIGNMENT.get(node.operatorToken.kind);
      if (assignment) {
        return { kind: 'assign', target: this.target(node.left), op: assignment, value: this.expression(node.right) };
      }
      const operator = BINARY.get(node.operatorToken.kind);
      if (!operator) {
        throw new Unsupported(node.operatorToken, `the \`${node.operatorToken.getText()}\` operator is not supported yet`, SUBSET_HELP);
      }
      const [kind, op] = operator;
      return { kind, op, left: this.expression(node.left), right: this.expression(node.right) };
    }
    if (ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) {
      const update = UPDATE.get(node.operator);
      if (update) {
        return { kind: 'update', target: this.target(node.operand), op: update, prefix: ts.isPrefixUnaryExpression(node) };
      }
      const op = ts.isPrefixUnaryExpression(node) ? UNARY.get(node.operator) : null;
      if (!op) throw new Unsupported(node, `the \`${ts.tokenToString(node.operator)}\` operator is not supported yet`, SUBSET_HELP);
      return { kind: 'unary', op, operand: this.expression(node.operand) };
    }
    if (ts.isConditionalExpression(node)) {
      return {
        kind: 'conditional',
        test: this.expression(node.condition),
        then: this.expression(node.whenTrue),
        otherwise: this.expression(node.whenFalse),
      };
    }
    if (ts.isArrayLiteralExpression(node)) {
      return {
        kind: 'array',
        items: node.elements.map((element) => {
          if (ts.isSpreadElement(element) || ts.isOmittedExpression(element)) {
            throw new Unsupported(element, 'spread elements and holes in arrays are not supported yet');
          }
          return this.expression(element);
        }),
      };
    }
    if (ts.isObjectLiteralExpression(node)) return this.object(node);
    if (ts.isCallExpression(node)) return this.call(node);
    if (ts.isAwaitExpression(node)) {
      // A real `await`: the runtime's microtask queue resumes the method in V8's order
      // (crates/nest-ultrafast-runtime/src/js/promise.rs).
      this.promiseOk = true;
      return { kind: 'await', value: this.expression(node.expression) };
    }
    if (ts.isNewExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === 'Promise') {
      throw new Unsupported(node, '`new Promise()` is not supported yet', PROMISE_HELP);
    }
    if (ts.isArrowFunction(node) || ts.isFunctionExpression(node)) {
      throw new Unsupported(node, 'functions are supported only as the callback of `find`, `findIndex`, `filter` and `map`', SUBSET_HELP);
    }
    throw new Unsupported(node, 'this expression is not supported yet', SUBSET_HELP);
  }

  string(node, text) {
    if (/[\ud800-\udbff](?![\udc00-\udfff])|(?<![\ud800-\udbff])[\udc00-\udfff]/.test(text)) {
      throw new Unsupported(node, 'strings with lone surrogates are not supported');
    }
    return { kind: 'string', value: text };
  }

  cooked(literal) {
    if (literal.text === undefined) throw new Unsupported(literal, 'invalid escape sequence in a template literal');
    return this.string(literal, literal.text).value;
  }

  identifier(node) {
    const symbol = resolveSymbol(this.checker, node);
    if (this.locals.has(symbol)) return { kind: 'local', name: this.locals.get(symbol).name };
    if (this.isGlobal(symbol)) {
      if (node.text === 'undefined') return { kind: 'undefined' };
      if (node.text === 'NaN') return { kind: 'number', value: 'NaN' };
      if (node.text === 'Infinity') return { kind: 'number', value: 'Infinity' };
    }
    if (node.text === 'undefined' && symbol && !symbol.declarations?.length) return { kind: 'undefined' };
    throw new Unsupported(node, `\`${node.text}\` is not a parameter or a local of this method`, SUBSET_HELP);
  }

  /** Node's global `console` (declared by @types/node, and by the DOM library if loaded). */
  isGlobalConsole(symbol) {
    return (symbol?.declarations ?? []).some((declaration) => {
      const file = declaration.getSourceFile();
      return this.program.isSourceFileDefaultLibrary(file) || file.fileName.includes('/node_modules/@types/node/');
    });
  }

  /** Declared by the TypeScript default library (`NaN`, `String`, `JSON`, ...). */
  isGlobal(symbol) {
    const declaration = symbol?.declarations?.[0];
    return Boolean(declaration && this.program.isSourceFileDefaultLibrary(declaration.getSourceFile()));
  }

  member(node) {
    if (node.questionDotToken) throw new Unsupported(node, 'optional chaining is not supported yet', SUBSET_HELP);
    if (!ts.isIdentifier(node.name)) throw new Unsupported(node.name, 'private names are not supported');
    if (isThis(node.expression)) return this.thisMember(node, node.name.text);
    return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(node.name, node.name.text) };
  }

  element(node) {
    if (node.questionDotToken) throw new Unsupported(node, 'optional chaining is not supported yet', SUBSET_HELP);
    if (isThis(node.expression)) throw new Unsupported(node, THIS_USE, THIS_HELP);
    const property = this.constantKey(node.argumentExpression);
    return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(node.argumentExpression, property) };
  }

  constantKey(node) {
    const key = unwrap(node);
    if (ts.isStringLiteral(key) || ts.isNoSubstitutionTemplateLiteral(key)) return key.text;
    if (ts.isNumericLiteral(key)) return String(Number(key.text));
    throw new Unsupported(key, 'only constant keys are supported in `object[key]` yet', SUBSET_HELP);
  }

  /** `this.name` read as a value: a field. */
  thisMember(node, name) {
    const owner = this.owner;
    if (!owner) throw new Unsupported(node, '`this` is not supported here');
    if (owner.fields.has(name)) return { kind: 'field', name };
    if (owner.deps.has(name)) {
      throw new Unsupported(node, `\`this.${name}\` is an injected provider: only its methods can be called (\`this.${name}.method()\`)`, THIS_HELP);
    }
    if (owner.methods.has(name)) throw new Unsupported(node, `\`this.${name}\` can only be called`, THIS_HELP);
    throw new Unsupported(node, `\`${name}\` is not a field of \`${owner.name}\``, THIS_HELP);
  }

  propertyName(node, name) {
    if (INHERITED_NAMES.has(name) || name === '__proto__') {
      throw new Unsupported(node, `\`${name}\` is inherited from a JavaScript prototype; reading it is not supported`);
    }
    return name;
  }

  /** What an assignment or `++`/`--` writes to. */
  target(node) {
    node = unwrap(node);
    if (ts.isIdentifier(node)) {
      const local = this.locals.get(resolveSymbol(this.checker, node));
      if (!local) throw new Unsupported(node, `\`${node.text}\` is not a parameter or a local of this method`, SUBSET_HELP);
      if (local.depth < this.depth) {
        throw new Unsupported(node, 'assigning a variable of the enclosing method inside a callback is not supported yet', SUBSET_HELP);
      }
      return { kind: 'local', name: local.name };
    }
    if (ts.isPropertyAccessExpression(node) && !node.questionDotToken && ts.isIdentifier(node.name)) {
      if (isThis(node.expression)) {
        const name = node.name.text;
        if (!this.owner?.fields.has(name)) this.thisMember(node, name);
        return { kind: 'field', name };
      }
      return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(node.name, node.name.text) };
    }
    if (ts.isElementAccessExpression(node) && !node.questionDotToken && !isThis(node.expression)) {
      const property = this.constantKey(node.argumentExpression);
      return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(node.argumentExpression, property) };
    }
    throw new Unsupported(node, 'only variables, `this.field` and `object.property` can be assigned', SUBSET_HELP);
  }

  object(node) {
    const properties = [];
    for (const property of node.properties) {
      if (ts.isShorthandPropertyAssignment(property)) {
        if (property.objectAssignmentInitializer) throw new Unsupported(property, 'this property is not supported');
        // `{ id }`: the value is the variable `id`, not the property symbol.
        const symbol = this.checker.getShorthandAssignmentValueSymbol(property);
        const value = this.locals.has(symbol) ? { kind: 'local', name: this.locals.get(symbol).name } : this.identifier(property.name);
        properties.push({ kind: 'property', key: this.objectKey(property.name, property.name.text), value });
      } else if (ts.isPropertyAssignment(property)) {
        const name = property.name;
        let key;
        if (ts.isIdentifier(name) || ts.isStringLiteral(name) || ts.isNoSubstitutionTemplateLiteral(name)) key = name.text;
        else if (ts.isNumericLiteral(name)) key = String(Number(name.text));
        else throw new Unsupported(name, 'computed and private property names are not supported yet');
        properties.push({ kind: 'property', key: this.objectKey(name, key), value: this.expression(property.initializer) });
      } else if (ts.isSpreadAssignment(property)) {
        properties.push({ kind: 'spread', value: this.expression(property.expression) });
      } else {
        throw new Unsupported(property, 'only `key: value`, shorthand and spread properties are supported in object literals yet');
      }
    }
    return { kind: 'object', properties };
  }

  objectKey(node, key) {
    if (key === '__proto__') throw new Unsupported(node, '`__proto__` keys are not supported');
    return this.string(node, key).value;
  }

  call(node) {
    if (node.questionDotToken) throw new Unsupported(node, 'optional calls are not supported');
    for (const arg of node.arguments) {
      if (ts.isSpreadElement(arg)) throw new Unsupported(arg, 'spread arguments are not supported yet');
    }
    const callee = unwrap(node.expression);
    if (ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.name) && !callee.questionDotToken) {
      const name = callee.name.text;
      const receiver = unwrap(callee.expression);
      // `this.method(...)`
      if (isThis(receiver) && this.owner?.methods.has(name)) {
        return this.methodCall(node, { kind: 'this' }, this.owner.declaration, this.owner.methods.get(name));
      }
      // `this.dependency.method(...)`
      if (ts.isPropertyAccessExpression(receiver) && isThis(receiver.expression) && ts.isIdentifier(receiver.name)) {
        const dependency = receiver.name.text;
        if (this.owner?.deps.has(dependency)) {
          const target = this.owner.deps.get(dependency);
          const method = target && findMethod(target, name);
          if (!method) {
            throw new Unsupported(callee.name, `\`${name}\` is not a method of \`${target?.name?.text ?? dependency}\` that can be called here`, THIS_HELP);
          }
          return this.methodCall(node, { kind: 'dependency', name: dependency }, target, method);
        }
      }
      // `array.push(...)`, `array.find((x) => ...)`, ...
      if (ARRAY_METHODS.has(name) && this.isArray(receiver)) return this.arrayCall(node, callee, name);
      // `Promise.resolve(x)`, `Promise.all(array)`
      if (ts.isIdentifier(receiver) && receiver.text === 'Promise' && this.isGlobal(resolveSymbol(this.checker, receiver))) {
        return this.promiseCall(node, name);
      }
      // `console.log(...)`
      if (ts.isIdentifier(receiver) && receiver.text === 'console' && this.isGlobalConsole(resolveSymbol(this.checker, receiver))) {
        if (!CONSOLE_METHODS.has(name)) throw new Unsupported(node, `\`console.${name}()\` is not supported yet`, SUBSET_HELP);
        return { kind: 'call', callee: `console.${name}`, args: node.arguments.map((arg) => this.expression(arg)) };
      }
      if (['then', 'catch', 'finally'].includes(name) && isPromiseType(this.checker.getTypeAtLocation(receiver))) {
        throw new Unsupported(callee.name, `\`.${name}()\` is not supported: write \`await\` instead`, PROMISE_HELP);
      }
    }
    let name = null;
    if (ts.isIdentifier(callee) && ['String', 'Number'].includes(callee.text) && this.isGlobal(resolveSymbol(this.checker, callee))) {
      name = callee.text;
    } else if (
      ts.isPropertyAccessExpression(callee) &&
      ts.isIdentifier(callee.expression) &&
      callee.expression.text === 'JSON' &&
      callee.name.text === 'stringify' &&
      this.isGlobal(resolveSymbol(this.checker, callee.expression))
    ) {
      name = 'JSON.stringify';
    }
    if (!name) throw new Unsupported(node, 'this call is not supported yet', SUBSET_HELP);
    if (node.arguments.length > 1) {
      throw new Unsupported(node, `only \`${name}(value)\` with one argument is supported`);
    }
    return { kind: 'call', callee: name, args: node.arguments.map((arg) => this.expression(arg)) };
  }

  /** `Promise.resolve(x)` (`x` may be a promise) or `Promise.all(array)`. */
  promiseCall(node, name) {
    const args = [...node.arguments];
    if (name === 'resolve') {
      if (args.length > 1) throw new Unsupported(node, 'only `Promise.resolve(value)` with one argument is supported');
      this.promiseOk = true;
      return { kind: 'call', callee: 'Promise.resolve', args: args.map((arg) => this.expression(arg)) };
    }
    if (name === 'all') {
      if (args.length !== 1) throw new Unsupported(node, '`Promise.all()` takes one array here', PROMISE_HELP);
      return { kind: 'call', callee: 'Promise.all', args: [this.promiseArray(args[0])] };
    }
    throw new Unsupported(node, `\`Promise.${name}()\` is not supported yet`, PROMISE_HELP);
  }

  /** The argument of `Promise.all`: an array literal or `array.map(callback)` of promises. */
  promiseArray(node) {
    node = unwrap(node);
    if (ts.isArrayLiteralExpression(node)) {
      return {
        kind: 'array',
        items: node.elements.map((element) => {
          if (ts.isSpreadElement(element) || ts.isOmittedExpression(element)) {
            throw new Unsupported(element, 'spread elements and holes in arrays are not supported yet');
          }
          this.promiseOk = true;
          return this.expression(element);
        }),
      };
    }
    const callee = ts.isCallExpression(node) ? unwrap(node.expression) : null;
    if (
      callee &&
      !node.questionDotToken &&
      ts.isPropertyAccessExpression(callee) &&
      ts.isIdentifier(callee.name) &&
      callee.name.text === 'map' &&
      this.isArray(unwrap(callee.expression))
    ) {
      return this.arrayCall(node, callee, 'map', { promiseCallback: true });
    }
    if (!this.isArray(node)) throw new Unsupported(node, '`Promise.all()` takes an array here', PROMISE_HELP);
    return this.expression(node);
  }

  /** The name of the async method of the application that `node` calls, if it is one. */
  calledAsyncMethod(node) {
    if (!ts.isCallExpression(node)) return null;
    const declaration = this.checker.getResolvedSignature(node)?.getDeclaration();
    return declaration && ts.isMethodDeclaration(declaration) && isAsync(declaration) ? declaration.name.getText() : null;
  }

  /** A call of a method of the application. */
  methodCall(node, receiver, targetClass, method) {
    return {
      kind: 'methodCall',
      receiver,
      class: this.owner.idOf(targetClass),
      method: method.name.text,
      args: node.arguments.map((arg) => this.expression(arg)),
    };
  }

  isArray(expression) {
    const type = this.checker.getTypeAtLocation(expression);
    return this.checker.isArrayType(type) || this.checker.isTupleType(type);
  }

  arrayCall(node, callee, method, { promiseCallback = false } = {}) {
    const object = this.expression(callee.expression);
    let args;
    if (method === 'push') {
      args = node.arguments.map((arg) => this.expression(arg));
    } else {
      const [callback, ...rest] = node.arguments;
      if (!callback || rest.length > 0 || !ts.isArrowFunction(unwrap(callback))) {
        throw new Unsupported(node, `\`${method}()\` takes one arrow function here`, SUBSET_HELP);
      }
      args = [this.arrow(unwrap(callback), promiseCallback)];
    }
    return { kind: 'arrayCall', method, object, args, callee: callee.getText() };
  }

  /**
   * `(item, index, array) => expression` or `=> { statements }`. The callback of
   * `Promise.all(array.map(...))` may return a promise.
   */
  arrow(node, promiseCallback = false) {
    if ((ts.getModifiers(node) ?? []).length > 0) throw new Unsupported(node, 'async callbacks are not supported yet', PROMISE_HELP);
    if (node.parameters.length > 3) throw new Unsupported(node.parameters[3], 'a callback takes at most three parameters here');
    const saved = { fn: this.fn, depth: this.depth };
    this.fn = { async: false, route: false, returnsPromise: promiseCallback };
    this.depth += 1;
    try {
      const params = node.parameters.map((parameter) => {
        if (!ts.isIdentifier(parameter.name) || parameter.dotDotDotToken || parameter.initializer) {
          throw new Unsupported(parameter, 'callback parameters must be plain names here');
        }
        const name = asciiName(parameter.name);
        this.declare(resolveSymbol(this.checker, parameter.name), name);
        return name;
      });
      let body;
      if (ts.isBlock(node.body)) {
        body = this.statements(node.body.statements);
      } else {
        this.promiseOk = promiseCallback;
        body = [{ kind: 'return', value: this.expression(node.body) }];
      }
      return { kind: 'arrow', params, body };
    } finally {
      this.fn = saved.fn;
      this.depth = saved.depth;
    }
  }
}

/** A method of `classDeclaration` with a body, by name. */
export function findMethod(classDeclaration, name) {
  return classDeclaration.members.find(
    (member) =>
      ts.isMethodDeclaration(member) &&
      member.body &&
      ts.isIdentifier(member.name) &&
      member.name.text === name &&
      !(ts.getModifiers(member) ?? []).some((m) => m.kind === ts.SyntaxKind.StaticKeyword),
  );
}

const SUBSET_HELP =
  'nest-ultrafast translates `const`/`let`, `if`/`else`, `return`, `throw new <HttpException>()`, literals, templates, property reads and assignments, arithmetic and comparisons, `this.field`, `this.method()`, `this.provider.method()`, `await`, `push`/`find`/`findIndex`/`filter`/`map` on arrays, `String()`, `Number()`, `JSON.stringify()`, `Promise.resolve()`, `Promise.all()` and `console.log()`';
const PROMISE_HELP =
  'a promise can be awaited, returned (from an async method, a method typed to return a promise, or a route handler), or passed to `Promise.all([...])`/`Promise.resolve()`; a promise left alone may reject unhandled, which crashes Node and which nest-ultrafast does not reproduce';
const THIS_USE = '`this` can only be used as `this.field`, `this.method()` or `this.provider.method()`';
const THIS_HELP = 'M2 translates class fields, method calls on `this` and method calls on injected providers';
const THROW_HELP = 'throw one of the HttpException classes of @nestjs/common, for example `throw new NotFoundException()`';

function isThis(node) {
  return unwrap(node).kind === ts.SyntaxKind.ThisKeyword;
}

/** An ASCII identifier, as the generated Rust names it after it. */
function asciiName(identifier) {
  if (!/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(identifier.text)) {
    throw new Unsupported(identifier, 'non-ASCII identifiers are not supported yet');
  }
  return identifier.text;
}

export function parameterName(identifier) {
  return /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(identifier.text) ? identifier.text : null;
}

/** A status code from a number literal or an `HttpStatus` member, between 200 and 599. */
export function constantStatus(checker, node) {
  node = unwrap(node);
  let value = null;
  if (ts.isNumericLiteral(node)) value = Number(node.text);
  else if (ts.isPropertyAccessExpression(node) || ts.isElementAccessExpression(node)) {
    // An enum member such as `HttpStatus.NO_CONTENT`; an ambient enum's value is read
    // from the member's declaration.
    const symbol = resolveSymbol(checker, ts.isPropertyAccessExpression(node) ? node.name : node.argumentExpression);
    const declaration = symbol?.declarations?.[0];
    if (symbol && symbol.flags & ts.SymbolFlags.EnumMember && declaration) value = checker.getConstantValue(declaration) ?? null;
  }
  return Number.isInteger(value) && value >= 200 && value <= 599 ? value : null;
}

function unwrap(node) {
  while (
    ts.isParenthesizedExpression(node) ||
    ts.isAsExpression(node) ||
    ts.isSatisfiesExpression(node) ||
    ts.isTypeAssertionExpression(node) ||
    ts.isNonNullExpression(node)
  ) {
    node = node.expression;
  }
  return node;
}

const STATEMENT_NAMES = new Map([
  [ts.SyntaxKind.ForStatement, 'for'],
  [ts.SyntaxKind.ForOfStatement, 'for...of'],
  [ts.SyntaxKind.ForInStatement, 'for...in'],
  [ts.SyntaxKind.WhileStatement, 'while'],
  [ts.SyntaxKind.DoStatement, 'do...while'],
  [ts.SyntaxKind.SwitchStatement, 'switch'],
  [ts.SyntaxKind.TryStatement, 'try'],
  [ts.SyntaxKind.LabeledStatement, 'labeled'],
  [ts.SyntaxKind.BreakStatement, 'break'],
  [ts.SyntaxKind.ContinueStatement, 'continue'],
  [ts.SyntaxKind.FunctionDeclaration, 'function declaration'],
  [ts.SyntaxKind.ClassDeclaration, 'class declaration'],
]);

function describeStatement(node) {
  if (ts.isForOfStatement(node) && node.awaitModifier) return '`for await...of`';
  const name = STATEMENT_NAMES.get(node.kind);
  return name ? `\`${name}\`` : 'these';
}
