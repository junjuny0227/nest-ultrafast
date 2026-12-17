// @nestjs/swagger: its OpenAPI decorators, which only record metadata.
//
// Each decorator accepted here was read in the package's source (dist/decorators/*.js,
// 12.1.2 and 12.1.3): it calls `Reflect.defineMetadata()` under a `swagger/` key on the class, the
// prototype or the method, and returns the target or the descriptor it was given (or
// nothing), so it never replaces a class or a method. Nothing registers a route, and no
// key is one Nest, class-validator or class-transformer reads (`createPropertyDecorator`
// reads `design:type` and a class's `_OPENAPI_METADATA_FACTORY()`; neither is written).
// Only `SwaggerModule.createDocument()` reads the metadata, and the build runs it in Node
// (../swagger-capture.mjs, M16): the binary serves what it answered. So the build leaves
// these decorators out of the binary; what remains is what Node does when the class is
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
// and the CLI plugin of `nest build` with the swc builder (index.mjs
// `checkCompilerPlugins`; with the tsc builder the build emits what it adds).
//
// Between 12.1.2 and 12.1.3 the decorators changed only the metadata they record (enum
// arrays of `@ApiBody`/`@ApiQuery`/`@ApiParam`, nested array types of `@ApiProperty`,
// `@ApiExtension` on a class, `refs()` honouring `@ApiSchema({ name })`), which no request
// reads. What runs when a class is defined changed once: `getSchemaPath()` and `refs()`
// (versions.mjs `FIXED_IN.schemaPathReads`), refused under 12.1.2 where they throw.

import { Problem, literal, unwrap } from './values.mjs';
import { FIXED_IN, installedBefore, packageDirOf } from '../versions.mjs';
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

// Every decorator first refuses what throws under an older installed release.
for (const spec of Object.values(inert)) {
  const read = spec.read;
  spec.read = (context, args, node) => {
    for (const arg of args) olderSchemaReads(context, arg);
    return read(context, args, node);
  };
}

export default {
  specifier: '@nestjs/swagger',
  versions: ['>=12.1.2 <13.0.0'],
  help: 'nest-ultrafast accepts the decorators of @nestjs/swagger that only record OpenAPI metadata (`@ApiTags`, `@ApiOperation`, `@ApiResponse` and its shortcuts, `@ApiProperty`, `@ApiParam`, `@ApiQuery`, `@ApiBody`, `@ApiHeader`, `@ApiBearerAuth`, `@ApiExcludeEndpoint`, `@ApiExtraModels` and the like) on controllers, route handlers and the fields of DTOs and classes created with `new`, with arguments that only read values that exist when the class is defined; `SwaggerModule.setup()` is served as the build computed it',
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

/**
 * Under @nestjs/swagger before 12.1.3, `getSchemaPath(X)` reads `.name` of the options of
 * X's last `@ApiSchema()` (the one written first) and `refs(x, ...)` reads `x.name`, with
 * no `?.`: a class whose `@ApiSchema()` has no options, or a model that is null or
 * undefined, makes Node throw a TypeError when the decorator's arguments are evaluated,
 * while 12.1.3 reads `undefined` and goes on. The build runs no decorator argument, so it
 * accepts, under the older release, only what is known not to throw: `getSchemaPath()` of
 * a value that is not a class decorated with `@ApiSchema()`, or of one whose first-written
 * `@ApiSchema()` takes an object literal, and `refs()` of classes. Types are no proof
 * (`undefined as unknown as Function`), so the arguments are read as written.
 */
function olderSchemaReads(context, node) {
  const { checker } = context.project;
  const visit = (n) => {
    if (ts.isCallExpression(n)) {
      const resolved = swaggerExport(checker, n.expression);
      const fixed = FIXED_IN.schemaPathReads;
      const older = resolved && ['getSchemaPath', 'refs'].includes(resolved.name) && installedBefore(resolved.dir, fixed.version);
      if (older) {
        const name = resolved.name;
        const argument = name === 'getSchemaPath'
          ? n.arguments.find((a) => !schemaPathSafe(checker, a))
          : n.arguments.find((a) => !classOf(checker, a));
        if (argument) {
          const [why, fix] = name === 'getSchemaPath'
            ? ['it reads `.name` of the options of the class\'s first `@ApiSchema()`, which are not known here to be an object', 'pass a class whose first `@ApiSchema()` takes an object literal (or a class without one, or a string)']
            : ['it reads `.name` of each model, which is not known here to be a class', 'pass classes by their names'];
          context.report(argument, `\`${name}()\` of ${fixed.specifier} ${older}, before ${fixed.version}, may throw a TypeError when the class is defined, as ${why}, while ${fixed.version} and later read \`undefined\` and go on: ${fix}, or update ${fixed.specifier} to ${fixed.version} or later`);
          return;
        }
      }
    }
    ts.forEachChild(n, visit);
  };
  visit(node);
}

/** `{ name, dir }` of an export of the installed @nestjs/swagger that `node` names, or null. */
function swaggerExport(checker, node) {
  const callee = unwrap(node);
  const symbol = checker.getSymbolAtLocation(ts.isPropertyAccessExpression(callee) ? callee.name : callee);
  const resolved = symbol && symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol;
  const file = resolved?.declarations?.[0]?.getSourceFile().fileName.split('\\').join('/') ?? '';
  const dir = packageDirOf(file, '@nestjs/swagger');
  return dir ? { name: resolved.name, dir } : null;
}

/** The class declaration `node` names as written (an identifier, through imports), or null. */
function classOf(checker, node) {
  const expression = unwrap(node);
  if (!ts.isIdentifier(expression)) return null;
  const symbol = checker.getSymbolAtLocation(expression);
  const resolved = symbol && symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol;
  const declaration = resolved?.valueDeclaration;
  return declaration && ts.isClassDeclaration(declaration) ? declaration : null;
}

/**
 * Whether `getSchemaPath(node)` reads no missing `@ApiSchema()` options: a string or
 * number literal, or a class whose first-written `@ApiSchema()` (the last one applied)
 * takes an object literal, or that has none.
 */
function schemaPathSafe(checker, node) {
  const expression = unwrap(node);
  if (ts.isStringLiteralLike(expression) || ts.isNumericLiteral(expression)) return true;
  const declaration = classOf(checker, expression);
  if (!declaration) return false;
  for (const decorator of ts.getDecorators(declaration) ?? []) {
    const call = ts.isCallExpression(decorator.expression) ? decorator.expression : null;
    if (swaggerExport(checker, call ? call.expression : decorator.expression)?.name !== 'ApiSchema') continue;
    const options = call?.arguments[0];
    return Boolean(options) && ts.isObjectLiteralExpression(unwrap(options));
  }
  return true;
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
