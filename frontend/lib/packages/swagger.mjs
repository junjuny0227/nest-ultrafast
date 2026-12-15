// @nestjs/swagger: its OpenAPI decorators, which only record metadata.
//
// Each decorator accepted here was read in the package's source (dist/decorators/*.js,
// 12.1.3): it calls `Reflect.defineMetadata()` under a `swagger/` key on the class, the
// prototype or the method, and returns the target or the descriptor it was given (or
// nothing), so it never replaces a class or a method. Nothing registers a route, and no
// key is one Nest, class-validator or class-transformer reads (`createPropertyDecorator`
// reads `design:type` and a class's `_OPENAPI_METADATA_FACTORY()`; neither is written).
// Only `SwaggerModule.createDocument()` reads the metadata, and serving the document is
// not reproduced: `SwaggerModule` and `DocumentBuilder` in main.ts are NU0006. So the
// build leaves these decorators out; what remains is what Node does when the class is
// defined: the decorator's arguments are evaluated (they must only read values that exist
// then, `loadTimeProblem` in ./values.mjs) and the decorator function runs, which throws
// or logs for a few argument shapes that the readers below reject:
//
// - `@ApiTags(tag)` reads `tag.name` of a non-string and logs a warning for `parent`/`kind`;
// - `@ApiExtension(key)` throws unless `key` starts with `x-`;
// - `@ApiResponse(options)` writes `type`, `isArray` and `description` into `options`, so it
//   takes an object literal (a shared object would change for the code that reads it);
// - `@ApiParam`/`@ApiQuery`/`@ApiBody`/`@ApiHeader` read `options.x` and call a function
//   `enum` right away (`getEnumValues`), so they take an object literal with no function
//   `enum`;
// - method-only decorators (`createMethodDecorator`) throw on a class (no descriptor).
//
// Not accepted: `@ApiLink()` and `@ApiDefaultGetter()` (they read `.prototype` of an
// argument and write metadata on another class), the mapped types (`PartialType` and the
// others create classes at run time and copy class-validator/class-transformer metadata),
// and the CLI plugin of `nest build` (index.mjs `checkSwaggerPlugin`).

import { Problem, literal, unwrap } from './values.mjs';
import ts from 'typescript';

/** Where a decorator may be: `class`, `method`, `property` (a field) or `accessor`. */
const CLASS_OR_METHOD = ['class', 'method'];
// `createPropertyDecorator` only reads `target` and the key: on a method too.
const PROPERTY = ['property', 'accessor', 'method'];

/** Plain decorators: every argument only has to be evaluable at load. */
const plain = (on) => ({ on, read: readArguments });
/** Decorators whose first argument is an options object they read (and may write). */
const options = (on, { enumCalled = false, required = true } = {}) => ({ on, read: (context, args, node) => readOptions(context, args, node, { enumCalled, required }) });

const RESPONSES = [
  'Continue', 'SwitchingProtocols', 'Processing', 'Earlyhints', 'Ok', 'Created', 'Accepted', 'NonAuthoritativeInformation', 'NoContent', 'ResetContent',
  'PartialContent', 'Ambiguous', 'MovedPermanently', 'Found', 'SeeOther', 'NotModified', 'TemporaryRedirect', 'PermanentRedirect', 'BadRequest', 'Unauthorized',
  'PaymentRequired', 'Forbidden', 'NotFound', 'MethodNotAllowed', 'NotAcceptable', 'ProxyAuthenticationRequired', 'RequestTimeout', 'Conflict', 'Gone',
  'LengthRequired', 'PreconditionFailed', 'PayloadTooLarge', 'UriTooLong', 'UnsupportedMediaType', 'RequestedRangeNotSatisfiable', 'ExpectationFailed',
  'IAmATeapot', 'Misdirected', 'UnprocessableEntity', 'FailedDependency', 'PreconditionRequired', 'TooManyRequests', 'InternalServerError', 'NotImplemented',
  'BadGateway', 'ServiceUnavailable', 'GatewayTimeout', 'HttpVersionNotSupported',
];

