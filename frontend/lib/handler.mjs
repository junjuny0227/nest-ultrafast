// Handler bodies: the supported JavaScript subset, read into IR statements and
// expressions (crates/nest-ultrafast-translate/src/ir.rs). Anything outside the subset is
// an NU0004 diagnostic at its location, never an approximation.
//
// The subset: `const`, `if`/`else`, blocks, `return`, `throw new <Nest HttpException>(...)`;
// literals, template literals, handler parameters and consts, property access with a
// constant key, `+`, `===`, `!==`, `&&`, `||`, `??`, `!`, unary `-`/`+`, `?:`, array and
// object literals, and the calls `String(x)`, `Number(x)` and `JSON.stringify(x)`.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { packageExport, resolveSymbol } from './symbols.mjs';

/**
 * Property names that some value a handler can hold inherits (`toString`,
 * `constructor`, `toUpperCase`, ...). The runtime only models own properties, so these
 * are rejected rather than read as `undefined`. `length` is modelled.
 */
export const INHERITED_NAMES = new Set(
  [Object.prototype, String.prototype, Array.prototype, Number.prototype, Boolean.prototype]
    .flatMap((prototype) => Object.getOwnPropertyNames(prototype))
    .filter((name) => name !== 'length'),
);

const BINARY = new Map([
  [ts.SyntaxKind.PlusToken, ['binary', '+']],
  [ts.SyntaxKind.EqualsEqualsEqualsToken, ['binary', '===']],
  [ts.SyntaxKind.ExclamationEqualsEqualsToken, ['binary', '!==']],
  [ts.SyntaxKind.AmpersandAmpersandToken, ['logical', '&&']],
  [ts.SyntaxKind.BarBarToken, ['logical', '||']],
  [ts.SyntaxKind.QuestionQuestionToken, ['logical', '??']],
]);

const UNARY = new Map([
  [ts.SyntaxKind.ExclamationToken, '!'],
  [ts.SyntaxKind.MinusToken, '-'],
  [ts.SyntaxKind.PlusToken, '+'],
]);

class Unsupported extends Error {
  constructor(node, message, help) {
    super(message);
    this.node = node;
    this.help = help;
  }
}

/**
 * Reads a handler body. `locals` maps the symbols of the handler's parameters to their
 * names. Returns the IR statements, or null after reporting diagnostics.
 */
export function compileHandler({ program, checker }, method, locals, bag) {
  if (method.asteriskToken) {
    bag.at(method, Code.HANDLER_BODY, 'generator handlers are not supported');
    return null;
  }
  const compiler = new Compiler(program, checker, new Map(locals));
  try {
    return compiler.statements(method.body?.statements ?? []);
  } catch (error) {
    if (!(error instanceof Unsupported)) throw error;
    bag.at(error.node, Code.HANDLER_BODY, error.message, error.help ? { help: error.help } : undefined);
    return null;
  }
}

class Compiler {
  constructor(program, checker, locals) {
    this.program = program;
    this.checker = checker;
    this.locals = locals;
  }

  statements(list) {
    return list.flatMap((statement) => this.statement(statement));
  }