const inert = {
  // createMixedDecorator / createClassDecorator / own class-or-method decorators
  ApiTags: { on: CLASS_OR_METHOD, read: readTags },
  ApiConsumes: plain(CLASS_OR_METHOD),
  ApiProduces: plain(CLASS_OR_METHOD),
  ApiCallbacks: plain(CLASS_OR_METHOD),
  ApiExtraModels: plain(CLASS_OR_METHOD),
  ApiSecurity: plain(CLASS_OR_METHOD),
  ApiBearerAuth: plain(CLASS_OR_METHOD),
  ApiBasicAuth: plain(CLASS_OR_METHOD),
  ApiCookieAuth: plain(CLASS_OR_METHOD),
  ApiOAuth2: plain(CLASS_OR_METHOD),
  ApiExtension: { on: CLASS_OR_METHOD, read: readExtension },
  ApiExcludeController: plain(['class']),
  ApiSchema: plain(['class']),
  // createMethodDecorator: `descriptor.value`, a TypeError on a class
  ApiOperation: plain(['method']),
  ApiExcludeEndpoint: plain(['method']),
  ApiIncludeEndpoint: plain(['method']),
  ApiWebhook: plain(['method']),
  // ApiResponse writes into its options; the shortcuts spread theirs into a new object.
  ApiResponse: options(CLASS_OR_METHOD),
  ApiDefaultResponse: plain(CLASS_OR_METHOD),
  ...Object.fromEntries(RESPONSES.map((name) => [`Api${name}Response`, plain(CLASS_OR_METHOD)])),
  // createParamDecorator: on a method, or on a class for each of its route handlers
  ApiParam: options(CLASS_OR_METHOD, { enumCalled: true }),
  ApiQuery: options(CLASS_OR_METHOD, { enumCalled: true }),
  ApiBody: options(CLASS_OR_METHOD, { enumCalled: true }),
  ApiHeader: options(CLASS_OR_METHOD, { enumCalled: true }),
  ApiHeaders: { on: CLASS_OR_METHOD, read: readHeaders },
  // createPropertyDecorator (a function `enum` is wrapped, not called)
  ApiProperty: plain(PROPERTY),
  ApiPropertyOptional: plain(PROPERTY),
  ApiResponseProperty: plain(PROPERTY),
  ApiHideProperty: plain(PROPERTY),
};

export default {
  specifier: '@nestjs/swagger',
  versions: ['>=12.1.3 <13.0.0'],
  help: 'nest-ultrafast accepts the decorators of @nestjs/swagger that only record OpenAPI metadata (`@ApiTags`, `@ApiOperation`, `@ApiResponse` and its shortcuts, `@ApiProperty`, `@ApiParam`, `@ApiQuery`, `@ApiBody`, `@ApiHeader`, `@ApiBearerAuth`, `@ApiExcludeEndpoint`, `@ApiExtraModels` and the like) on controllers, route handlers and the fields of DTOs and classes created with `new`, with arguments that only read values that exist when the class is defined; it does not serve the document (`SwaggerModule`)',
  // Swagger's helpers that only compute a string or an object from their arguments.
  topLevel: ['getSchemaPath', 'refs'],
  // Decorators that only record metadata no request reads (index.mjs `checkInertDecorators`).
  inert,
  // The metadata keys these decorators write, which the build does not record.
  metadataKeyPrefix: 'swagger/',
  allowCall,
};

/** `getSchemaPath(X)` and `refs(...)` of the package: they only read their arguments. */
function allowCall(project, call) {
  const callee = unwrap(call.expression);
  const symbol = project.checker.getSymbolAtLocation(ts.isPropertyAccessExpression(callee) ? callee.name : callee);
  const resolved = symbol && symbol.flags & ts.SymbolFlags.Alias ? project.checker.getAliasedSymbol(symbol) : symbol;
  const file = resolved?.declarations?.[0]?.getSourceFile().fileName.split('\\').join('/') ?? '';
  if (file.includes('/node_modules/@nestjs/swagger/') && ['getSchemaPath', 'refs'].includes(resolved.name)) return true;
  // `Object.values(Role)`, `Object.keys(Role)`: own enumerable properties of a value that exists.
  return (
    ts.isPropertyAccessExpression(callee) &&
    ts.isIdentifier(callee.expression) &&
    callee.expression.text === 'Object' &&
    ['values', 'keys'].includes(callee.name.text) &&
    call.arguments.length === 1 &&
    isGlobalObject(project, callee.expression)
  );
}

function isGlobalObject(project, identifier) {
  const declaration = project.checker.getSymbolAtLocation(identifier)?.declarations?.[0];
  return Boolean(declaration?.getSourceFile().isDeclarationFile && declaration.getSourceFile().fileName.split('\\').join('/').includes('/typescript/lib/'));
}

function readArguments({ check }, args) {
  for (const arg of args) check(arg);
}

/** `@ApiTags('a', 'b')`: tag names. */
function readTags(context, args) {
  for (const arg of args) {
    const value = literal(context.project, arg);
    if (value instanceof Problem || typeof value !== 'string') {
      context.report(arg, '`@ApiTags()` takes tag names (strings) here: for an object, @nestjs/swagger reads `name` and warns about `parent` and `kind` when the class is defined');
      continue;
    }
    context.check(arg);
  }
}

/** `@ApiExtension('x-name', value)`: @nestjs/swagger throws for a key without `x-`. */
function readExtension(context, args, node) {
  const [key, ...rest] = args;
  const value = key && literal(context.project, key);
  if (!key || value instanceof Problem || typeof value !== 'string' || !value.startsWith('x-')) {
    context.report(key ?? node, '`@ApiExtension()` takes a key that starts with `x-` (a string literal) here: @nestjs/swagger throws when the class is defined otherwise');
    return;
  }
  context.check(key);
  for (const arg of rest) context.check(arg);
}

/** `@ApiHeaders([{ ... }, ...])`: an array literal of `@ApiHeader()` options. */
function readHeaders(context, args, node) {
  const [list, ...rest] = args;
  const array = list && unwrap(list);
  if (!array || !ts.isArrayLiteralExpression(array) || rest.length > 0) {
    context.report(list ?? node, '`@ApiHeaders()` takes an array literal of header options here');
    return;
  }
  for (const element of array.elements) readOptions(context, [element], element, { enumCalled: true, required: true });
}

/**
 * The options object of `@ApiResponse()`, `@ApiParam()`, `@ApiQuery()`, `@ApiBody()` or
 * `@ApiHeader()`: an object literal (they read its properties and `@ApiResponse()` writes
 * to it) whose `enum`, which the parameter decorators call if it is a function, is no
 * function.
 */
function readOptions(context, args, node, { enumCalled }) {
  const [first, ...rest] = args;
  const object = first && unwrap(first);
  if (!object || !ts.isObjectLiteralExpression(object)) {
    context.report(first ?? node, `\`@${context.name}()\` takes an object literal of options here: @nestjs/swagger reads its properties${context.name === 'ApiResponse' ? ' and writes `type`, `isArray` and `description` into it' : ''} when the class is defined`);
    return;
  }
  for (const property of object.properties) {
    if (ts.isSpreadAssignment(property)) {
      context.report(property, `\`@${context.name}()\` takes its options as properties here, without a spread`);
      return;
    }
    const name = property.name && (ts.isIdentifier(property.name) || ts.isStringLiteral(property.name)) ? property.name.text : null;
    if (enumCalled && name === 'enum' && ts.isPropertyAssignment(property)) {
      const value = unwrap(property.initializer);
      if (ts.isArrowFunction(value) || ts.isFunctionExpression(value)) {
        context.report(value, `a function \`enum\` of \`@${context.name}()\` is called when the class is defined; pass the enum itself here`);
        return;
      }
    }
  }
  context.check(first);
  for (const arg of rest) context.check(arg);
}