  /** A statement as zero or more IR statements. */
  statement(node) {
    if (ts.isEmptyStatement(node)) return [];
    if (ts.isBlock(node)) return [{ kind: 'block', body: this.statements(node.statements) }];
    if (ts.isReturnStatement(node)) {
      return [{ kind: 'return', value: node.expression ? this.expression(node.expression) : null }];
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
    if (ts.isVariableStatement(node)) return this.constants(node);
    if (ts.isThrowStatement(node)) return [this.throwStatement(node)];
    throw new Unsupported(node, `${describeStatement(node)} statements are not supported yet`, SUBSET_HELP);
  }

  branch(node) {
    return ts.isBlock(node) ? this.statements(node.statements) : this.statement(node);
  }

  constants(node) {
    if (!(node.declarationList.flags & ts.NodeFlags.Const)) {
      throw new Unsupported(node, 'only `const` declarations are supported yet', SUBSET_HELP);
    }
    return node.declarationList.declarations.map((declaration) => {
      if (!ts.isIdentifier(declaration.name)) {
        throw new Unsupported(declaration.name, 'destructuring is not supported yet');
      }
      if (!declaration.initializer) {
        throw new Unsupported(declaration, 'a `const` needs an initializer');
      }
      const name = asciiName(declaration.name);
      const value = this.expression(declaration.initializer);
      this.locals.set(resolveSymbol(this.checker, declaration.name), name);
      return { kind: 'const', name, value };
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
    let type = this.checker.getTypeAtLocation(identifier);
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
        throw new Unsupported(node, '`this` is not supported yet', 'M1 translates handlers that use their parameters; providers come with dependency injection');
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
      const operator = BINARY.get(node.operatorToken.kind);
      if (!operator) {
        throw new Unsupported(node.operatorToken, `the \`${node.operatorToken.getText()}\` operator is not supported yet`, SUBSET_HELP);
      }
      const [kind, op] = operator;
      return { kind, op, left: this.expression(node.left), right: this.expression(node.right) };
    }
    if (ts.isPrefixUnaryExpression(node)) {
      const op = UNARY.get(node.operator);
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
    if (ts.isAwaitExpression(node)) throw new Unsupported(node, '`await` is not supported yet', SUBSET_HELP);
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
    if (this.locals.has(symbol)) return { kind: 'local', name: this.locals.get(symbol) };
    if (this.isGlobal(symbol)) {
      if (node.text === 'undefined') return { kind: 'undefined' };
      if (node.text === 'NaN') return { kind: 'number', value: 'NaN' };
      if (node.text === 'Infinity') return { kind: 'number', value: 'Infinity' };
    }
    if (node.text === 'undefined' && symbol && !symbol.declarations?.length) return { kind: 'undefined' };
    throw new Unsupported(node, `\`${node.text}\` is not a handler parameter or a \`const\` of the handler`, SUBSET_HELP);
  }

  /** Declared by the TypeScript default library (`NaN`, `String`, `JSON`, ...). */
  isGlobal(symbol) {
    const declaration = symbol?.declarations?.[0];
    return Boolean(declaration && this.program.isSourceFileDefaultLibrary(declaration.getSourceFile()));
  }

  member(node) {
    if (node.questionDotToken) throw new Unsupported(node, 'optional chaining is not supported yet', SUBSET_HELP);
    if (!ts.isIdentifier(node.name)) throw new Unsupported(node.name, 'private names are not supported');
    return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(node.name, node.name.text) };
  }

  element(node) {
    if (node.questionDotToken) throw new Unsupported(node, 'optional chaining is not supported yet', SUBSET_HELP);
    const key = unwrap(node.argumentExpression);
    let property;
    if (ts.isStringLiteral(key) || ts.isNoSubstitutionTemplateLiteral(key)) property = key.text;
    else if (ts.isNumericLiteral(key)) property = String(Number(key.text));
    else throw new Unsupported(key, 'only constant keys are supported in `object[key]` yet', SUBSET_HELP);
    return { kind: 'member', object: this.expression(node.expression), property: this.propertyName(key, property) };
  }

  propertyName(node, name) {
    if (INHERITED_NAMES.has(name)) {
      throw new Unsupported(node, `\`${name}\` is inherited from a JavaScript prototype; reading it is not supported`);
    }
    return name;
  }

  object(node) {
    const properties = [];
    for (const property of node.properties) {
      if (ts.isShorthandPropertyAssignment(property)) {
        if (property.objectAssignmentInitializer) throw new Unsupported(property, 'this property is not supported');
        // `{ id }`: the value is the variable `id`, not the property symbol.
        const symbol = this.checker.getShorthandAssignmentValueSymbol(property);
        const value = this.locals.has(symbol) ? { kind: 'local', name: this.locals.get(symbol) } : this.identifier(property.name);
        properties.push({ key: this.objectKey(property.name, property.name.text), value });
      } else if (ts.isPropertyAssignment(property)) {
        const name = property.name;
        let key;
        if (ts.isIdentifier(name) || ts.isStringLiteral(name) || ts.isNoSubstitutionTemplateLiteral(name)) key = name.text;
        else if (ts.isNumericLiteral(name)) key = String(Number(name.text));
        else throw new Unsupported(name, 'computed and private property names are not supported yet');
        properties.push({ key: this.objectKey(name, key), value: this.expression(property.initializer) });
      } else {
        throw new Unsupported(property, 'only `key: value` and shorthand properties are supported in object literals yet');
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
    const callee = unwrap(node.expression);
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
    if (!name) {
      // `this.service.method()` is about providers, not calls: report `this`.
      let root = callee;
      while (ts.isPropertyAccessExpression(root) || ts.isElementAccessExpression(root)) root = unwrap(root.expression);
      if (root.kind === ts.SyntaxKind.ThisKeyword) this.expression(root);
      throw new Unsupported(node, 'calls are not supported yet, except `String(x)`, `Number(x)` and `JSON.stringify(x)`', SUBSET_HELP);
    }
    if (node.arguments.length > 1 || node.arguments.some(ts.isSpreadElement)) {
      throw new Unsupported(node, `only \`${name}(value)\` with one argument is supported`);
    }
    return { kind: 'call', callee: name, args: node.arguments.map((arg) => this.expression(arg)) };
  }
}

const SUBSET_HELP =
  'M1 translates `const`, `if`/`else`, `return`, `throw new <HttpException>()`, literals, templates, property reads, `+`, `===`, `!==`, `&&`, `||`, `??`, `!`, `?:`, `String()`, `Number()` and `JSON.stringify()`';
const THROW_HELP = 'throw one of the HttpException classes of @nestjs/common, for example `throw new NotFoundException()`';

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
  [ts.SyntaxKind.ExpressionStatement, 'expression'],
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
  const name = STATEMENT_NAMES.get(node.kind);
  return name ? `\`${name}\`` : 'these';
}
