# Diagnostics

When an application uses something nest-ultrafast cannot translate, `nest-ultrafast build` does
not produce a binary. It prints one rustc-style diagnostic per problem and exits with
status 1:

```
error[NU0003]: `@Next` is not supported yet
  --> src/cats.controller.ts:20:9
   = help: nest-ultrafast translates `@Param`, `@Query`, `@Body`, `@Headers`, `@Req`, `@Res`, `@UploadedFile`, `@UploadedFiles` and decorators made with `createParamDecorator()`, with ParseIntPipe, ParseFloatPipe, ParseBoolPipe, ParseUUIDPipe, ParseFilePipe, ValidationPipe or a pipe class of the application
error: could not translate /path/to/app (9 errors)
```

- The location is `file:line:column`, 1-based, relative to the application root (`--app`).
- The `= help:` line appears only when the diagnostic carries help text. Help that
  spans several lines (Nest's own messages, `NU0009`) is indented under its first line.
- The frontend keeps going after the first problem, so one run reports as many problems
  as it can find. TypeScript errors (`NU0000`) and project errors (`NU0008`) stop
  everything else, because nothing is translated from a program that does not type-check.
- `nest-ultrafast check` prints the same diagnostics, word for word, without building
  anything, and exits 1 as well (0 when there are none; see
  [exit statuses](#installation-check-and---target-errors)). `check --json` (since
  0.3.0) prints them as JSON instead ([machine-readable output](#machine-readable-output-check---json)).
- After the summary line, `check` and `build` print a `note:` with up to three links to
  the prefilled [issue form](#reporting-a-diagnostic-the-issue-link) for what nest-ultrafast
  does not support yet (since 0.11.1).

The codes are defined in `frontend/lib/diagnostics.mjs` and rendered by
`crates/nest-ultrafast-cli/src/diagnostics.rs`. The translator reports some of them too:
`NU0009` from its wiring check (`wiring.rs`), and `NU0011`, which only the translator's
lowering (`crates/nest-ultrafast-translate/src/lower.rs`) reports.

**Codes are never reused.** Once a code has shipped with a meaning, it keeps that
meaning. If a construct becomes supported, its code just stops firing. A new kind of
problem gets the next unused number.

The example blocks are real frontend output, rendered in the CLI's format. The inputs
were the test fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported` and small probe
apps. The "Other messages" lists are copied from the frontend source. Most messages end
in "not supported yet". That marks a gap in the current milestone, not a rejection of
the construct.

## NU0000: TypeScript error

The program does not type-check. These are the errors `nest build` (`tsc`) would also
report. The message is TypeScript's own, with its `TS` number.

```
error[NU0000]: TS2322: Type 'string' is not assignable to type 'number'.
  --> src/main.ts:1:7
```

The type check uses nest-ultrafast's own TypeScript (6.0.3, the frontend's dependency),
not the application's (TypeScript 7 has no compiler API to load). What differs between
the majors is mostly how a tsconfig is read, so the tsconfig is read with the rules of
the TypeScript the application installs (`node_modules/typescript` in the application's
directory or above it):

- **TypeScript 5.x installed.** Options the tsconfig (with its `extends`) leaves unset get
  TypeScript 5's defaults where TypeScript 6 changed them: `strict` (and with it
  `alwaysStrict`) false, `esModuleInterop` and `allowSyntheticDefaultImports` as
  TypeScript 5 derived them, every `node_modules/@types` package (`types: ["*"]`),
  `target`/`module`/`moduleResolution` as TypeScript 5 derived them (`node10` for
  CommonJS), `noUncheckedSideEffectImports` false, `libReplacement` true, and the
  `rootDir` TypeScript 5 inferred (the common directory of the source files).
  `ignoreDeprecations` is `"6.0"`, because TypeScript 5 reports none of TypeScript 6's
  deprecations (`baseUrl`, `moduleResolution: node`, TS5101/TS5107). The full list, with
  each reason, is `TYPESCRIPT_5` in `frontend/lib/project.mjs`.
- **TypeScript 6 (or 7) installed**: the tsconfig is read as TypeScript 6 reads it.
- **No TypeScript installed**: read as TypeScript 6 reads it, and each error's help says so.
- **TypeScript 4 installed**: read as TypeScript 6 reads it, not with a TypeScript 4
  table. None of the 41 measured real-app corpus apps installs TypeScript 4 (24 install
  5.x, 16 6.x, 1 7.x), there is no TypeScript 4 compiler at hand to prove such a table against,
  and TypeScript 4's default target ES3 and the options TypeScript 5.5 removed cannot be
  reproduced with TypeScript 6's options anyway (`TYPESCRIPT_5` in `project.mjs` says
  so).

What no compiler option turns off (a change in TypeScript's checker or its library types
between 5 and 6) stays an error. For an application on TypeScript 5 its help says where
it may come from:

```
error[NU0000]: TS2339: Property 'toUpperCase' does not exist on type 'never'.
  --> src/app/deploy/deploy.mapper.ts:627:38
   = help: the application installs TypeScript 5.9.3: nest-ultrafast type-checks with TypeScript 6.0.3, reading the tsconfig with TypeScript 5's defaults and rules; if the application's own `tsc` does not report this error, it comes from a TypeScript 5 -> 6 difference no compiler option turns off
```

Since 0.3.0. On the [real-app corpus](../corpus/real/README.md#typescript-5-apps)'s
cached checkouts (`nest-ultrafast check --json` on each app that stopped at `NU0000`, Apple
M5 Mac, December 2026), 12 of the 13 apps whose own `tsc --noEmit` passes now get past
`NU0000` (none did before); the 13th has the error above. Of the 11 apps whose own `tsc`
fails, 10 now get exactly as many errors as their `tsc` reports; the 11th, twenty (about
70,700 errors, from `paths` without a `baseUrl`), ran out of Node's default heap. The
CLI now starts the frontend with a 16 GB heap limit (`--max-old-space-size=16384`, a
limit, not a reservation), and twenty's check completes (18 s, 5.9 GB at most on a 32 GB
M5). `NEST_ULTRAFAST_NODE_OPTIONS` (whitespace-separated Node options) replaces the
flag, empty means Node's default, and a `NODE_OPTIONS` that sets
`--max-old-space-size` is left alone. The full corpus, measured again, is in
[corpus/real/README.md](../corpus/real/README.md#before--after).

`composite` is turned off to emit in memory; what it implied stays (`declaration`, and a
`rootDir` at the tsconfig's directory), so a composite project with `declarationMap` no
longer gets `TS5069`, nor `TS5011`, which its own `tsc` does not report.

`NU0000` stops the frontend before anything else is looked at, so an application that
hits it may have other diagnostics behind it.

## NU0001: unsupported decorator

A decorator that nest-ultrafast does not translate, a decorator that is used but not
called, a controller listed in a module without `@Controller()`, or more than one route
decorator on a handler. nest-ultrafast translates `@Module`, `@Injectable()` (without
options), `@Controller`, `@Get`/`@Post`/`@Put`/`@Patch`/`@Delete`, `@HttpCode` and
`@Header` on handlers, the parameter decorators of NU0003, and (M3b) on controllers and
handlers:

- `@UseGuards(...)`, `@UseInterceptors(...)` and `@UsePipes(...)`, each argument a class
  of the application (`RolesGuard`, resolved by the container with its dependencies) or
  an instance of one without constructor arguments (`new RolesGuard()`), and for pipes
  also `ValidationPipe` and the parse pipes;
- metadata: `@SetMetadata(key, value)` with a string-literal (or `const`) key, a decorator
  made with `Reflector.createDecorator()` (`@Roles(['admin'])`), and a function of the
  application that returns `SetMetadata(key, parameter)` (`const Roles = (...roles:
  string[]) => SetMetadata('roles', roles)`, `const Public = () => SetMetadata('isPublic',
  true)`);
- `ClassSerializerInterceptor` of `@nestjs/common` (M4 quick wins) in
  `@UseInterceptors(ClassSerializerInterceptor)` on controllers and handlers, with its
  default options (`new ClassSerializerInterceptor(app.get(Reflector))` is accepted too,
  but no difftest covers it yet). On the classes the application creates with `new`
  (entities), the class-transformer decorators `@Exclude()` and `@Expose()` (on fields
  and getters, optionally `{ toPlainOnly: true }` or `{ toClassOnly: true }`) and
  `@Transform(fn, options?)` with an arrow function that destructures `value`, `key`,
  `obj` and `type`.

```
error[NU0001]: `@UseFilters` is not supported yet
  --> src/cats.controller.ts:7:1
error[NU0001]: `transform` must be `true` or `false` here
  --> src/cats.controller.ts:17:45
   = help: guards, interceptors and pipes are classes of the application (`@UseGuards(RolesGuard)`, `new RolesGuard()` without arguments), Nest's `ValidationPipe` (`new ValidationPipe({ ... })` with boolean options) or its parse pipes
```

Other M3b messages: ``` `@UseGuards(...)` must be called ```,
`this guard is not supported yet` (an argument that is not a class name or `new X()`),
``` `StandardSchemaSerializerInterceptor` is not supported yet ``` (any other export of
`@nestjs/common`), ``a guard must be a class of this application``,
``constructor arguments of a guard are not supported yet``,
``` `new X()` of a class with constructor parameters is not supported ```,
``` `X` has no `canActivate()` method to use as a guard ``` (`intercept()`, `transform()`),
``` `X.canActivate()` must take `(context: ExecutionContext)` here ``` (interceptors
`(context: ExecutionContext, next: CallHandler)`, pipes `(value, metadata: ArgumentMetadata)`),
``` `ValidationPipe` options must be one object literal ```,
``this `ValidationPipe` option is not supported yet (supported: transform, disableErrorMessages, whitelist, forbidNonWhitelisted, forbidUnknownValues, skipMissingProperties, stopAtFirstError)``,
``` `@SetMetadata()` takes a key and a value ```,
`the metadata key must be a string literal or a `const` string here`,
``a decorator made with `Reflector.createDecorator()` takes one value``,
``this metadata decorator is not supported yet: it must return `SetMetadata(key, parameter)` ``.

Serializer messages (M4 quick wins): ``options of `ClassSerializerInterceptor` are not supported yet``,
``` `new ClassSerializerInterceptor()` takes `app.get(Reflector)` here ```,
``` `User` is created with `new`: class decorators on it are not supported yet ```
(TypeORM's `@Entity()`, for example),
``` `@Column` is not supported yet on a class created with `new` ``` (any decorator but
`@Exclude`, `@Expose` and `@Transform`), ``` `@Expose()` takes one options object ```,
`the options must be an object literal here`,
``only the options `toClassOnly` and `toPlainOnly` (`true` or `false`) are supported here``,
``` `@Transform()` takes an arrow function here ```,
`async and generator transform functions are not supported`,
`a transform function takes one parameter`,
``the parameter of a transform function must be destructured here: `({ value, key, obj, type }) => ...` ``,
``a transform function may destructure `value`, `key`, `obj` and `type` here (no defaults, rest or `options`)``.

Earlier messages:

```
error[NU0001]: `@Redirect` is not supported yet
  --> src/cats.controller.ts:19:3
error[NU0001]: `@HttpCode()` takes one status between 200 and 599 (a number or an `HttpStatus` member)
  --> src/cats.controller.ts:25:13
```

Other messages: ``a handler may have only one route decorator``,
``a handler may have only one `@HttpCode()` ``,
``` `X` has no @Controller() decorator ```, ``` `@Controller` must be called: `@Controller()` ```,
``` `@Header()` takes two string literals here: a name and a value ```,
``` `<name>` is not a valid header name ```, `header values must be printable ASCII here`, and
``` `@Header('Content-Type', ...)` is not supported yet ``` (help: Express sets or reads
this header itself). The reserved names are `Content-Type`, `Content-Length`, `ETag`,
`Last-Modified`, `Transfer-Encoding`, `Connection`, `Keep-Alive`, `Date`, `Trailer` and
`Upgrade`. Also: ``` `@Injectable()` options (scopes) are not supported yet ```,
`decorators on fields are not supported yet`,
`parameter decorators are supported on route handlers only`.

## NU0002: unsupported route path

The path argument of `@Controller()` or `@Get()` (and the other route decorators) must be
absent or a single string literal. Each `/`-separated segment is either literal text
without `: * ? ( ) + ! { } [ ] \` or a whole-segment parameter `:name` (an ASCII
identifier). Wildcards (`*rest`), optional parts (`{/:id}`) and parameters inside a
segment (`:id.json`) are rejected.

```
error[NU0002]: wildcards, optional parts and parameters inside a segment are not supported yet
  --> src/cats.controller.ts:13:8
   = help: M1 translates literal segments and whole-segment parameters such as `:id`
```

Other messages: `only a single string literal path is supported yet` (for example
`@Get(['a', 'b'])`), ``route parameter `:id` appears twice in the path`` (across the
controller and handler paths), and
``` `:constructor` is inherited from a JavaScript prototype; it is not supported as a parameter name ```.

## NU0003: unsupported handler parameter

Every handler parameter needs exactly one of `@Param()`, `@Query()`, `@Body()` or
`@Headers()` from `@nestjs/common`, with or without a property name (`@Param('id')`),
`@Req()`/`@Request()` or `@Res()`/`@Response()` (below), or a decorator of the
application made with `createParamDecorator()` (below).

**`@Req()` and `@Res()`** (M10): `@Req()` gives the handler the request object guards
get from `getRequest()` (what NU0004 lists it may read). `@Res({ passthrough: true })`
gives the response object for setting the status, headers and cookies, and Nest then
sends what the handler returns; a plain `@Res()` (or `{ passthrough: false }`) makes the
handler send the response itself, and Nest ignores what it returns. Their parameter is a
plain name, `@Req()` takes no arguments, and a handler has at most one `@Res()`. What
the handler may call on them is in NU0004.
`@Param`, `@Query` and `@Body` may also take pipes: `ParseIntPipe`, `ParseFloatPipe`,
`ParseBoolPipe` or `ParseUUIDPipe` (as a class, or `new ParseIntPipe({ ... })` with the
literal options `errorHttpStatusCode` (a status of Nest's `HttpErrorByCode`, as a number
or an `HttpStatus` member) and `optional`, and for `ParseUUIDPipe` also `version`: `'1'`
to `'8'`, the number, or `'all'`), `new ValidationPipe({...})`, or a pipe class of the
application (see NU0001). `exceptionFactory` is not supported.

<a id="uploaded-files"></a>**`@UploadedFile()` and `@UploadedFiles()`** (M16) give the
handler `req.file` and `req.files`, which the interceptors of
[file uploads](#file-uploads-multer) set (without one they are `undefined`). Nest runs
the global, controller and handler pipes on them, then their own, with `metadata.type`
`custom`. What the application sets on the request itself (`request.file = ...` in a guard,
a middleware or a parameter decorator, `Object.assign()`, a helper that gets the request) is
what the handler gets, as in Node, on Fastify too. `ParseFilePipe` checks plain objects,
arrays and primitives; an instance of a class or a built-in object that the application put
there (a `Date`, a `Buffer`) answers a 500 and logs why.
`@UploadedFile('x')` reads `req.x`, which multer never sets: only
`@UploadedFile()` and `@UploadedFile('file')` are accepted. Their own pipes may be any
of the above or `ParseFilePipe`: the class, `new ParseFilePipe({ validators,
fileIsRequired, errorHttpStatusCode })`, or `new ParseFilePipeBuilder()` with
`addMaxSizeValidator({ ... })`, `addFileTypeValidator({ ... })` and `addValidator(new
...)` and then `build({ fileIsRequired, errorHttpStatusCode })`. The validators are
`new MaxFileSizeValidator({ maxSize, message, errorMessage })` (a finite number, strings)
and `new FileTypeValidator({ fileType, skipMagicNumbersValidation, fallbackToMimetype,
overrideMimeType, errorMessage })` (booleans, a string). With
`skipMagicNumbersValidation: true` it matches the type the client sent; without it (M16b)
the type file-type 22.3.0 detects from the file's bytes (`fileTypeFromBuffer()`, ported
to the runtime), falling back to the client's type with `fallbackToMimetype`, writing
the detected type into `file.mimetype` (which the handler and later validators see) with
`overrideMimeType`, and with Nest's messages for a detected type, nothing detected and
the fallback. The file-type that `@nestjs/common` loads is checked at the validator
([NU0010](#nu0010-unsupported-package-api-or-version)). Refused there, each at its node:

- a `fileType` string with characters other than letters, digits, `/`, `-`, `_`, space,
  `.` and `|` (`String.prototype.match` reads it as a regular expression; those are
  matched as it does, `.` as any character but a line terminator, `|` as alternatives),
  or a regular expression literal with flags or with more than those, `\/`, `\.` and
  `^` or `$` at the ends of an alternative (`/^image\//` is read, written in place or as a `const`; it matches as
  `new RegExp(fileType)` does, without the end-of-name rule of a string);
- `errorMessage` or `message` as a function, `exceptionFactory`, a validator class of
  the application, and options a validator does not have.

The differences of `@nestjs/common` 12.7.0 are modelled: an empty `fileType` matches
nothing, and files grouped by field (`FileFieldsInterceptor`) are validated one by one
(before, the object is given to each validator as one file).

**Custom parameter decorators**: `const CurrentUser =
createParamDecorator((data, ctx) => ...)` in a file of the application, used as
`@CurrentUser()`, `@CurrentUser('email')` (`data` is an optional string literal) or with
pipes (`@CurrentUser('id', ParseIntPipe)`, or a pipe as the first argument). The factory
is an arrow function or a function expression, not async, read like a guard's method
(NU0004 at the factory for anything outside the subset): `ctx.switchToHttp().getRequest()`
and its properties, `ctx.getClass().name`/`ctx.getHandler().name`, and `data`, which the
body sees as the constant each use passes (also as a key: `user[data]`). As in Nest, it runs
once per request after the guards and the interceptors, with the other parameters (the
last parameter first); what it throws is answered like a thrown error of the handler (an
`HttpException` as its response, anything else as a 500). The global, controller, handler
and own pipes run on its value with `metadata.type` `custom`; `ValidationPipe` validates it
only with `validateCustomDecorators: true`.

<a id="pipe-metadata"></a>**A pipe's `ArgumentMetadata`** is an ordinary object with Nest's four
keys, `metatype`, `type`, `data` and `schema`: it can be read, destructured, copied, printed
and passed on, whatever its declared type (`difftest/apps/pipe-metadata`). `metatype` is
what the application's builder writes for the parameter's type. With tsc: `undefined` for `null`, `undefined`, `void`
and `never`; `String`, `Number`, `Object`, ... for others (`Object` for `string | null` under
`strictNullChecks`, for an interface and for a mapped type; `Function` for a class imported
with `import type`); else the class. swc and rspack compile one file at a time and write other
types: an alias of `number` and a class imported with `import type` are `Object`, an enum of
another file is the enum itself; webpack without a compiler plugin looks at such a type when the
program runs. The builder is the one of `nest-cli.json` (a project's own first) or of the `build`
script in package.json (`nest build -b swc`); of `.swcrc`, `decoratorMetadata` and
`useDefineForClassFields` count, and a bundler's own configuration file is not read. Where the
type is a value of the application that is no class, a pipe that takes the metadata is refused
(NU0003 at the type; `difftest/apps/builder-swc` and `builder-webpack`). With
`emitDecoratorMetadata` off, `metatype` is `undefined`, and a constructor parameter without
`@Inject()` is refused (NU0007), since Nest does not inject it. `===`, `!==`, a `case` and an element of an array
(`[String, Number].includes(metatype)`) compare it with global classes and classes of the
application, unless another class of the application has the same name
(``` `Dto` is not supported as a value: another class of this application has its name too ```).
Its `name`, `typeof` and JSON are Node's, and so is what `console.log` prints, except for a
class with static fields, with a decorator or with a base that is computed. Anything else (its other
properties, its source text, sending it to the client) answers a 500 and logs why;
`plainToInstance(metatype, value)` and `validate()` called by the application are refused by
the build. Releases 0.1.0 to 0.18.0 give some pipes a wrong `metatype`; this is fixed on `main`.
Which pipes, and what to do without upgrading:
[custom pipes that read `metatype`](https://junjuny0227.github.io/nest-ultrafast/compatibility.html#pipe-metatype).

A parameter typed with a class of the application is a DTO (`@Body() dto:
CreateCatDto`). When `ValidationPipe` applies to it (global, `APP_PIPE`, `@UsePipes` or a
parameter pipe), the class must be one `ValidationPipe` can be reproduced for: fields
without initializers, each decorated with `IsString`, `IsInt`, `IsNumber` (without
options), `IsBoolean`, `IsNotEmpty`, `IsOptional`, `Min(n)`, `Max(n)` or `Length(min,
max?)` from `class-validator`, without validation options (`{ each, groups, message }`),
inheritance or class decorators. The diagnostic points at the first part of the class
that does not fit.

```
error[NU0003]: `ParseArrayPipe` is not supported yet
  --> src/cats.controller.ts:14:24
   = help: guards, interceptors and pipes are classes of the application (`@UseGuards(RolesGuard)`, `new RolesGuard()` without arguments), Nest's `ValidationPipe` (`new ValidationPipe({ ... })` with boolean options) or its parse pipes
error[NU0003]: `@Next` is not supported yet
  --> src/cats.controller.ts:20:9
   = help: nest-ultrafast translates `@Param`, `@Query`, `@Body`, `@Headers`, `@Req`, `@Res`, `@UploadedFile`, `@UploadedFiles` and decorators made with `createParamDecorator()`, with ParseIntPipe, ParseFloatPipe, ParseBoolPipe, ParseUUIDPipe, ParseFilePipe, ValidationPipe or a pipe class of the application
error[NU0003]: `ValidationPipe` cannot validate `CreateCatDto` yet: it has `@IsEmail`
  --> src/cats.dto.ts:7:3
   = help: a DTO class has only fields without initializers, decorated with IsString, IsInt, IsNumber, IsBoolean, IsNotEmpty, IsOptional, Min, Max or Length of class-validator (without validation options)
```

The DTO message ends in what was found: ``` `@IsEmail` ```, ``options of `@IsString()` ``,
``` `@Min()` without one number literal ```, ``` `@Length()` without number literals ```,
`field initializers`, `static fields`, `class inheritance`, `class decorators` or
`members other than plain fields`.

Other messages: `handler parameters without a decorator are not supported`,
`a parameter may have only one decorator`, ``` `@Query` must be called: `@Query()` ```,
`rest parameters are not supported yet` (since M10 a parameter may have a default value
or a destructuring pattern, bound as in the method body, see NU0004),
`non-ASCII parameter names are not supported yet`,
``` `toString` is inherited from a JavaScript prototype; reading it is not supported ```,
`header names must be ASCII here`, ``` `@Headers()` takes a header name as a string literal ```,
``` `@Headers()` takes no pipes ```; for `@Req()`/`@Res()`,
``` the parameter of `@Res()` must be a plain name here (no default, rest or destructuring) ```,
``` `@Req()` takes no arguments ```, ``` `@Res()` takes one options object ```,
``` `@Res()` takes `{ passthrough: true }` or `{ passthrough: false }` here ```,
`a handler may have only one `@Res()` parameter here`; for parse pipes, ``` `ParseIntPipe` options must be one object literal ```,
``` `errorHttpStatusCode` must be a status of Nest's `HttpErrorByCode` here (a number or an `HttpStatus` member) ```,
``` `optional` must be `true` or `false` here ```, ``` `version` must be `'1'` to `'8'` (or the number) or `'all'` here ```,
``` `exceptionFactory` of `ParseUUIDPipe` is not supported yet (supported: ...) ```,
``` this `ParseIntPipe` option is not supported yet (supported: ...) ```; for custom
decorators, ``` the data of `@CurrentUser()` must be a string literal here ```,
``` the enhancers of `createParamDecorator()` are not supported yet ```,
``` `createParamDecorator()` needs a factory ```, and at the factory (NU0004)
``` async factories of `createParamDecorator()` are not supported yet ```,
``` the factory of `createParamDecorator()` must be an arrow function or a function expression here ```,
``` assigning `data` inside the factory is not supported yet ```.

## NU0004: unsupported method body

Route handlers, provider and controller methods, lifecycle hooks and field initializers
may use this subset of JavaScript, compiled to Rust over the runtime's JavaScript value
type (`crates/nest-ultrafast-runtime/src/js`):

- statements: `const` (with an initializer) and `let`; `if`/`else`, blocks, `return`,
  expression statements, loops and `switch` (below), `try`/`catch`/`finally` (below),
  and `throw new X(...)` where `X` is `HttpException` or one of its built-in subclasses
  in `@nestjs/common` (`BadRequestException`, `NotFoundException`, ...).
  `HttpException`'s status must be a number between 200 and 599 or an `HttpStatus`
  member;
- expressions: string, number, boolean and `null` literals, `undefined`, `NaN`,
  `Infinity`, template literals, parameters and locals, property reads with a constant
  key (`a.b`, `a['b']`, `a[0]`), assignment with `=`, `+=` and `-=` to a local, a
  `this.field` or a property, `++` and `--`, `+`, `-`, `*`, `/`, `%`, `<`, `<=`, `>`,
  `>=`, `===`, `!==`, `&&`, `||`, `??`, `!`, unary `-` and `+`, `c ? a : b`, array
  literals, object literals (with shorthand properties and `...spread`), and the calls
  `String(x)`, `Number(x)`, `JSON.stringify(x)`, `Promise.resolve(x)`,
  `Promise.all(array)` and `console.log(...)` (also `console.info`, `console.debug`,
  `console.error` and `console.warn`) of the global objects, `Object.assign(target,
  ...sources)`, and `randomUUID()` (no options) imported from `node:crypto` or
  `crypto`, a version-4 UUID from the operating system's random source;
- everyday syntax (M10), with V8's semantics in both backends (`difftest/apps/syntax`):
  - optional chaining `a?.b`, `a?.[k]` and `a?.method()` (array methods): the receiver
    is evaluated once and the whole chain is `undefined` when it is `null` or
    `undefined`;
  - destructuring in `const`/`let`, `for...of` and parameters: object patterns
    (`{ a, b: c, 'd-e': f, 0: g, h = 1, ...rest }`, nested) and array patterns
    (`[a, , b = 2, ...rest]`, nested in array patterns) of arrays and strings (an array
    is read as its iterator reads it; a string by code points). A default applies when
    the value is `undefined`, not `null`, and is evaluated then;
  - parameter defaults and patterns of methods, route handlers (`@Query('page') page =
    '1'`, `@Body() { title }: Dto`) and arrow callbacks (`items.map(({ id }) => id)`),
    evaluated on each call after the earlier parameters;
  - array spreads `[a, ...b]` of arrays and strings, copied when reached;
  - `for`, `while`, `do...while` and `for...of` over arrays and strings, with `break`,
    `continue`, `return` and `await` inside; `switch` (strict equality, tests in order
    until one matches, `default` anywhere, fall through, `break`);
  - `typeof`, `instanceof` with a class of the application (by its name, which no other
    class of the application may have: an entity created with `new` or a DTO that
    `ValidationPipe` built), `Array`, an `HttpException` class of `@nestjs/common` or
    one of JavaScript's error classes (`Error`, `TypeError`, ...; only a caught error is
    one of those, below), and `==` / `!=` against `null` or `undefined`;
- errors (M10, `difftest/apps/exceptions`): `try { } catch (e) { } finally { }` and
  `catch { }`, with JavaScript's order across `await`: `finally` runs after the `try`
  (or `catch`) block ends, returns (the returned value is computed first), leaves a loop
  or `switch` with `break`/`continue`, or throws, and its own `return`, jump or throw
  replaces that. `throw new Error(message)` (also `TypeError`, `RangeError`,
  `SyntaxError`, `ReferenceError`, `URIError`, `EvalError`), with a message typed as a
  string or none, is an error that is no HttpException: when it reaches Nest, the
  answer is `500 {"statusCode":500,"message":"Internal server error"}` and the
  `ExceptionsHandler` logs it (see [Known differences](#known-differences)). A caught
  error `e` can be thrown again (`throw e`), tested with `instanceof` (along Nest's
  classes: a `NotFoundException` is also an `HttpException` and an `Error`; a
  `TypeError` of JavaScript itself is a `TypeError` and an `Error`), and, where
  TypeScript knows it is an HttpException (inside `if (e instanceof
  NotFoundException)`), read with `e.getStatus()` and `e.getResponse()` (the response
  the exception was made with, the same object). Since M11 its text is read **exactly
  or refused**: `e.message`, `e.name`, `String(e)`, `` `${e}` ``, `e.toString()` and
  `e?.message` of a `catch (e)` binding (typed `any`, `unknown` after `instanceof
  Error`, or asserted) compile for any caught error, and at run time answer Node's text
  where the runtime reproduces it exactly: an HttpException (as `HttpException` sets
  `message` and `name`), an error the application made (`new Error(message)` and the
  other standard classes), and the errors of ported packages (jsonwebtoken's and
  `@nestjs/jwt`'s, passport-jwt's and passport-local's, passport's `No auth token` and
  `Unknown authentication strategy`, `ConfigService.getOrThrow()`'s). Reading the text
  of any other error, such as a `TypeError` V8 raises for `undefined.name`, answers a
  500 and logs why (see [Known differences](#known-differences)), never a text that
  could differ. A caught value that is no error keeps its kind: `emitAsync('error')` of
  `@nestjs/event-emitter` without an `'error'` listener rejects with eventemitter2's
  plain string `Uncaught, unspecified 'error' event.`, which is no `Error` (`instanceof`
  is false), whose `String(e)` is the string and whose `message` and `name` are
  `undefined`. A caught error is also printed: `this.logger.error('failed', e)`,
  `this.logger.error(e)`, `this.logger.error(message, e.stack)` (`e.stack` only as the
  second of two arguments of `error()`, where Nest prints it as a stack),
  `Logger.error(e)`, `console.log(e)`, `console.error('failed', e)` write what Node
  writes without V8's stack frames, the same exact-or-refused way. Anything else that
  reads a caught error is reported: other properties, passing it to a function or
  storing it, `typeof e`, a pattern in `catch ({ message })`. The `err` and `info` that
  passport hands `handleRequest` keep the M10 rule (read only where TypeScript knows
  they are HttpExceptions): `info` can be an object of passport's.
  An error that nest-ultrafast itself raises because it cannot do what Node would (a
  500 whose log line says what is not supported) is never caught by `catch` and does
  not run `finally`;
- `process.env.NAME` and `process.env['NAME']` (M9): one variable, a string or
  `undefined`, read from the environment the binary started with plus what
  `@nestjs/config` assigned from env files when the application loaded (see
  [NU0010](#nu0010-unsupported-package-api-or-version)). `process.env` itself, a
  computed name and any assignment are reported;
- `new X(...)` of a class of the application that is not a provider (an entity or a
  DTO): its fields, constructor (assignments and `Object.assign(this, ...)`) and getters
  are translated, and its instances keep their class for `ClassSerializerInterceptor`.
  It may extend other classes of the application (M10): fields are set base first, each
  class's after its `super(...)` returned, and a subclass's getter overrides its base's.
  Setters, other methods and class decorators on such a class are reported (NU0007,
  NU0001), and on a class that extends another one also the class-transformer
  decorators and a field named like a getter of the chain;
- classes: `this.field` (a class field), `this.method(...)` (a method of the same
  class) and `this.provider.method(...)` (a method of an injected provider); missing
  arguments are `undefined` and extra ones are evaluated and dropped, as in JavaScript;
- the module scope (M10): module-level `const`s of the application, in the same file or
  imported (a literal is its value; an object, an array or a value computed from other
  `const`s and functions is evaluated once at startup, in the order Node runs the files'
  top-level code: import order, top to bottom, so it keeps its identity and its
  mutations), `enum`s (an object: string members, numeric members with TypeScript's
  reverse mappings, in V8's key order; `E.A` and `E['A']` read the member, a `const enum`
  only by member), the enums of `@nestjs/common` by member (`HttpStatus.OK`,
  `RequestMethod.GET`), and top-level functions (`function f() {}`, `const f = (...) =>
  ...`), called by name and read like methods without `this` (defaults, patterns, async,
  recursion). Reported: module-level `let`/`var` and destructuring declarations, a
  function used as a value, a `const enum` object, a computed enum member, rest
  parameters, a module-level value that reads a binding before Node initialized it
  (later in its file, or in a file that is still loading: a circular import), also
  through a function it calls, and one that reads `process.env` in an application that
  uses `@nestjs/config` (whether the env files are loaded by then depends on the files'
  load order), and, since 0.15.0, the top-level code of the other
  files that the binary would not run: a statement, an unread value whose computation has an
  effect, `await` in a module-level initializer, a static field initializer or `static { }`
  block with an effect that translated code does not read, of any class, the entry file's too,
  and the application's decorators, `extends` expressions, computed member names and `enum`
  members whose evaluation has an effect
  ([below](#top-level-code-of-files-other-than-the-entry-file)). The same check covers what runs where a class is defined: the values of
  `@SetMetadata()` and metadata decorators, a module's `useValue` and a dynamic module's
  arguments may read module-level `const`s, but not one declared below the class (Node
  throws a `ReferenceError` there) or one of a file still loading (`undefined`);
- class shape (M10): a provider's or controller's constructor body (it runs once the
  instance has its injected dependencies and field initializers, in Nest's
  instantiation order; it assigns fields and calls injected providers, also through a
  plain constructor parameter, `config.get('PORT')`), getters (`get total()`, called on
  each `this.total`), static fields (module-level values set when the class is defined:
  `Cls.count`, `Cls.count++`) and static methods (`Cls.create()`, functions without
  `this`), and inheritance between classes of the application: one class whose
  construction runs each base class's field initializers and constructor body at its
  `super(...)` (whose arguments bind the base constructor's parameters; an injected
  provider is passed on under its parameter-property name), methods and getters of the
  whole chain (a subclass's override wins, also when a base method calls it),
  `super.method(...)`, and a class without a constructor injected with what its base's
  constructor declares. `instanceof X` is true for an instance of `X` or of any class of
  the application that extends it. Reported: setters, assigning a getter, a constructor
  that returns a value, a static field assigned through a subclass (that gives the
  subclass its own property), a base constructor (or field initializer) that calls a
  method or getter a subclass overrides (it would run before the subclass's
  constructor), a constructor parameter that holds a value read by its name, `super(...)`
  that is not the first statement, decorated methods of a base class (but a
  gateway's), and extending a
  class of a package, a mixin or another expression;
- Nest's `Logger` (`@nestjs/common`, M10): a field `logger = new Logger(context)` of a
  provider or controller, the context `X.name` of a class of the application, a string
  literal, a `const` or nothing (`new Logger()`), with the options `{ timestamp: true }`
  or `{ timestamp: false }` written there; its `this.logger.log(...)`, `error`, `warn`,
  `debug`, `verbose` and `fatal` lines, and the static `Logger.log(...)` ones. Their
  arguments must be typed as strings (template literals too), numbers, booleans, `null`
  or `undefined`: they are read as `ConsoleLogger` reads them (a last string is the
  context, one line per message, an `error` line's second string its stack). The lines
  go through the same logger as the bootstrap's (see
  [NU0006](#nu0006-unsupported-bootstrap) and [Known differences](#known-differences)):
  the `logger` option, `NEST_LOG_LEVEL`, `bufferLogs` and `app.useLogger()` apply to
  them. `timestamp: true` ends a line with ` +<ms>ms`, the time since any logger last
  printed one, Nest's own startup lines included;
- arrays: `push(...)`, and `find`, `findIndex`, `filter` and `map` with an arrow
  function `(item, index, array) => ...` (expression or block body) on a value whose
  static type is an array;
- `async` methods and `await` (of anything: a promise, a value, `null`), with Node's
  order of execution (see [architecture.md](architecture.md#promises-and-await)). A
  promise (an async method's result, `Promise.resolve()`, `Promise.all()`, or a call of
  a method typed to return one) may only be awaited, returned from an async method, a
  method typed to return a promise or a route handler, or passed to
  `Promise.resolve(p)`, `Promise.all([p, ...])` or `Promise.all(array.map((x) => p))`.
  Anywhere else it could be dropped while rejected, which crashes Node (an unhandled
  rejection) and which nest-ultrafast does not reproduce;
- guards, interceptors and pipes (M3b): `canActivate(context)`, `intercept(context, next)`
  and `transform(value, metadata)` may be `async` and use the subset above, plus
  `context.switchToHttp().getRequest()` (whose properties are read and written like an
  object's: `request.user = ...`, `request.headers['x-role']`, `request.query`,
  `request.method`, `request.url`, ...), `context.getHandler()` and `context.getClass()`
  passed to an injected `Reflector`'s `get`, `getAllAndOverride` or `getAllAndMerge` (with
  a string key or a `Reflector.createDecorator()` decorator) or read for `.name`,
  a pipe's `metadata` ([below](#pipe-metadata)), `next.handle()` returned as is or as
  `next.handle().pipe(map(fn), tap(fn), ...)` with `map`/`tap` from `rxjs` or
  `rxjs/operators`, `Date.now()`, `parseInt(s, 10)` and `isNaN(x)`, and arrays' `some`.
  The Observable is RxJS's single-value case as Nest produces it (one `next`, then
  `complete`); it may not be stored, printed or returned anywhere else.
- the request and the response (M10): the request object of `@Req()` and of
  `getRequest()` has `method`, `url`, `originalUrl`, `path` (Express's getter),
  `headers`, `params`, `query`, `body`, `get(name)`/`header(name)` with a string literal
  (`req.headers[name]`, `referer` and `referrer` both ways, as Express), Express's
  getters `ip`, `ips`, `protocol`, `secure` and `hostname` (M15 B2, under the
  application's `trust proxy`; `@Ip()` is `req.ip`) and the
  properties the application sets (`req.user`). The build refuses any other property of
  Express's or Fastify's request where it knows the request; where the code passed it on
  as `any` (`log(request)`, a value in an array), reading one (`reading `socket` of the
  request`), setting one, printing the request or making JSON of it answers a 500 and logs
  why, and `query` and `path` are Express's getters there too. The response object of `@Res()` may
  only be the receiver of its methods, called as a statement (also chained:
  `res.status(201).json(value);`): `status(code)` (Express's `TypeError`/`RangeError`
  for a code that is not an integer from 100 to 999), `setHeader(name, value)`,
  `set(name, value)`, `header(name, value)` (a literal name; a string or number value;
  `Content-Type` only as a literal, which `set()` passes through `mime.contentType()` of
  the application's own `mime-types`), `type(type)`/`contentType(type)` (a literal),
  `cookie(name, value, options)` and `clearCookie(name, options)` (a literal name and
  an object literal of literals: `maxAge`, `domain`, `path`, `httpOnly`, `secure`,
  `partitioned`, `priority`, `sameSite`; written as `cookie` 0.7 serializes them, an
  object value as `j:` and its JSON). Without `passthrough` the handler also sends the
  response, as the last call of its statement or `return res.json(...)`: `json(value)`,
  `send(value)` (a string as HTML unless a `Content-Type` is set, which gets
  `charset=utf-8`; objects, numbers and booleans as JSON; `null`/nothing empty), each
  with Express's `ETag`, `If-None-Match` freshness (`304`), `HEAD` and `204`/`205`/`304`
  handling, `end()`/`end(text)` (Node's `ServerResponse.end`, no `ETag`),
  `redirect(url)`/`redirect(status, url)` (a literal status; the `Location` encoded as
  `encodeurl` does, a text or HTML body chosen from `Accept` as Express's
  `res.format()` chooses it, `Vary: Accept`) and `sendStatus(status)` (a literal; the
  status text of the application's `statuses`). With `passthrough`, Nest sends the
  returned value on the response the handler changed (a `Content-Type` it set is kept,
  with Nest's warning and `application/json` for an error body that is not JSON).

```
error[NU0004]: `this.cats` is an injected provider: only its methods can be called (`this.cats.method()`)
  --> src/cats.controller.ts:10:12
   = help: M2 translates class fields, method calls on `this` and method calls on injected providers
error[NU0004]: the `**` operator is not supported yet
  --> src/cats.controller.ts:27:21
   = help: nest-ultrafast translates `const`/`let` (with destructuring), `if`/`else`, `for`/`for...of`/`while`/`do...while` loops, `switch`, `try`/`catch`/`finally`, `return`, `throw new <HttpException>()`, `throw new Error()`, literals, templates, property reads (also `?.`) and assignments, arithmetic and comparisons, `typeof`, `instanceof`, `== null`, array spreads, `this.field`, `this.method()`, `this.provider.method()`, `await`, and calls of JavaScript's standard library: string, number and `Math` functions, `Date`, `Map`/`Set` and their iteration, array methods with arrow callbacks (`map`, `filter`, `reduce`, `sort`, ...), `Object.keys`/`values`/`entries`/`fromEntries`, `JSON.parse`/`stringify`, `Promise.all`/`allSettled`/`race`/`resolve`, `console.log()`, and Node's `Buffer`, `node:path`, `process.cwd()`, `URL`/`URLSearchParams` and `createHash`/`createHmac`/`randomBytes`/`randomUUID` of `node:crypto`; regular expressions and locale-dependent (`Intl`, `toLocale*`) methods are not translated yet
error[NU0004]: `work` is async: its promise must be awaited or returned here
  --> src/jobs.service.ts:13:5
   = help: a promise can be awaited, returned (from an async method, a method typed to return a promise, or a route handler), or passed to `Promise.all([...])`/`Promise.resolve()`; a promise left alone may reject unhandled, which crashes Node and which nest-ultrafast does not reproduce (cron's `job.stop()` and `job.fireOnTick()`, whose promises never reject, may stand alone as a statement)
```

(The help line as the frontend of `5216f6b` writes it; M17b added the parenthesis.)

Property names that a JavaScript prototype provides (`toString`, `constructor`,
`toUpperCase`, `map`, `then`, ...; `length` is allowed) are rejected, because the runtime
models own properties only.

Other messages:

- M3b: ``` `context.switchToRpc()` is not supported yet ``` (any other `ExecutionContext` or
  `CallHandler` method), ``` `context` can only be used for ... here ```,
  ``only the RxJS operators `map(callback)` and `tap(callback)` are supported yet``,
  ``` `map()` takes one arrow function here ```,
  ``an Observable is supported only as the value `intercept()` returns: `next.handle()`, optionally with `.pipe(map(...), tap(...))` ``,
  ``` `context.getHandler()` and `context.getClass()` can only be passed to a `Reflector` method or read for `.name` here ```,
  ``` `helper` is a local function: an operator callback cannot call it yet ```
- ``` `for...in` statements are not supported yet ``` (also `labeled`, `for await...of`,
  ...), ``labeled `break` and `continue` are not supported yet``,
  ``` `for...of` must declare its variable here: `for (const x of items)` ```,
  ``` `x` is declared in another clause of this `switch`: wrap that clause's statements in a block ```
  (a `const`/`let` of one clause read in another, which can throw V8's temporal-dead-zone
  `ReferenceError`)
- ``only `const` and `let` declarations are supported``, ``a `const` needs an initializer``,
  patterns (M10): `an empty object pattern is not supported`,
  ``a nested object pattern that starts with `...rest` is not supported``,
  ``a parameter pattern that starts with `...rest` is not supported``,
  `an array pattern inside an object pattern is not supported yet`,
  `computed keys in patterns are not supported yet`,
  ``` iterating a value of type `Iterable<number>` is not supported yet: only arrays, strings, `Map`s, `Set`s and their iterators are ```
  (also for `for...of`, spreads and the argument of `new Map`/`new Set`/`Array.from`:
  an iterable of the application's own, a generator, a `WeakMap`)
- ``regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `RegExp` yet``
  (no Rust engine matches V8's syntax and matching rules, so no regex is approximated),
  ``` `==` is supported only against `null` or `undefined` (`x == null`) yet: ... ```
  (also `!=`; other operands go through JavaScript's abstract equality),
  ``the right side of `instanceof` must be a class of this application, `Array`, `Date`, `Map`, `Set`, `Object`, `Error` (or another standard error class), an HttpException class of @nestjs/common or an error class of jsonwebtoken here``,
  ``` `instanceof User` is not supported: another class of this application is named `User` too ```,
  ``optional calls (`f?.()`) are not supported yet``,
  ``` optional chaining on the injected provider `this.users` is not supported yet ```,
  `holes in array literals are not supported yet`
- ``` `this` can only be used as `this.field`, `this.method()` or `this.provider.method()` ```,
  ``` `x` is not a field of `CatsService` ```, ``` `this.find` can only be called ```,
  ``` `remove` is not a method of `CatsService` that can be called here ```,
  `` `this` is not supported here`` (in a field initializer)
- ``` `findAll` is async: its promise must be awaited or returned here ```,
  `this promise must be awaited or returned here`,
  ``` `.then()` is not supported: write `await` instead ``` (also `.catch()`, `.finally()`),
  ``` `new Promise()` is not supported yet ```, ``` `Promise.any()` is not supported yet ```
  (any other `Promise.*` function), ``` `Promise.all()` takes one array here ```,
  ``` `Promise.all()` takes an array here ```, ``only `Promise.resolve(value)` with one argument is supported``,
  ``` `console.table()` is not supported yet ``` (any other `console.*` function)
- ``` `find()` takes one arrow function here ```, `async callbacks are not supported yet`,
  `rest parameters of callbacks are not supported yet`, `a callback takes at most three parameters here`
  (two for `sort`'s comparator and `JSON.stringify`'s replacer, four for `reduce`),
  ``functions are supported only as the callback of an array method (`map`, `forEach`, `reduce`, `sort`, ...) or another built-in that calls them (`Map.prototype.forEach`, `Array.from`, `JSON.stringify`) ``,
  `assigning a variable of the enclosing method inside a callback is not supported yet`,
  ``only variables, `this.field` and `object.property` can be assigned``
- `method parameters must be plain ASCII names (no rest parameters) here`
- ``only `throw new <HttpException class>(...)`, `throw new Error(message)` and `throw e` of a caught error are supported yet``
  (`throw 'text'`, `throw someValue`),
  ``` `AppError` is not an HttpException of @nestjs/common ``` (a class of the application
  that extends `Error`),
  ``the options of `new Error(message, options)` (`cause`) are not supported yet``,
  ``the message of `new Error()` must be a string here``,
  ``the status of `new HttpException()` must be a number between 200 and 599 or an `HttpStatus` member``,
  ``` `new HttpException()` takes a response, a status and optional options ```,
  ``` `new NotFoundException()` takes at most two arguments ```, `spread arguments are not supported`
- caught errors (M10): ``` `e` holds a caught error: it can be thrown again (`throw e`), ... ```
  (any other use of the binding: a value, an argument of a function, `typeof e`),
  ``` `e.getStatus()` of a caught error is supported only where TypeScript knows it is an HttpException (inside `if (e instanceof HttpException)` or one of its subclasses): ... ```
  (also `e.getResponse()`, which throw V8's `TypeError` on another error;
  `(e as HttpException).getStatus()` asserts and does not narrow; and `e.message`/`e.name`
  of passport's `err` and `info` in `handleRequest`),
  ``` `e.stack` is supported only as the stack of a `Logger` line (`this.logger.error(message, e.stack)`): ... ```,
  ``` `e.code` of a caught error is not supported: ... ``` (any other property or method),
  ``a pattern in `catch (...)` is not supported: ...``, ``assigning `e` is not supported here``
- ``` `x` is not a parameter or a local of this method ```
- ``` `process.env` is supported only as `process.env.NAME` or `process.env['NAME']` here, a read of one variable ```,
  ``` assigning to `process.env` is not supported: it is read only here ```
- `` `new` is supported for classes of this application only `` (`new Date()`, a
  package's class), ``` `randomUUID()` is supported without options here ```,
  ``` `Object.assign()` needs a target ```
- `this call is not supported yet`, `spread arguments are not supported yet`,
  ``only `String(value)` with one argument is supported``, `optional calls are not supported`
- JavaScript standard library calls (M12, `frontend/lib/builtins.mjs`): a call is matched
  by the declaration TypeScript gives its callee, never by its text. Supported:
  `String.prototype` `trim`/`trimStart`/`trimEnd`, `toLowerCase`/`toUpperCase` (Node 26's
  Unicode 18.0 mappings and final sigma), `slice`, `substring`, `substr`, `at`, `charAt`,
  `charCodeAt`, `codePointAt`, `includes`, `startsWith`, `endsWith`, `indexOf`,
  `lastIndexOf`, `padStart`/`padEnd`, `repeat`, `concat`, `split` and `replace`/`replaceAll`
  with string arguments (`$&`, `` $` ``, `$'`, `$$`), `toString`, `valueOf`;
  `Number.prototype` `toFixed`, `toPrecision`, `toString(radix)`, `valueOf`;
  `Boolean.prototype.toString`/`valueOf`; `Number.isFinite`/`isNaN`/`isInteger`/
  `isSafeInteger`/`parseFloat`/`parseInt` (radix 10, as `parseInt`), `parseFloat`,
  `isFinite`; `Math.abs`/`ceil`/`floor`/`max`/`min`/`random`/`round`/`sign`/`sqrt`/`trunc`
  and the `Math`/`Number` constants; `encodeURIComponent`, `decodeURIComponent`,
  `Boolean(x)`, `Array.isArray(x)`; `Date` (M12 slice 2): `new Date()`, `new Date(value)`
  (a number, a string, another `Date`), `new Date(year, month[, day, hours, minutes,
  seconds, ms])`, `Date.UTC`, `Date.parse`, `Date.now`, and `Date.prototype` `getTime`,
  `valueOf`, `toISOString`, `toJSON`, `toUTCString`, the `getUTC*`/`setUTC*` methods,
  `setTime`, and the local-time `get*`/`set*` methods, `getTimezoneOffset`, `toString`,
  `toDateString`, `toTimeString` (exact in a UTC time zone, see
  [Known differences](#known-differences)); a `Date` in arithmetic and comparisons
  (`a - b`, `a < b`, `+a`, `` `${a}` ``), `a instanceof Date`, in JSON responses and
  `JSON.stringify` (`toISOString()`, `null` when invalid) and printed by `console`/`Logger`
  (its ISO form); `Map` and `Set` (M12 slice 3): `new Map(entries?)`, `new Set(values?)`
  (any iterable below; V8's `TypeError`s for a value that is not iterable and for an entry
  that is no object), `get`, `set`, `has`, `delete`, `clear`, `add`, `size`, `keys`,
  `values`, `entries`, `forEach(arrow)`, and `next()` of their iterators, with
  SameValueZero keys (`NaN` is one key, `-0` is stored as `+0`, objects and arrays by
  identity) and insertion order; `for...of`, spreads (`[...set]`) and array patterns over a
  `Map`, a `Set` or one of their iterators, live as in V8 (an entry added during the loop
  is visited, one deleted before it is reached is not, a finished iterator stays done,
  `map.values()` iterates once); `Array.from(items)` and `Array.from(items, arrow)` over
  arrays, strings, `Map`s, `Set`s, their iterators and array-likes (`{ length: n }`);
  `x instanceof Map`/`Set`; a `Map` or `Set` is `{}` in JSON and prints as
  `Map(1) { 'a' => 1 }` / `Set(1) { 1 }` (iterators as `[Map Iterator] { 1 }`) with
  `console`/`Logger`. Their methods need a receiver typed `Map`/`ReadonlyMap`/`Set`/
  `ReadonlySet` (or `MapIterator`/`SetIterator` for `next()`): on a receiver typed `any`,
  `x.get()` stays `this call is not supported yet`, since `get`, `set`, `has` and `next`
  are as often other objects' methods. Arrays, `Object` and `JSON` (M12 slice 4):
  `Array.prototype` `at`, `concat`, `fill`, `flat`, `includes` (SameValueZero), `indexOf`,
  `lastIndexOf`, `join` (an array inside itself joins as `''`), `pop`, `shift`, `unshift`,
  `reverse`, `toReversed`, `slice`, `splice`, and with a callback `forEach`, `every`,
  `flatMap`, `findLast`, `findLastIndex`, `reduce`/`reduceRight` (V8's `TypeError` for an
  empty array without an initial value), `sort`/`toSorted` (a port of V8's TimSort: the
  comparator is called with the same pairs in the same order, its result converted with
  `ToNumber` and `NaN` read as `0`, so an inconsistent comparator gives V8's order;
  `undefined`s last; without a comparator by the strings' UTF-16 units) besides the
  existing `find`, `findIndex`, `filter`, `map`, `some`, `push`. A callback is an arrow
  function or a top-level function of the application (`list.map(toDto)`, called with every
  argument, as in Node) and gets `(value, index, array)`; a callback that shortens the
  array it iterates turns the removed indices into holes as in V8 (`forEach`, `every`,
  `some`, `filter`, `reduce`, `flatMap` skip them, `find*` read `undefined`); the methods
  need a receiver typed as an array or tuple (or `any`). `Object.keys`, `Object.values`,
  `Object.entries` (V8's order: array indices ascending, then the other keys as added;
  V8's `TypeError` for `null`/`undefined`), `Object.fromEntries` (any iterable above,
  V8's `TypeError`s), `Object.hasOwn`; `JSON.parse(text)` (V8's `SyntaxError` texts, which
  can be caught and read) and `JSON.stringify(value, replacer, space)` with a replacer
  array (the keys to write), a replacer arrow or top-level function (called with
  `(key, value)` after `toJSON`) or `null`, and an indent (a number up to 10 or the first
  10 characters of a string). Node's built-ins (M12 slice 5), matched by their declarations
  in `@types/node`: `createHash(algorithm)` and `createHmac(algorithm, key)` of
  `node:crypto` (md5, sha1, sha224, sha256, sha384, sha512 under any of OpenSSL's names
  for them, in any letter case) with `update(data[, encoding])` (a string in any
  encoding below, or a `Buffer`; chained) and `digest([encoding])` (a string in any
  encoding, a `Buffer` without one or for an unknown one), `randomBytes(size)`,
  `timingSafeEqual(a, b)` and the existing `randomUUID()`; `Buffer.from(string[,
  encoding])` (utf8, utf16le/ucs2, latin1/binary, ascii, hex, base64, base64url: malformed
  base64 and hex decode as the lenient decoders of Node 26.15.0, 24.24.0 and 22.24.0 do
  (older Node releases differ, see [Known differences](#known-differences)), lone
  surrogates become `EF BF BD`),
  `Buffer.from(array | buffer | { type: 'Buffer', data })`, `Buffer.alloc(size[, fill[,
  encoding]])`, `Buffer.concat(list[, length])`, `Buffer.byteLength`, `Buffer.isBuffer`,
  and `Buffer.prototype` `toString([encoding[, start[, end]]])`, `toJSON`, `equals`,
  `subarray`/`slice`, `readUInt8`/`readUInt16LE`/`BE`/`readUInt32LE`/`BE` (also the
  `readUint*` spellings) and `readInt8`/`16`/`32`, `buf.length`, `buf[0]`, `String(buf)`
  (UTF-8), a `Buffer` in JSON (`{"type":"Buffer","data":[...]}`), under
  `ClassSerializerInterceptor` (copied, as class-transformer does) and printed by `console`
  (`<Buffer 68 69>`, 50 bytes at most); the POSIX `node:path` functions `join`, `resolve`,
  `normalize`, `isAbsolute`, `dirname`, `basename`, `extname`, `relative` (also through
  `path.posix`), `path.sep`, `path.delimiter`, and `process.cwd()`; `new URL(input[, base])`
  with its getters (`href`, `origin`, `protocol`, `username`, `password`, `host`,
  `hostname`, `port`, `pathname`, `search`, `hash`, `searchParams`), `toString`, `toJSON`,
  `URL.canParse`, `TypeError: Invalid URL` (exact: it can be caught and its `message`
  read), a `URL` in JSON (its href); `new URLSearchParams(init)` from a string, a plain
  object, an array of pairs or another `URLSearchParams`, with `append`, `set`, `delete`,
  `get`, `getAll`, `has`, `toString` and `size`, where the `searchParams` of a `URL` write
  their serialization back into its query; and `Promise.allSettled(array)` and
  `Promise.race(array)` (V8's order of settling; an `allSettled` result's `reason` reads
  as a caught error: `String(r.reason)`, `r.reason.message`, `instanceof`). Node's own
  errors (`ERR_INVALID_ARG_TYPE`, `ERR_UNKNOWN_ENCODING`, ...) are thrown with Node's text
  and can be caught and tested with `instanceof`, but reading their text is refused. A method runs on what the receiver is when it runs (a
  field typed `string` can hold a number from JSON), also on receivers typed `any`: a
  string, number or boolean gets the method, `null`/`undefined` and values without it get
  V8's `TypeError`, and a value whose prototype has a method nest-ultrafast does not run
  is refused (see [Known differences](#known-differences)). Their `RangeError`s and
  `URIError`s have V8's text and can be caught and read. Diagnostics:
  ``` `String.prototype.localeCompare()` is not supported: its result depends on ICU locale data (collation, CLDR), which nest-ultrafast does not reproduce ```
  (also `toLocaleLowerCase`, `toLocaleUpperCase`, `toLocaleString`),
  ``` `String.prototype.normalize()` is not supported: it needs the Unicode normalization data of Node's ICU, ... ```,
  ``` `String.prototype.match()` is not supported: it takes a regular expression, ... ``` (also `matchAll`, `search`),
  ``` `Math.sin()` is not supported: V8 computes it with its own port of fdlibm, ... ```
  (every transcendental function: `pow`, `exp`, `log*`, trigonometry, `cbrt`, `hypot`),
  ``` `Date.prototype.toLocaleString()` is not supported: its result depends on ICU locale data ... ```
  (also `toLocaleDateString`, `toLocaleTimeString`),
  ``` `Date.prototype.getTime()` is supported on a `Date` only here; this receiver may be another value ```
  (a receiver whose type is a union of `Date` with something else),
  ``` `new WeakMap()` is not supported yet ``` (a built-in constructor other than `new Date`,
  `new Map` and `new Set`),
  ``` `Set.prototype.forEach()` takes an arrow function here ``` (also `Map.prototype.forEach`,
  the map function of `Array.from`, the array methods' callbacks, `sort`'s comparator and
  `JSON.stringify`'s replacer: a method of the class or a local function value),
  ``` a reviver of `JSON.parse()` is not supported yet ```,
  ``` `Array.prototype.forEach()` is supported on arrays only here; this receiver may be another value ```,
  ``` a replacement function of `replace()` is not supported yet ```,
  ``` `String.prototype.includes()` is supported on strings, numbers and booleans only yet; this receiver may be an object ```
  (a receiver whose type is a union with an object or an array), and
  ``` a callback of `randomBytes()` is not supported yet: call it without one ```,
  ``` options of `createHash()` are not supported yet ``` (also `createHmac()`),
  ``` `path.win32.join()` is not supported: only the POSIX functions of `node:path` are ```,
  ``` `Hash.prototype.update()` is supported on a `Hash` only here; this receiver may be another value ```
  (also `Buffer`, `URL`, `URLSearchParams`; their methods are not resolved through `any`),
  ``` `Array.prototype.toString()` is not supported yet ``` for any other built-in
  (`Math.fround`, the array, `Date`, `Map`, `Set`, `Object` and `JSON` methods not listed,
  such as `Array.prototype.keys`/`values`/`entries`, `with`, `toSpliced`, `copyWithin`,
  `Object.freeze`, `Map.prototype.getOrInsert` or `Set.prototype.union`, and Node's
  functions not listed, such as `Buffer.prototype.write`, `crypto.createCipheriv` or
  `path.parse`)
- ``` the `-=` operator is not supported yet ``` (any other operator),
  `this expression is not supported yet` (`void`, tagged templates, ...),
  ``only constant keys are supported in `object[key]` yet`` (since M16 a read
  `array[index]` of an array or a tuple with a number `index`, by the type checker's
  types, is supported: the element, or `undefined` for any number that is no index of
  the array, as in V8),
  `private names are not supported`
- ``` `toString` is inherited from a JavaScript prototype; reading it is not supported ```
  (a name of `Object.prototype`, which every object has). Since M11 a read of a name that
  only another built-in prototype has (`payload.sub`, `.big`, `.link`, `.anchor`, `.at`,
  `.flat`, `.includes`, `.then`: `String`, `Array`, `Number`, `Boolean` or `Promise`)
  is checked when it runs: a plain object (a JSON payload from `verify()`/`decode()`)
  answers its own property or `undefined`, as V8 does; a value whose prototype has the
  name (a string's `sub`) is refused (see [Known differences](#known-differences)).
- `BigInt values cannot be serialized by Nest`, `strings with lone surrogates are not supported`,
  `invalid escape sequence in a template literal`, `non-ASCII identifiers are not supported yet`
- `generator methods are not supported`
- request and response (M10): ``` `request.subdomains` is not supported yet ``` (any Express
  name besides the ones above), ``` `request.get()` takes a header name as a string literal here ```,
  ``` `res` can only be used for calling its methods as a statement (`res.status(201).json(value);`) here ```,
  ``` the methods of `res` can only be called as a statement here (...) ```,
  ``` `res.sendFile()` is not supported yet ``` (also `render`, `download`, `attachment`,
  `format`, `jsonp`, `append`, `location`, `vary`, `get`, `write`, ...),
  ``` `res.json()` sends the response, which `@Res({ passthrough: true })` leaves to Nest: return the value instead ```,
  ``` `res.json()` sends the response: nothing can be chained after it ```,
  ``` `res.status()` takes 1 argument here ```, ``` the header name of `res.set()` must be a string literal here ```,
  ``` `X Y` is not a valid header name ```,
  ``setting `Content-Length` is not supported: it changes how the body is framed`` (also
  `Transfer-Encoding`), `header values must be strings or numbers here`,
  ``` `Content-Type` must be set to a string literal here ```, ``` `res.type()` takes a string literal here ```,
  `the cookie name must be a valid string literal here`, `cookie options must be an object literal here`,
  ``cookie options must be `key: literal` entries here``, ``` the cookie option `maxAge` must be a literal here ```,
  ``` the cookie option `expires` is not supported yet ``` (also `encode`),
  ``signed cookies need `cookie-parser`'s secret, which is not supported yet``,
  ``` the cookie option `domain` is invalid ``` (also `path`, `priority`, `sameSite`),
  ``` `maxAge` must be a finite number here ```,
  ``` `res.send()` of binary data other than a `Buffer` is not supported yet ``` (since
  M16 b4 a `Buffer`, also typed `Uint8Array`, is sent as Express sends one:
  `application/octet-stream` unless a `Content-Type` is set, no charset, its ETag),
  ``` `res.end()` takes a string here ```,
  `the status must be an integer literal between 100 and 999 here`, `the redirect URL must be a string here`
- module-level values read where a class is defined (M10):
  ``` `ROLES` is read by a decorator or module metadata before it is initialized: Node evaluates them where the class is defined, ... ```
  (also ``(through a function it calls)``)
- Nest's `Logger` (M10): ``printing an object or an error with Nest's logger is not supported yet: ...``
  (an argument whose type is an object, an array, a function or an `Error` that is not a
  `catch` binding), ``a `Logger` argument typed `any` or `unknown` is not supported: ...``
  (a value that is not a `catch` binding, its `message`/`name` or its `stack`:
  `ConsoleLogger` would print an object with `util.inspect`), ``` `e.stack` is supported only as the second of two arguments of `error(message, e.stack)`, ... ```
  (M11: elsewhere `ConsoleLogger` prints it as a message or reads it as the context),
  ``` `flush()` of `Logger` is not supported yet ```
  (any method but the six levels), ``` `this.logger` is a `Logger` of @nestjs/common: only its lines can be written here (`this.logger.log(...)`) ```,
  ``the context of `new Logger(context)` must be a string here: ...``,
  ``the options of `new Logger(context, options)` must be written here: `{ timestamp: true }` ``,
  ``` `timestamp` is the only option of `new Logger(context, options)` ```,
  ``the `timestamp` option must be `true` or `false` written here``. Since M16 b4,
  `providers: [Logger]` and a `Logger` injected through the constructor (e-invoice-eu's
  `private readonly logger: Logger`) are supported: Nest makes `new Logger()` for the
  module (its optional `String`/`Object` parameters resolve to nothing), so the injected
  logger writes its lines without a context, as a field `new Logger()` does. A module that
  injects one without providing it fails at startup as in Nest (NU0009). A `Logger`
  passed as a value (to a function, to a library) stays the ``this.logger` is a `Logger`
  ...`` diagnostic above
- ``only `key: value`, shorthand and spread properties are supported in object literals yet``,
  `computed and private property names are not supported yet`,
  ``` `__proto__` keys are not supported ```, `this property is not supported`

### e-invoice-eu's Nest forms (M16 b4)

Supported since M16 b4, compared with real Nest by `difftest/apps/einvoice-nest`
(e-invoice-eu's modules, main.ts and interceptor with its library replaced by app code),
`difftest/apps/sample-19-auth-jwt` (the official sample's src) and `zone-load`:

- the request destructured: `const { method, originalUrl } = request` (also `@Req()`
  and `context.switchToHttp().getRequest()` itself), each element read as
  `request.<key>` is (``a `...rest` element in a pattern of the request is not supported:
  it would copy the properties Express sets``);
- the request passed to a method of the application whose parameter is typed with
  Express's `Request` (19-auth-jwt's `this.extractTokenFromHeader(request)`); anything
  else passed there is ``` `request` of `m()` is typed with Express's `Request`: only the
  request (...) can be passed to it here ```;
- `const response = context.switchToHttp().getResponse()` read as `response.statusCode`
  (200 before the guards passed, the route's status after them, what `res.status()` set,
  the status of a response sent); any other use is
  ``only `response.statusCode` of the response can be read here``;
- `array[i] = value` with an array and a number index (their types): an element, or the
  next one (`push`); a hole, a negative or fractional index stays a refusal at run time
  (500 + log), as for other array writes;
- `res.send(buffer)` (above), `providers: [Logger]` and an injected `Logger` (above),
  `extends ConfigService` and several `ConfigModule.forRoot()` calls (NU0010 below).

A library the build does not read is named where the application uses it (NU0010, M16
b4), instead of the generic `this call is not supported yet` / ``is not a parameter or a
local of this method`` (a declaration in a package's or a workspace library's `.d.ts`;
type packages (`@types/*`), Nest's packages, Prisma's generated clients and the packages
nest-ultrafast reads parts of, such as rxjs, typeorm and express, keep the subset's
messages):
``` `yaml.load()` is code of the package js-yaml: calling it is not supported ```,
``` `mappingSchema` is a value of the package @e-invoice-eu/core: reading it is not supported ```,
``` `CoreMappingService` is a class of the package @e-invoice-eu/core, not of this application: `new` is supported for classes of this application only ```,
``` `ValidationError` is a class of the package ajv: `instanceof` with it is not supported ```.

Bootstrap (NU0006): a throw while the application's files load (module-level code, a
`new X()` of a decorator, a dynamic module's argument) ends the binary with status 1, as
Node's uncaught exception does, whatever a `.catch()` handler of `bootstrap()` would set
(it is not attached yet). Calls of the bootstrap function with different handlers
(`if (c) bootstrap(); else bootstrap().catch(h)`) are refused: ``calls of the bootstrap
function with different `.catch()` handlers (or one without) are not supported yet:
nest-ultrafast runs one handler for a failed start, whichever call failed``.

### Timer globals and functions that run later (M17b)

Since 0.14.0. `setTimeout()`, `setInterval()`, `clearTimeout()` and
`clearInterval()` of Node are built-ins found by their declaration (`builtins.mjs`
`isTimersGlobal`: `@types/node`'s `declare module "timers" { global { ... } }` up to 24.x,
the top-level `declare global` of `web-globals/timers.d.ts` from 25.x, and lib.dom's), and
the methods of the `Timeout` they return (`ref`, `unref`, `hasRef`, `refresh`, `close`) by
`interface NodeJS.Timeout`. The callback of `setTimeout()`/`setInterval()` and the `onTick`
of cron's jobs are function values the runtime calls later: an arrow function written there
runs on a copy of the variables it reads, taken when it is made (M14's rule for
`$transaction`, [architecture.md](architecture.md#functions-that-outlive-their-call-m17b)).
Located `NU0004`s, with the exact text:

- `` arguments of `setTimeout()` after the delay (passed on to the callback) are not
  supported yet: read those values in the arrow function instead `` (at the third argument);
- `` the callback of `setInterval()` must be an arrow function written here (`async (x) => {
  ... }`) `` (a method reference, a local function `const`, a parameter);
- `` a string as the callback of `setTimeout()` is not supported: Node refuses it with
  `ERR_INVALID_ARG_TYPE` `` (lib.dom's declaration);
- a variable read while its own declaration is computed: `` `t` is read by a function made
  while its own declaration is computed: the function copies the variables it reads when it
  is made, and `t` has no value yet then (V8 reads it when the function runs); store it where
  the function reads it when it runs, such as a field (`this.timer = setTimeout(...)`) ``,
  and the same for a variable declared after the function (`` `later` is declared after the
  function that reads it is made: ... ``);
- a reassigned local or a `for (let i ...; i++)` loop variable: `` `n` is assigned in this
  method: a function stored for later may only use variables that are never reassigned ``;
  assigning an outer local inside: `` `n` is a variable of the enclosing function: the
  callback of `setTimeout()` cannot assign it yet (the value it returns can carry it out) ``
  (`for (const x of xs)` is accepted: each iteration has its own binding in V8 too);
- a `Timeout` as a number or a string (unary `+`/`-`, binary operators other than `===` and
  `!==`, template spans, `String(t)`, `Number(t)`): `` a `Timeout` used as a number or a
  string is not supported: Node gives its async id (`[Symbol.toPrimitive]`), which
  nest-ultrafast does not reproduce ``; `` `JSON.stringify()` of a `Timeout` is not supported:
  Node throws its circular-structure `TypeError`, whose text is not reproduced ``; `` printing
  a `Timeout` is not supported: its `util.inspect` form (Node's internal fields) is not
  reproduced ``; the same for a value that holds one a level down, a property of its type or
  an element of its array or tuple type (`` `JSON.stringify()` of a value that holds a
  `Timeout` (its property `t`) is not supported: ... ``, `` printing a value that holds a
  `Timeout` (an element) is not supported: ... ``, at the property or element where it is
  written), and a route handler that returns one (`` returning a `Timeout` from a route
  handler (Nest sends it with `JSON.stringify()`) is not supported: ... ``). What the types
  do not show (a value typed `any`, or deeper down) answers 500 and a log line at run time;
- `` `setImmediate()` is not supported yet `` (also `clearImmediate()` and `queueMicrotask()`).

An error that escapes a timer callback ends the process with status 1 as in Node: a
synchronous throw at once, a rejected promise of an `async` callback once the microtask
queue is empty ([known differences](#known-differences) has what is printed). A refusal at
run time inside a callback (`nest-ultrafast: a timer callback stopped: ...`) does not end the
process, as for M17's jobs. With a copy of `difftest/apps/schedule-dynamic` and a probe
controller (at `5216f6b`, help lines left out):

```
error[NU0004]: arguments of `setTimeout()` after the delay (passed on to the callback) are not supported yet: read those values in the arrow function instead
  --> src/probe.controller.ts:22:31
error[NU0004]: `t` is read by a function made while its own declaration is computed: the function copies the variables it reads when it is made, and `t` has no value yet then (V8 reads it when the function runs); store it where the function reads it when it runs, such as a field (`this.timer = setTimeout(...)`)
  --> src/probe.controller.ts:28:47
```

`void p` and a promise left alone stay refused with the messages above
(`this expression is not supported yet`, `this promise must be awaited or returned here`):
fire-and-forget promises need Node's unhandled-rejection crash, a candidate for M17c.

### Server-sent events (M20)

Since 0.16.0. An `@Sse(path)` handler may return, or resolve to, an
Observable of RxJS built from `interval(ms)`, `timer(ms)`, `of(...values)`, `from(value)`
or `EMPTY`, through `.pipe(...)` with `map(callback)`, `filter(callback)`, `take(count)`
and `tap(callback)` (`handler.mjs` `rxSource`/`rxOperator`; Nest's stream:
[architecture.md](architecture.md#server-sent-events-m20)). Each other form is a located
diagnostic carrying the help ``an `@Sse()` handler returns an Observable of RxJS built
from ...``: another RxJS function or operator (NU0004 at its name), a scheduler or a
second argument of `interval()`/`timer()`, `timer()` of a `Date`, `from()` of a
stream or another async iterable, a spread argument of `of()`, and an
Observable kept in a variable, passed or used anywhere but as the value of the handler's
own `return` (NU0004); the options of `@Sse()` (NU0001: `maxPendingDataLength` acts only
on a client that stops reading, a [known difference](#known-differences)); `@Res()` on an
`@Sse()` route (NU0003); and interceptors on one, of the method, the controller or the
application (NU0001: Nest wraps the handler's Observable in the chain's, which the
one-value interceptor model does not hold). An `intercept()` keeps `map` and `tap` only.
From `crates/nest-ultrafast-cli/tests/sse.rs` (each line carries the help above):

```
error[NU0001]: the options of `@Sse()` are not supported yet
  --> src/app.module.ts:14:13
error[NU0004]: only the RxJS operators `map(callback)`, `filter(callback)`, `take(count)` and `tap(callback)` are supported in an `@Sse()` handler yet
  --> src/app.module.ts:17:60
error[NU0004]: `interval()` takes one number of milliseconds here
  --> src/app.module.ts:19:55
error[NU0004]: `timer()` takes one number of milliseconds here
  --> src/app.module.ts:21:48
error[NU0004]: `from()` takes one value here
  --> src/app.module.ts:23:64
error[NU0004]: a spread argument of `of()` is not supported yet
  --> src/app.module.ts:25:75
error[NU0004]: an Observable is supported here only as the value the `@Sse()` handler returns
  --> src/app.module.ts:27:50
error[NU0003]: `@Res()` on an `@Sse()` route is not supported yet
  --> src/app.module.ts:29:5
error[NU0001]: an `@Sse()` route with `@UseInterceptors()` is not supported yet
  --> src/app.module.ts:30:3
```

The same test file checks that the supported forms pass, that an interceptor of the
controller (``an `@Sse()` route of a controller with `@UseInterceptors()` is not supported
yet``, at each `@Sse()` route) and a global one (``an `@Sse()` route with a global
interceptor is not supported yet``) are refused, and that `take()` stays refused in an
`intercept()`. Negative control: with `collect.mjs` and `handler.mjs` of `bbd3bc7`
(before the `@Sse()` work) three of the four fail; the fourth guards a refusal that
predates M20.

### WebSocket gateways (M24)

A class with `@WebSocketGateway()` in `providers` (with or without `@Injectable()`) runs
in an application on Express, on Socket.IO (`IoAdapter` of `@nestjs/platform-socket.io`,
Nest's default) or on `app.useWebSocketAdapter(new WsAdapter(app))` of
`@nestjs/platform-ws`. How it runs: [architecture.md](architecture.md#websocket-gateways-m24).
This section is about `WsAdapter`, the [next](#gateways-on-socketio-m24) about Socket.IO;
messages, guards, pipes, interceptors, filters and hooks are the same on both. Supported,
each compared with real Nest by [`difftest/ws.mjs`](difftest.md#websockets-difftestwsmjs):

- `@WebSocketGateway(port?, options?)` with `path`, `host` and `maxPayload`, literal or
  computed when the application starts (`Number(process.env.WS_PORT)`, a `const` of the
  file). Without a port, or with 0, a gateway shares the application's port. The options
  only Socket.IO reads (`cors`, `transports`, ...) are taken and change nothing, as in Node.
- `new WsAdapter(app, options)` with `maxPayload`, `maxSendBufferSize` and
  `maxConcurrentMessages`.
- `@SubscribeMessage(event)` methods with `@MessageBody(key?, ...pipes)`,
  `@ConnectedSocket()`, decorators of `createParamDecorator()`, or no decorators
  (`(client, data)`). They may return a value, `{ event, data }`, a promise, or an
  Observable of `of`, `from(value)`, `interval`, `timer` or `EMPTY` through `map`,
  `filter`, `take` and `tap`.
- `@UseGuards`, `@UsePipes`, `@UseInterceptors` and `@UseFilters` on the gateway and its
  methods, and the global ones, except filters: Nest does not apply those to gateways.
  Exception filters are classes with `@Catch()`, on their own or extending
  `BaseWsExceptionFilter`; around HTTP routes `@UseFilters` is still refused.
- `context.switchToWs()`, `context.getType()`, `context.getArgs()` and `getArgByIndex()` (on
  routes too), `throw new WsException(...)`, and `exceptionFactory` of `ValidationPipe` (from
  `@nestjs/common` 12.2.0). `throw new X(...)` of a class that extends `WsException`, if its
  constructor does nothing but call `super(...)`; `instanceof X` and `@Catch(X)` are refused.
- `@WebSocketServer()`, `afterInit()`, `handleConnection(client, request)` and
  `handleDisconnect(client, reason)`, also written `(client, ...args: any[])` as in Nest's
  interfaces; a gateway injected into services and controllers, and
  `this.gateway.server.clients` there.
- Handlers, hooks and `@WebSocketServer()` of a base class. An override with
  `@SubscribeMessage()` repeats the decorators of its base method's parameters: Nest reads
  those too.
- `@OnEvent()`, `@Cron()`, `@Interval()` and `@Timeout()` on a gateway's methods.
- Listeners on a client: `on()`, `once()`, `addListener()`, `off()` and `removeListener()`
  of `message`, `close`, `error`, `ping` and `pong`, in the order Node calls them with
  Nest's own: those added in `handleConnection()` get a message before its handler, later
  ones behind it. The listener is a function written there, a `const` of the function, or a
  function of the module; `this` in it is refused (write the client's variable).
- Of a client: `send(data, options?)` of whatever the value is when it runs, as ws sends
  it, `close(code?, reason?)`, `terminate()`, `ping(data?)`, `pong(data?)`, a callback of
  `send()`, `ping()` and `pong()`, `readyState` and its constants,
  `bufferedAmount`, `protocol`, `extensions`, `isPaused`, `binaryType`, `url` (`undefined`,
  as on every client of a server), comparison, keys of a `Map` or `Set`, and properties the application sets on it. Of the server: `clients`.
  Of the request: `url`, `method`, `headers` and `socket.remoteAddress` (as it was when the
  client connected; Node may answer `undefined` once it has left).

Each other form is a located diagnostic. Another member of these objects is refused by
its name (NU0004), for a client typed `any` too: it is known by its place in a message
handler or hook. From `crates/nest-ultrafast-cli/tests/gateways.rs`:

```
error[NU0001]: a gateway in an application on Fastify is not supported yet
  --> src/app.module.ts:7:1
error[NU0001]: compressed messages (`perMessageDeflate`) are not supported yet
  --> src/app.module.ts:7:21
error[NU0003]: `@Ack()` is not supported: an acknowledgement is part of Socket.IO, and with `WsAdapter` the parameter is `undefined`
  --> src/app.module.ts:10:5
error[NU0004]: `removeAllListeners()` of `WebSocket` (ws) is not supported yet
  --> src/app.module.ts:11:12
error[NU0006]: `OwnAdapter` extends `WsAdapter`: an adapter of the application's own is not supported yet
  --> src/main.ts:8:27
error[NU0006]: `gracefulShutdown` of `WsAdapter` is not supported yet: without it, the clients are closed when the application shuts down
  --> src/main.ts:8:48
```

The same file has the rest: `messageParser`,
`gracePeriod`, `unclaimedUpgradeTimeout`, `verifyClient`, `handleProtocols`, `namespace`,
two `@SubscribeMessage()` on one method (NU0001), HTTP decorators in a gateway, printing
a client or an array, `Set` or `Map` that holds one (`this.server.clients`), returning or
stringifying a client, `emit()` and `close()` of the server, other RxJS operators and sources, and a filter without `@Catch()`.

Where neither the type nor the place says that a value is a client, a request or a server
(`const c: any = this.byId.get(id); c._socket`), the build takes it for a value of the
application's. Such a member, and printing such a value, is refused when that code runs: the
client gets the error reply of a failed handler, and the log says ``nest-ultrafast does not
support `_socket` of `WebSocket` (ws) yet``.

Gateways need `@nestjs/websockets` and `@nestjs/platform-ws` `>=12.5.0 <13.0.0`, both at
the version of `@nestjs/core`, and the `ws` that the adapter loads at `>=8.22.1 <9.0.0`
(NU0010). What Nest answers otherwise in a release of that range follows the installed one.

#### Gateways on Socket.IO (M24)

Without `app.useWebSocketAdapter()`, or with `new IoAdapter(app)` (and its options
`maxConcurrentMessages` and `maxWaitingMessages`), as in Node. Compared with real Nest by
[`difftest/io.mjs`](difftest.md#socketio-difftestiomjs):

- `@WebSocketGateway(port?, options?)` with `namespace` (a string), `path`, `cors`,
  `transports`, `cookie`, `serveClient`, `pingInterval`, `pingTimeout`, `upgradeTimeout`,
  `connectTimeout`, `maxHttpBufferSize`, `maxBufferedChunks`, `httpRequestBodyTimeout`,
  `allowUpgrades`, `httpCompression` and `addTrailingSlash`, literal or computed when the
  application starts. Several gateways share a namespace, a path or a port as in Nest: the
  options of the first one count.
- Acknowledgements: a returned value, `@Ack()`, the third parameter without decorators,
  `ack?.()`; the callback of `emit()`, `emitWithAck()` and `timeout()`.
- Of a client (`Socket`, `any` or untyped): `id`, `emit`, `send`, `join`, `leave`, `rooms`,
  `to`, `in`, `except`, `broadcast`, `volatile`, `local`, `compress`, `timeout`,
  `disconnect`, `data` (also `data[key]`), `handshake`, `request.headers`, `request.url`,
  `request.method`, `conn.transport.name`, `conn.remoteAddress`, `conn.readyState`, `nsp`, `connected`, `disconnected`, `recovered`, and
  properties the application sets on it.
- Of a `Server` or `Namespace`: `emit`, `to`, `in`, `except`, `volatile`, `of(name)`,
  `sockets`, `fetchSockets()`, `allSockets()`, `socketsJoin()`, `socketsLeave()`, `disconnectSockets()`,
  `name`, `adapter.rooms`, `adapter.sids` and `engine.clientsCount`.
- `emit(event, ...list)` with an array, a string, a `Set` or a `Map`.
- Listeners on a client: `on()`, `once()`, `addListener()`, `off()` and `removeListener()` of
  `disconnect`, `disconnecting`, `error` and any event of the client's own, by a name written
  there, in the order Node calls them with Nest's own handlers.
- Middleware: `use((client, next) => { ... })` of a `Server` or `Namespace`, also `async`,
  with `next()`, `next(new Error(...))`, `next(error)` of a caught error, or an object with
  `message` and `data`. The function is written there. Listeners it adds to the client hear
  their event in front of Nest's own. What is refused while it runs is logged, and the client
  gets `connect_error` with `Internal server error`. A second `next()` has no effect and is
  logged; behind `next(error)` Node runs `handleConnection()` for the refused client, the
  binary does not.

Refused, from `crates/nest-ultrafast-cli/tests/gateways/io.rs`, which has each message with
its line and column:

```
error[NU0001]: dynamic namespaces (a regular expression or a function as `namespace`) are not supported: write the name as a string
  --> src/app.module.ts:5:32
error[NU0001]: `perMessageDeflate` is not supported: the compressed bytes would differ from those of Node's zlib
  --> src/app.module.ts:5:21
error[NU0004]: `close()` of `Socket` (engine.io) is not supported: use `client.disconnect(true)`
  --> src/app.module.ts:10:17
error[NU0004]: `use()` of `Server` (socket.io) takes a middleware that is written there: `(client, next) => { ... }`
  --> src/app.module.ts:10:21
error[NU0006]: `RedisIoAdapter` extends `IoAdapter`: an adapter of the application's own is not supported yet: pass `new IoAdapter(app)`, and set the options in `@WebSocketGateway()`
  --> src/main.ts:8:27
```

On both adapters, guards that read an HTTP request are refused around messages (NU0001):
`AuthGuard()`, and `ThrottlerGuard` (also as `APP_GUARD`, and a class that extends it), which
counts by `req.ip`. In Nest all clients of a gateway then share one limit, and the client that
passes it reads `Internal server error`. `@SkipThrottle()` on the gateway, or on each of its
message handlers, leaves its messages out, as in Nest; throttlers with names need them all
there (`@SkipThrottle({ short: true, long: true })`), and the message says which. Names that are
not written as literals are not seen at build time: each message is then answered with
`Internal server error`, and a line in the log says why.

`forwardRef()` is refused as everywhere, so a gateway and a service cannot inject each
other: the container creates each provider after what it needs.

Also refused: other adapters (`server.adapter(createAdapter(...))`, Redis), `allowEIO3`,
`connectionStateRecovery`, `allowRequest`, functions as `cors` or `cors.origin`, the
transport `webtransport`, listeners on a server or namespace (`server.on('connection')`),
`onAny()`, `client.use()`, and `serverSideEmit()`; printing, copying or listing the properties of these objects. Outside UTC,
`handshake.time` is refused when it is read (the runtime has no text of a local time).
An adapter class that nothing passes to `app.useWebSocketAdapter()` does not matter (sample 02).

They need `@nestjs/websockets` and `@nestjs/platform-socket.io` `>=12.5.0 <13.0.0` at the
version of `@nestjs/core`, with socket.io `>=4.8.4 <4.9.0`, engine.io `>=6.6.13 <6.7.0`,
socket.io-parser `>=4.2.7 <4.3.0` and socket.io-adapter `>=2.5.5 <2.6.0` (NU0010).

### Top-level code of files other than the entry file

Since 0.15.0. Node runs every top-level statement of every file it
loads, when the file loads. The binary runs the entry file's top level as code (the
bootstrap's rules, [NU0006](#nu0006-unsupported-bootstrap)) and, of the other files, only the
module-level values that translated code reads ([the module scope](#nu0004-unsupported-method-body),
in Node's order). Before, everything else in those files was neither run nor refused, a
silent difference: a `console.log()`, a `process.env.X = ...`, a call of the application's
function, a `Logger` line, an IIFE, `if`/`for`/`try` blocks, a mutation of a module-level
value (`Object.assign()`, `push()`, `box.n = 5`), a package's call (`dayjs.extend()`,
`registerEnumType()`, `inspect.defaultOptions.depth = 0`), a top-level `await`, and a `throw`
while the file loads (Node exits with status 1, the binary served). Now they are NU0004, at the
statement or the call (`handler.mjs` `checkModuleStatements`, after the code is compiled):

- every top-level statement of a file Node loads other than the entry file, except imports
  and exports of bindings, types, interfaces and `declare`, function, class and `enum`
  declarations, variable statements, namespaces holding only those, and expressions without
  an effect (`'use strict'`, `x`, `void x`): `` the call `console.log()` at the top level of a
  file is not supported yet: Node runs it when its file loads, and the binary does not run the
  module-level statements of files other than the entry file yet ``, also `` the assignment to
  `process.env.MODE` ``, `` the update of `box.n` ``, `` the call of a function where it is
  written (`(() => ...)()`) ``, `` the `await` of `Promise.resolve(3)` ``, `` the `if`
  statement ``, `` the `for...of` loop ``, `` the `try` statement ``, `` the `throw`
  statement ``, `` the block `` and so on (since `31fb6a2` `` the assignment to `shared.a` `` for
  every assignment operator, `*=` and `??=` too, and `` the `using` declaration of `res` at the
  top level of a file is not supported yet: Node calls its value's `[Symbol.dispose]()` when the
  file has loaded, and the binary does not run the module-level statements of files other than
  the entry file yet ``);
- a module-level `const`, `let` or `var` that translated code does not read, whose
  initializer has an effect (since `31fb6a2`: anything outside the pure grammar of the
  [default-deny item](#default-deny) below; the common reasons): it calls a function, method or
  class of the application, a `console` method, a method of Nest's `Logger`, a `process` method
  other than those that only read (`cwd()`, `uptime()`, `hrtime()`, `memoryUsage()`, ...), a
  function where it is written, the application's function as the tag of a template
  (`` tag`x` ``) or a built-in that is not pure at load time (next item), or it assigns (with
  any assignment operator: `*=`, `|=`, `**=`, and `` can assign `shared.z` (`||=`) `` for the
  logical ones), updates or deletes something
  (the initializer itself, the bodies of functions called where they are written and of the
  callbacks a pure built-in calls; not the functions it only makes: arrows, function
  expressions and the methods, getters and setters of an object literal run when they are
  called, so `export const helpers = { hello() { console.log('hello') } }` passes):
  `` `made` is not supported yet: Node computes it when its file loads, which calls `make()` of
  the application, and the binary computes only the module-level values that translated code
  reads, which `made` is not ``. In an application with other diagnostics, a value that its
  code names outside its declaration is held back: the code that reads it may be what was
  refused, and it is reported once that code compiles (an application without other
  diagnostics, the only kind that builds, gets every one). `export default <expression>`
  gets the same rule (`` `export default` of a value whose computation calls a function where
  it is written is not supported yet: ... ``), so `export default registerAs(...)` of
  `@nestjs/config` stays supported, and so do CommonJS's exports in a `.js`/`.cjs` file
  (`module.exports = { parse }`, `exports.x = value`). Since `61d7f90` the defaults and
  computed keys of such a value's binding pattern count by the same rule (Node runs a
  default while it destructures the value, when that member is `undefined`, and a computed
  key always): `` `{ z = make() }` is not supported yet: Node destructures it when its file
  loads, running the default `make()` of its pattern when that member is `undefined`, which
  calls `make()` of the application, and the binary computes only the module-level values
  that translated code reads, which `{ z = make() }` is not `` (also `` computing the key
  `[make()]` of its pattern ``, at any depth of the pattern); an `await` there is the `await`
  item below. Before, only the initializer was read: the candidate's fourth verification (at
  `d16353f`) measured `const { y = (process.env.MODE = 'pattern') } = {}` giving `"pattern"`
  in Node and `null` in both modes, and the line of a logging default lost;
- a call of a built-in of JavaScript or Node in such a value counts as an effect unless it
  changes nothing outside the value it returns. `builtins.mjs` lists those (`LOAD_TIME_PURE`,
  `isLoadTimePure()`): conversions and checks (`String()`, `Number()`, `Symbol()`,
  `parseInt()`, `Array.isArray()`), the methods of strings and numbers, `Math.*`,
  `JSON.parse()`/`stringify()`, `Object.keys()`/`values()`/`entries()`/`fromEntries()`/`create()`,
  the array methods that read or make a new array (`map()`, `filter()`, `slice()`,
  `concat()`, `includes()`, `join()`, `reduce()`, `forEach()`), the reads of `Map` and `Set`,
  `new Map()`/`Set()`/`Date()`/`RegExp()`/`URL()`/`Error()`, `path.join()`/`dirname()`/`resolve()`,
  `url.fileURLToPath()`, `util.format()`/`promisify()`, `Buffer.from()`, `crypto.createHash()`/
  `randomUUID()` and the `os` reads. The ones that change their receiver or first argument
  (`LOAD_TIME_MUTATES`: `push()`, `sort()`, `splice()`, `map.set()`, `set.add()`,
  `Object.assign()`, `Object.freeze()`, `Object.defineProperty()`) count only when that value
  is not one the same computation just made (`Object.assign({}, defaults, ..)`,
  `[3, 1, 2].sort()`, `Object.keys(x).sort()`, `new Map().set(..)`, a `reduce()` into `{}`).
  Every other built-in counts: `list.push(4)`, `Object.assign(defaults, ..)`,
  `Object.assign(process.env, ..)`, `Reflect.set()`, `registry.set()`, `promise.then()`,
  `fs.writeFileSync()`, `setTimeout()`, `require()`: `` `n` is not supported yet: Node computes
  it when its file loads, which calls `list.push()`, and the binary computes only the
  module-level values that translated code reads, which `n` is not ``. The callbacks a pure
  built-in calls before it returns (`map()`, `forEach()`, `reduce()`, `sort()`,
  `JSON.parse()`'s reviver, `replace()`'s function) are load-time code; there, assigning the
  callback's own variables or a value it just made is not an effect, and passing the
  application's function by name is one (`` calls `double()` of the application (through
  `list.map()`) ``), as is passing `console.log` or `set.add` (`` calls `console.log()` ``).
  Since `31fb6a2` a callback's parameter is what it is given where that is known (the elements
  of the array literal it iterates, also one its function builds with `push()`, and the
  arguments of a followed function): `[console.log].forEach((f) => f('x'))` calls
  `console.log()`; one that is not known counts (`` calls `validator()` (the binary cannot tell
  that this has no effect) ``) unless a package declares its type (`CustomDecorator`): a
  package's code. Before `193ec39` every built-in was left alone like
  a package's call, and the verification of the 0.15.0 candidate (`15e1b75`) saw
  `list.push(4)`, `Object.assign(defaults, { retries: 3 })`, `Object.assign(process.env, ..)`,
  `Object.defineProperty()`, `Reflect.set()`, `Map#set()` and `forEach()`/`then()` with logging
  callbacks run in Node and not in the binary, `check` passing; a tagged template of the
  application's function was not read as its call; and `15e1b75` refused an object literal's
  logging method (`` `helpers` ... which calls `console.log()` ``, which Node does not call
  there), where `88d94fb` passed;
- `await` in the initializer of a module-level value (top-level `await` of an ES module)
  outside the entry file's [bootstrap](#top-level-bootstrap), read or not: `` `await` in the initializer of a module-level value is not supported yet: Node
  waits for it while the file loads (top-level `await` of an ES module), and the binary computes
  module-level values without waiting ``. A value a route read ended `check` before with the
  lowering's unlocated `` `await` outside an async function `` (exit 2);
- the static field initializers and `static { }` blocks of every class a file Node loads
  defines, the entry file included (class declarations, class expressions of the top-level
  code outside functions, and, since `193ec39`, class expressions inside the parts of a class
  that run when it is defined, such as `static Inner = class { static { ... } }` or a class
  made in a `static { }` block): Node runs them when the class is defined. A `static { }`
  block with a statement that has an effect by the rules above: `` the static block of
  `Plain` is not supported yet: Node runs it when the class is defined, and the binary does
  not run static blocks yet ``; and a static field that translated code does not read whose
  initializer has an effect by the unread-value rule (`new this()` counts as creating a class
  of the application): `` `Plain.noted` is not supported yet: Node computes this static field
  when the class is defined, which calls `note()` of the application, and the binary computes
  only the static fields that translated code reads, which `Plain.noted` is not ``, held back
  in the same way while other diagnostics exist. A static field translated code reads is
  computed like a module-level value, in Node's order; pure ones (`static readonly X = 'x'`,
  `static Y = [1, 2]`, `Reflector.createDecorator()`, `new Logger('X')`), arrow functions and
  blocks without an effect pass. The static blocks of providers, controllers and classes
  created with `new` keep their NU0007 and are reported once. Before, every one of these passed
  `check` and the binary left it out: a probe app (statics with `console.log()`, a
  `process.env` write, an application function, `Logger.log()`, `new Box()` of a class with a
  logging constructor, an IIFE, `static { }` blocks, on a provider, a controller, a class
  created with `new`, a DTO, plain classes, a class expression and the entry file's class)
  printed 15 lines at startup under Node 26.15.0 and Nest 12.6.3 and one in the binary (engine
  mode; the static field the route reads), with equal responses; with only the forms that
  pass, Node's and the binary's output are the same in both modes;
- since `193ec39`, the rest of what runs when a class or an `enum` is defined, of the same
  classes: the application's decorators of a class, its members and their parameters, an
  `extends` expression, a computed member name, and the members of a (non-`const`) `enum` of a
  file other than the entry file. Here the application's functions are followed rather than
  counted: Node calls an application's decorator with its class (a factory first, then the
  decorator it returns), and its code, the arguments, the `extends` expression, the name or
  the member's initializer, and the application's functions they call (to a depth of four)
  have an effect by the rules above or not. With one: `` `@Handler()` is not supported yet:
  Node calls this decorator when `OnCreated` is defined, which calls `registry.push()`, and
  the binary does not run the code of the application's decorators: it reads the metadata of
  Nest's decorators and of those made with `SetMetadata()`, `applyDecorators()`,
  `createParamDecorator()` or `Reflector.createDecorator()` `` (also `` assigns
  `process.env.MODE` ``, `` assigns `descriptor.value` `` of a decorator that wraps a method,
  `` calls `console.log()` ``), `` the `extends` clause of `Ext` is not supported yet: Node
  computes it when the class is defined, which calls `console.log()`, and the binary does not
  run it ``, `` the computed name `[key()]` of `Keys` is not supported yet: ... `` and
  `` `E.A` is not supported yet: Node computes this enum member when its file loads, which
  calls `console.log()`, and the binary computes only the members of an enum that are
  constants `` (one translated code reads is refused where it is read, as before). Decorators
  of packages (Nest's, class-validator's, TypeORM's, Swagger's) pass, and so do the
  application's decorators that only return or apply them (`(...roles) => SetMetadata('roles',
  roles)`, `applyDecorators(...)`, `Transform(fn)(target, key)`, `createParamDecorator(fn)()`),
  a factory changing a value it made, a package base (`extends PassportStrategy(Strategy)`) and
  a base or argument made by functions without an effect. Since `31fb6a2` a package
  decorator's arguments are checked by the same rule (Node computes them when the class is
  defined, the binary only those it translates, when the application starts): `` `@Module()` is
  not supported yet: Node computes and applies this decorator of a package when
  `SecurityModule` is defined, which calls `mkdirSync()`, and the binary does not run that code
  then: of a package's decorators it computes only the arguments it translates, when the
  application starts ``; and the decorators `applyDecorators()` applies are followed, by call,
  by reference or spread (`applyDecorators(Handler(n), SetMetadata('k', n))`). A decorator already refused where it is used or declared
  (NU0001, NU0003) is reported once. Before, every one of these passed `check` and the binary
  left it out: the verification of the 0.15.0 candidate (`15e1b75`) measured a registry class
  decorator giving `{"handlers":1}` in Node and `{"handlers":0}` in both modes, a decorator
  writing `process.env.MODE` giving `"decorated"` against `null`, and the lines of method and
  property decorators, `extends f()`, `[key()]` and `enum E { A = n() }` lost; the gap was
  older than 0.15.0's changes (the same at `88d94fb`). Since `61d7f90` an application's
  class or member decorator is refused too when the function Node calls as the decorator
  (the value of `@X`, or what the factory of `@X()` returns, followed through the
  application's functions, the values they make and the arguments they are given, by the
  same symbols as above) can return anything but `undefined`: TypeScript's `__decorate`
  puts a class decorator's result in place of the class, and defines a method, accessor or
  property with the property descriptor its decorator returns, and the binary does not run
  the application's decorators. `` `@Wrap()` is not supported yet: Node defines the method
  `greet` of `Util` with the property descriptor this decorator can return (`({ ...d, value:
  () => 'wrapped' })`), and the binary does not run the application's decorators `` (also
  `` Node replaces the class `Util` with the value this decorator can return (`class extends
  C { ... }`) ``, and `a promise` for an `async` decorator). It passes when every value it
  returns is `undefined` or `null`, which reflect-metadata's `Reflect.decorate` (Nest loads
  it; `__decorate` hands it the decorators) ignores: no `return` value, `return undefined`,
  `return null`, `void x`, an expression typed only `undefined` or `null`, a call of a
  function a package or the platform declares to return `void` (`(t) =>
  Reflect.defineMetadata('k', 1, t)`), or, since `af8ffbf`, a call of the application's
  function whose every `return` is one of these or that has none (`(t) => mark(t)` with
  `function mark(t): void { ... }`, followed with its arguments bound). A value typed `void`
  that the check does not follow is still refused (a function typed to return `void` may
  return anything: `const swap: (C: any) => void = (C) => class extends C {}`), and so is
  `false` (`Reflect.decorate` throws a `TypeError` on it); a parameter decorator's result
  passes, since TypeScript's `__param` drops it. `applyDecorators()` hands on what the class,
  method and accessor decorators it applies return from @nestjs/common 12.6.1 on (before, it
  drops it; probed with 12.6.0 and 12.6.3), so those count by the installed release: `` ...,
  from a decorator that `applyDecorators()` applies, which returns their results from
  @nestjs/common 12.6.1 on ``. Since `af8ffbf` `applyDecorators` is recognised by the value
  the callee resolves to, through the application's `const`s, destructuring, object literals
  and conditionals (`const compose = applyDecorators`, `const { applyDecorators: ad } =
  common`), as well as imports, re-exports and namespace members, for this rule and for the
  effects of the decorators it applies. On a provider or a controller such a decorator was NU0001
  already; on any other class it passed `check`, and the candidate's fourth verification (at
  `d16353f`) measured `"wrapped"` and `"swapped"` in Node against `"plain"` in both modes (the
  same at `88d94fb`);
- <a id="default-deny"></a>since `31fb6a2`, "has an effect" in every item above is a
  best-effort default-deny over the application's own code (`LoadTime` in `handler.mjs`; why:
  [architecture.md](architecture.md#module-scope)): the code is meant to pass only when every
  node of it is in an explicit pure grammar, any other node being an effect, named when there is a reason and otherwise `` evaluates `x` (the binary cannot
  tell that this has no effect) `` (`` calls `x()` (...) `` for a call). The grammar: literals,
  templates of pure parts, reads of bindings and properties, operators other than assignment
  (`typeof`, `void`, unary, binary, conditional), object and array literals of pure parts,
  functions and classes that are only defined, a `throw` (a known difference: Node fails the
  load), and calls and `new`s whose callee is a pure built-in (the item above), a package's
  function or class, or, where a class or `enum` is defined, a function or class of the
  application whose code is pure by the same grammar (followed to a depth of four, its
  parameters bound to the arguments, a constructor's `this` a value it made). Callees and
  decorators resolve through the TypeScript checker's symbols, through imports and
  re-exports, `const` aliases, destructuring, object literals, element access, conditionals and
  comma expressions, and the message names what is called: `const log = console.log; log('x')`
  `` calls `console.log()` ``, `(0, Object.assign)(shared, ..)` and `const { assign } = Object;
  assign(shared, ..)` `` call `Object.assign()` ``, and `const H = Handler; @H('a')` is
  `Handler`'s decorator. Counted besides: `await`, `yield`, `using`, `import()`, `require()` of
  a file of the application (a package's or a JSON file is left alone), a call the binary
  cannot resolve (an `any` value, a `let` holding a function). A package is `node_modules`
  (not `@types/node`), a `.d.ts` outside it (a workspace library's build) and an import of a
  package without types. The grammar is the walker's reading of the code, not a proof: where
  it takes a form as pure that is not, the code passes and the binary leaves its effect out,
  and the forms known to do so, with the rest of what the check does not see, are listed under
  [known differences](#known-differences). Since `51807df` (the candidate's third
  verification, at `b8cee81`, measured each of these passing `check` and differing in both
  modes) "a value the computation made", which a write or a mutating built-in may change, is
  narrower: `Object(x)` and `new Object(x)` only of nothing, a primitive or such a value
  (they return an object `x` itself: `Object.assign(Object(shared), ..)` `` calls
  `Object.assign()` ``), a typed array or `Buffer.from()` not of an `ArrayBuffer` (they share
  its memory), a `let`, `var` or parameter only if nothing assigns it again (`let o = {}; o =
  shared; o.a = 8` `` assigns `o.a` ``), and a write through a member of a local object only
  when that member holds such a value too (`const o = { s: shared }; o.s.a = 7` and `this.s.a
  = 12` in a constructor `@SetMetadata('k', new Cfg())` reaches `` assign `o.s.a` ``/`this.s.a`).
  A callback typed `any` or `unknown` given to a built-in that calls it is followed like
  any other (`const f: any = () => console.log('x'); [1].forEach(f)` `` calls `f()` of the
  application (through `[1].forEach()`) ``); a built-in that may call a function later is an
  effect when given one (`` passes a function to `randomBytes()`, which Node may call ``, also
  `randomInt()`); `readFileSync()` passes only without options, with an encoding or the flags
  `'r'`, `'rs'`, `'sr'` (`` calls `readFileSync()` with the flag `'w+'`, which can write the
  file ``; a file descriptor: `` ... with what may be a file descriptor, whose position it
  moves ``); `replace()`, `replaceAll()` and `match()` given a regular expression that is not a
  literal without `y` `` ... with a regular expression whose `lastIndex` it may move ``; and the
  statements of `namespace A.B { }` are checked at any depth. A decorator whose origin the
  binary cannot resolve (`@(decorators.get('c')!)`, `@(list.at(0)!)`, `@registry.Handler()`
  of `const registry = require('./registry')`) is not called a package's any more: `` Node
  computes and applies this decorator when `K` is defined, which ..., and the binary cannot
  tell where this decorator comes from (the application or a package), so it does not run it
  ``. Before, the
  verification of the candidate at `0edc5d7` measured each of these passing `check` and
  differing in both modes: `const v = (shared.a *= 2)` (Node `{"a":2}`, the binary `{"a":1}`),
  `||=`, `??=` (`(process.env.MODE ??= 'patched')`: `"patched"` against `null`), `|=` in an
  `enum` member, `*=` in a static field, a callback and a decorator; `const { assign } =
  Object; assign(shared, ..)`, a destructured `freeze` and `log`, `[console.log].forEach((f) =>
  f('x'))`; a registry decorator reached through `const H = Handler`, an object's property,
  destructuring or a conditional (`1` against `0`); an effectful decorator inside
  `applyDecorators()`; and a top-level `using` whose `[Symbol.dispose]()` logs.

The files are those `checkEnvFileLoads` reads: the ones the entry file's imports reach (the
load order of `loadorder.mjs`) and the ones a package loads (TypeORM's `migrations` glob),
JSON left out. Two holes of that load order closed with it: `module: preserve` emits ES
modules (it was read as CommonJS, so the load order held only the entry file: kan and
goat-it-api), and a side-effect import of a file without imports or exports (`import
'./side'` of a script) is followed. A statement or value that holds a diagnostic already
(dotenv's NU0006, a package's NU0010 at the top level of a file) is not reported again. Left
alone: an unread value computed by a package's call (`const parsed = parse(text)`, `const
observable = of(1)`, `new Logger('X')`), the application's callbacks such a call may run
included: refusing every call-initialized module-level value would hit thousands of pure
sites (the scope probe counted up to 4,032 in the corpus apps and samples, an upper bound),
and those the probe read compute a value and change nothing; the case that differs is a
[known difference](#known-differences), with the other forms this rule does not see.

Why a refusal and not running them: running exactly what Node runs means slotting each
file's top-level code into the module scope's order (the values read today are computed in
that order already), through the IR, LIR, the VM and the native backend, about two to three
days of work, and a package's call inside that code is still a package's code. That is a later
milestone; until then the code another file runs when it loads is refused, but for the
[known differences](#known-differences) this rule does not see (a package's code, the
application's code that the language calls implicitly, and the forms the best-effort check
still takes as pure). None of
the 39 nestjs/nest samples has such code (12 still pass `check`), and none of the difftest
apps; the real-app corpus gets 88 such refusals in 14 apps at `22a6fca`, the static
initializers and blocks (`cd47d1d`) one more, a static block in uhq-panel-os, and the
built-ins, decorators and class definitions (`193ec39`) 104 more in 3 apps (81 of kan's method-wrapping `@McpResponse()`, 22 of scrape-dojo's registry `@Action()`, and a siftgate value whose `map()` calls the application's function), and the default-deny rule (`31fb6a2`) 34 more in 3 apps (31 of nest-admin's `@ApiResult()`, whose last decorator queues Swagger metadata from a microtask, 2 invoicerr `@Processor()` arguments that record a bad environment value, and a uhq-panel-os `@Module()` argument that writes a file), and closing the leaks the third verification found (`51807df`) none, every diagnostic the same, and refusing the decorator results and pattern defaults the fourth found (`61d7f90`) none again, every diagnostic the same; the frontend's output for
the samples and the difftest apps did not change with any of them
([corpus/real/README.md](../corpus/real/README.md#results)). Tests: `crates/nest-ultrafast-cli/tests/module_statements.rs`. From that test's apps
(at `22a6fca`, `cd47d1d` for the static field and block, `193ec39` for the next five,
`31fb6a2` for the next four, `51807df` for the next three, `61d7f90` for the last two; help
lines left out):

```
error[NU0004]: the `throw` statement at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet
  --> src/fail.ts:1:1
error[NU0004]: the assignment to `process.env.MODE` at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet
  --> src/startup.ts:7:1
error[NU0004]: `counter` is not supported yet: Node computes it when its file loads, which creates `Counter` of the application, and the binary computes only the module-level values that translated code reads, which `counter` is not
  --> src/values.ts:10:17
error[NU0004]: `await` in the initializer of a module-level value is not supported yet: Node waits for it while the file loads (top-level `await` of an ES module), and the binary computes module-level values without waiting
  --> src/values.ts:2:22
error[NU0004]: `Plain.noted` is not supported yet: Node computes this static field when the class is defined, which calls `note()` of the application, and the binary computes only the static fields that translated code reads, which `Plain.noted` is not
  --> src/statics.ts:11:18
error[NU0004]: the static block of `Plain` is not supported yet: Node runs it when the class is defined, and the binary does not run static blocks yet
  --> src/statics.ts:18:3
error[NU0004]: `n` is not supported yet: Node computes it when its file loads, which calls `list.push()`, and the binary computes only the module-level values that translated code reads, which `n` is not
  --> src/values.ts:6:11
error[NU0004]: `tagged` is not supported yet: Node computes it when its file loads, which calls `tag()` of the application (the tag of a template), and the binary computes only the module-level values that translated code reads, which `tagged` is not
  --> src/tagged.ts:6:16
error[NU0004]: `@Handler()` is not supported yet: Node calls this decorator when `OnCreated` is defined, which calls `registry.push()`, and the binary does not run the code of the application's decorators: it reads the metadata of Nest's decorators and of those made with `SetMetadata()`, `applyDecorators()`, `createParamDecorator()` or `Reflector.createDecorator()`
  --> src/decorators.ts:43:1
error[NU0004]: the `extends` clause of `Ext` is not supported yet: Node computes it when the class is defined, which calls `console.log()`, and the binary does not run it
  --> src/decorators.ts:54:26
error[NU0004]: `E.A` is not supported yet: Node computes this enum member when its file loads, which calls `console.log()`, and the binary computes only the members of an enum that are constants
  --> src/decorators.ts:61:7
error[NU0004]: `e` is not supported yet: Node computes it when its file loads, which can assign `process.env.MODE` (`??=`), and the binary computes only the module-level values that translated code reads, which `e` is not
  --> src/side.ts:6:12
error[NU0004]: `viaAlias` is not supported yet: Node computes it when its file loads, which calls `console.log()`, and the binary computes only the module-level values that translated code reads, which `viaAlias` is not
  --> src/side.ts:11:18
error[NU0004]: `@Combo()` is not supported yet: Node calls this decorator when `F` is defined, which calls `registry.push()`, and the binary does not run the code of the application's decorators: it reads the metadata of Nest's decorators and of those made with `SetMetadata()`, `applyDecorators()`, `createParamDecorator()` or `Reflector.createDecorator()`
  --> src/handlers.ts:18:1
error[NU0004]: the `using` declaration of `res` at the top level of a file is not supported yet: Node calls its value's `[Symbol.dispose]()` when the file has loaded, and the binary does not run the module-level statements of files other than the entry file yet
  --> src/res.ts:2:1
error[NU0004]: `r4` is not supported yet: Node computes it when its file loads, which assigns `o.s.a`, and the binary computes only the module-level values that translated code reads, which `r4` is not
  --> src/leaks.ts:10:53
error[NU0004]: `r9` is not supported yet: Node computes it when its file loads, which passes a function to `randomBytes()`, which Node may call, and the binary computes only the module-level values that translated code reads, which `r9` is not
  --> src/leaks.ts:17:27
error[NU0004]: `@(decs.get('c')!)` is not supported yet: Node computes and applies this decorator when `K1` is defined, which calls `decs.get('c')()` (the binary cannot tell that this has no effect), and the binary cannot tell where this decorator comes from (the application or a package), so it does not run it
  --> src/decs.ts:7:1
error[NU0004]: `@Wrap()` is not supported yet: Node defines the method `greet` of `Util` with the property descriptor this decorator can return (`({ ...d, value: () => 'wrapped' })`), and the binary does not run the application's decorators
  --> src/helpers.ts:4:3
error[NU0004]: `{ z = make() }` is not supported yet: Node destructures it when its file loads, running the default `make()` of its pattern when that member is `undefined`, which calls `make()` of the application, and the binary computes only the module-level values that translated code reads, which `{ z = make() }` is not
  --> src/values.ts:3:13
```

Also fixed with it: a shorthand property of a module-level `const` (`return { list }`) reads
the variable; it was refused as `` `list` is not a parameter or a local of this method ``
while `{ list: list }` worked.

## NU0005: unsupported module metadata or provider

Every module must be a `@Module()` class (optionally `@Global()`) with one object literal
of `key: [ ... ]` entries: `imports`, `providers`, `controllers` and `exports`. Since M4:

- `imports` entries are `@Module()` classes or **dynamic modules of the application**:
  a call of a static method of a `@Module()` class (`CounterModule.register({ ... })`,
  or a `const` holding one) whose body is a single `return { module, imports, providers,
  controllers, exports, global }` with array literals and a boolean `global`. The
  arguments are constant expressions (literals, objects, arrays, module-level `const`s of
  literals); the method's parameters are plain names.
- `providers` entries are `@Injectable()` classes, `APP_GUARD`/`APP_INTERCEPTOR`/`APP_PIPE`
  providers (M3b), or custom providers `{ provide, useClass }`, `{ provide, useValue }`,
  `{ provide, useFactory, inject }` and `{ provide, useExisting }`. A token is a class, a
  string, or a `const` holding a string or a `Symbol()`. `useValue` is an expression of
  the M1 subset (it may use a dynamic module's parameters); `useFactory` an arrow
  function or function expression, sync or `async`, compiled like a method; `inject`
  entries are tokens or `{ token, optional: true | false }`. A `useClass` class needs
  `@Injectable()` only when its constructor takes parameters, as in Nest.
- `exports` entries are classes (providers or modules) and string or symbol tokens.
- Since M5, a dynamic module of a **supported package** (`ServeStaticModule.forRoot()`)
  is read by that package's module and reported as [`NU0010`](#nu0010-unsupported-package-api-or-version);
  the message below stays for every package nest-ultrafast does not support yet.

```
error[NU0005]: dynamic modules of packages are not supported yet (`MikroOrmModule.forRoot()`)
  --> src/app.module.ts:7:5
   = help: nest-ultrafast translates `@Injectable()` classes, custom providers (`useClass`, `useValue`, `useFactory`, `useExisting`) under class, string and `Symbol()` tokens, `@Inject()`, `@Optional()`, and `@Module()` classes and their own dynamic modules (`static register(...)` returning `{ module, ... }`)
error[NU0005]: `durable` in a custom provider is not supported yet
  --> src/app.module.ts:7:62
   = help: nest-ultrafast translates `@Injectable()` classes, custom providers (`useClass`, `useValue`, `useFactory`, `useExisting`) under class, string and `Symbol()` tokens, `@Inject()`, `@Optional()`, and `@Module()` classes and their own dynamic modules (`static register(...)` returning `{ module, ... }`)
```

Other messages: ``` `AppModule` is not a @Module() class ```,
`@Module() takes one object literal`, ``module metadata must be `key: [ ... ]` entries``,
``unknown module metadata `foo` ``, ``` `providers` entries must be classes declared in this application ```,
``` `CatsService` is not an @Injectable() class ```, ``` `forwardRef()` are not supported yet ```,
``` spread elements in `imports` are not supported yet ```, `dynamic modules are not supported yet`
(any other call), ``` `X.register` is not a static method of `X` with a body ```,
`async dynamic modules are not supported yet`,
``a dynamic module's method must be a single `return { module: ..., ... }` here``,
``parameters of a dynamic module's method must be plain names (no defaults, rest or destructuring) here``,
``` `module` must be a @Module() class of this application ```, ``` `global` must be `true` or `false` here ```,
``` `providers` must be an array literal here ```, ``` `useFactory` in a dynamic module is not supported yet ```
(any other property), ``a dynamic module needs `module: <the module class>` ``,
`this token is not supported yet` (help: a token is a class, a string, or a `const`
holding a string or a `Symbol()`), ``a custom provider needs `provide` ``,
``a custom provider takes exactly one of `useClass`, `useValue`, `useFactory` and `useExisting` ``,
``` `inject` belongs to `useFactory` ```, ``` `useClass` takes a class of this application ```,
``` `useFactory` takes an arrow function or a function expression here ```,
``` `inject` entries are tokens or `{ token, optional: true | false }` here ```,
``` `APP_FILTER` providers are not supported yet ```, and the M3b messages for
`APP_*` providers: ``` `APP_GUARD` providers are supported with one `useClass` or `useValue: new X()` yet ```,
``` `useClass` takes a class ```, ``` `useValue` takes `new X()` here ```.

The build reports three more `NU0005` after resolving the modules, because only the
resolution says what a token's provider is (see
[architecture.md](architecture.md#how-a-class-holds-a-dependency-static-dynamic-value)):

```
error[NU0005]: `cats` is an object whose methods are called here, but `CatsService` is provided by a value (`useValue` or `useFactory`): calling methods of injected values is not supported yet
  --> src/app.controller.ts:4:15
   = help: nest-ultrafast holds an injected instance of a class as that class, and anything else as a JavaScript value; the dependency's declared type says which one the code expects
```

and ``` `config` is used as a value here (its type is not a class of the application), but `CONFIG` is provided by an instance of `ConfigService`: injecting class instances as values is not supported yet ```.

A `useFactory` (an application's custom provider, or the options factory of a package's
`registerAsync()`, such as `JwtModule.registerAsync({ imports: [ConfigModule], inject:
[ConfigService], useFactory: (config: ConfigService) => ({ secret: config.get('JWT_SECRET') }) })`)
gets the class instances its `inject` names, resolved as Nest resolves them (a token no
module in reach provides is Nest's own startup error, `NU0009`). A parameter typed with a
class may only have its methods called (`config.get()`, `config.getOrThrow()`, a method of
an application provider, awaited or not), by name on whatever instance Nest hands over; a
parameter of any other type is a value. The wiring check compares the two:
``` `config` is used as a value here (its type is not a class), but this factory gets an instance of `ConfigService`: type the parameter with its class (`config: ConfigService`) to call its methods; reading class instances as values is not supported yet ```,
``` `name` is an object whose methods are called here, but this factory gets a value (`useValue`, `useFactory`, or nothing for an optional token): calling methods of injected values is not supported yet ```,
and, from the frontend, ``` `config.get()` calls a method of a factory parameter whose type is not a class: give it the class of what `inject` gives it (`(config: ConfigService) => ...`) ```.

## NU0006: unsupported bootstrap

The entry file (found the way `nest start` finds it, [NU0008](#nu0008-project-setup))
must declare a bootstrap function and call it once, or hold the bootstrap's statements at
its top level ([below](#top-level-bootstrap)). The function must contain
`const app = await NestFactory.create(RootModule);` (or with options, see below), then
optionally `app.useGlobalPipes(...)`, `app.useGlobalGuards(...)` and
`app.useGlobalInterceptors(...)` with instances (`new ValidationPipe({ ... })`,
`new RolesGuard()`; the enhancer rules of NU0001 apply), then `[await] app.listen(port)`.
Statements after `await app.listen()` are compiled like a method body (NU0004) and run once
the server listens; there `await app.getUrl()` is the URL Nest prints
(`http://[::1]:3000`).

Since 0.3.0, the forms the [real-app corpus](../corpus/real/README.md) found
most often are supported too, each compared with real Nest 12.6.3 in both build modes by
the difftest's cases and by `difftest/startup.mjs`
([difftest.md](difftest.md#startup-maints)):

- **The function and the call.** `async function bootstrap()` or a `const` of an async
  arrow function, exported, or imported from another file of the application (that file's
  top level follows the entry file's rules). It is called as `bootstrap();`,
  `void bootstrap();`, `await bootstrap();` (an ES module) or `bootstrap().catch(handler)`
  (also with `void`). The handler is a function written there, of at most one parameter;
  it may write `console` lines (`console.error`, `console.warn`, `console.log`, ...), as
  Node writes them, and `Logger` lines, of literals, `const`s and `process.env` but not of
  the error: its message and stack are Node's or Nest's text, so an argument that reads
  it (`console.error(err)`, `err.message`) is NU0006. It may set
  `process.exitCode = n`, and must end with `process.exit()` or `process.exit(n)`. A failed start then exits with that
  status as on Node: before `listen()` (a lifecycle hook throws, a port that is not a
  number or out of range, a port in use, a host that does not resolve) and after it (the
  statements after `listen()` throw). Without a handler, a failed start exits with
  status 1, as Node does for the unhandled rejection.
- <a id="top-level-bootstrap"></a>**No function** (M23): `const app = await
  NestFactory.create(AppModule)` and the statements after it at the top level of the entry
  file (an ES module), on Express and on Fastify. They run in Node's order. Only the entry
  file's own statements can read `app` and the `const`s computed after it; a function, a
  class or another file that does is a NU0004: ``` `app` is a `const` the entry file computes
  with or after a top-level `await`: only the entry file's own statements can read it here,
  not a function, a class or another file (pass it as an argument) ```.
- **`const`s.** In the entry file, the bootstrap's file and the function: `const`s of
  literals, of `process.env` reads, of expressions over them (operators, templates,
  `?:`) and arrays of them. The listen port and host, the global prefix, CORS options and
  the statements after `listen()` may read them.
- **The port** is a number, `process.env.NAME` (alone, `?? number` or `|| number`; the
  number may be a string such as `'3000'`), one of those inside `Number(...)` or
  `parseInt(..., 10)`, a `const` holding one, or a value the bootstrap computes from
  `ConfigService` (below). A port computed from configuration follows Node's
  `server.listen()`: numeric strings, hex and `1e4` work; one that is not a valid port
  fails the start with Node's `RangeError` or `TypeError`
  (`crates/nest-ultrafast-runtime/tests/listen_port.rs` compares this with Node).
- **The host**, `app.listen(port, host)`: a string, a `const`, `process.env.NAME` (alone,
  `?? 'host'` or `|| 'host'`; unset or empty listens on every interface, as Node does) or
  a `ConfigService` value. `await app.getUrl()` follows Nest's `formatAddress`
  (`0.0.0.0` is printed as `127.0.0.1`, `::` as `[::1]`, an IPv6 address in brackets).
- **`app.get()`** before `app.listen()`: `app.get(ConfigService)`, also
  `app.get<ConfigService<Env, true>>(ConfigService)` and `app.get(ConfigService<Env>)`,
  with `get` and `getOrThrow` (property paths such as `'app.port'`, a default,
  `{ infer: true }`), and `const`s of their values with the operators, templates and
  `Number()`/`String()`/`parseInt(x, 10)`; values read after `listen()` are computed
  again, for `ConfigService` only. And `app.get(SomeService)` of a class a module of the
  application provides: its synchronous methods are called on the instance Nest's
  `app.get()` returns, the one the controllers get. Either may be called in place
  (M23): `app.listen(app.get(ConfigService).get('PORT'))`. Only methods of such an
  instance can be called: a field, a getter or a method that is not called
  (`app.get(S).name`), a destructured one, and the instance as an argument, an element, a
  `let` or a returned value are refused where they are written
  (``` `name` of what `app.get(S)` returns is not supported yet ```), the same for
  `await app.resolve(S)` and `app.select(M).get(S)`. The call can also be a condition, the
  operand of `typeof` and compared with `===`, by which it is the same instance each time.
- **Nest's `Logger`** (`@nestjs/common`): `new Logger()` and `new Logger(context)` (a
  literal or a `const`) in the entry file or the bootstrap, their `log`, `error`, `warn`,
  `debug`, `verbose` and `fatal` lines and the static `Logger.*` ones, after
  `NestFactory.create()`, after `listen()` and in the `.catch()` handler. The arguments
  are read as `ConsoleLogger` reads them (a last string is the context, one line per
  message, numbers and booleans inspected). The levels follow the `logger` option (an
  array of levels, `true` or `false`), `app.useLogger(...)` with `false`, an array of
  levels or `new Logger(context)` (or a `const` of one), and `NEST_LOG_LEVEL`, with Nest's
  warning for an invalid value. With `bufferLogs: true` the lines wait until `init()`
  (which flushes them whether it succeeds or fails), `app.flushLogs()` or
  `Logger.flush()`; as in Nest, an HTTP application's `useLogger()` does not flush them.
  The lines go to stderr in the binary's own form ([known differences](#known-differences)).
- **The application's own logger** (M15): `app.useLogger(logger)` where `logger` is a
  provider of the application, `app.get(AppLogger)` or `await app.resolve(AppLogger)`
  (default scope; a `const` of either). Nest's `Logger` then passes every line to its
  methods as `Logger` of `@nestjs/common` does: `log(message, ...params, context)` of a
  `new Logger(context)` (`error` without parameters gets `undefined` before the
  context), the static `Logger.log(...)` arguments as they are, `debug`, `verbose` and
  `fatal` only when the class has them, and `setLogLevels(levels)` (if it has one) for
  a later `app.useLogger([...levels])`; the logger decides what to print. Nest's own
  lines go to it too, with Nest's texts and contexts: `Starting Nest application...`
  (`NestFactory`), `<Module> dependencies initialized` (`InstanceLoader`), `<Controller>
  {/path}:` (`RoutesResolver`) and `Mapped {/path, GET} route` (`RouterExplorer`) for
  every controller and route, modules in the container's order, with the global prefix,
  and `Nest application successfully started` (`NestApplication`), in Nest's order.
  Without `bufferLogs`, `NestFactory`'s and `InstanceLoader`'s lines are written by
  Nest's default logger before `app.useLogger()` runs; with `bufferLogs: true`, the
  buffer replays them into the application's logger at `init()`. What its methods throw
  is thrown where Nest's `Logger` call was: by the application's own `Logger` lines, or
  by `app.listen()` for a line of Nest's `init()` (also from the replayed buffer). Proven
  by `difftest/apps/bootstrap-app-logger` (`bufferLogs`, one module, `app.resolve()`) and
  `bootstrap-app-logger-routes` (two modules, a prefix with an excluded route, a
  controller without routes), with `difftest/startup.mjs` and `logs.mjs` scenarios.
- **CORS.** `app.enableCors()`, `app.enableCors(options)` and the `cors` option of
  `NestFactory.create()` (`true`, `false` or options), with the semantics of the `cors`
  middleware 2.8.6 that Nest mounts, before the body parsers: `origin` as `'*'`, a fixed
  string, `true` (the request's origin) or an array of strings; `methods`,
  `allowedHeaders`/`headers` (unset: the requested headers, with `Vary`),
  `exposedHeaders`, `credentials`, `maxAge`, `preflightContinue` and
  `optionsSuccessStatus`. Each option must be known when the application is built
  (literals and `const`s of them).
- **Options of `NestFactory.create()`**: `abortOnError` and `bufferLogs` with either
  value, `logger` and `cors` as above (the rest below).
- **The global prefix** may be computed when the application is built from literals and
  `const`s (`VERSION > 1 ? 'v2' : 'v1'`).

**Since M15, the bootstrap is application code.** A bootstrap the statement form above
does not describe is translated like any other code of the application (the subset of
[NU0004](#nu0004-unsupported-method-body)), and `app` is a value: the entry file's
statements become one async function, `bootstrap()` and the functions it calls (in any
file) are ordinary functions, and `NestFactory.create()` and the methods of the
application are operations of the binary, run where the code calls them. Compared with
real Nest in both build modes by `difftest/apps/bootstrap-code` and its
`difftest/startup.mjs` scenarios:

- **Shapes.** A helper that takes the application (`setupApp(app)`), `createApp()` in
  another file returning it, `let app;` assigned in a `try`, `if`/`try`/loops/
  destructuring (`const { port, host } = ...`), a `const logger = new Logger(context)`
  before `NestFactory.create()` (module-level or local), `NestFactory.create(M, new
  ExpressAdapter(), options)`.
- **The entry file.** Calls before `bootstrap()` run first; `if (require.main ===
  module) { ... }` (true in the entry file); the call as `bootstrap();`, `void
  bootstrap();`, `await bootstrap();`, `bootstrap().then(() => { ... })` (a handler
  without parameters) or with `.catch(handler)` last (the rules above). Without a
  bootstrap function, the entry file's statements are the bootstrap. Nothing may follow
  the call: Node runs it while the bootstrap waits.
- **Values computed at startup.** `app.enableCors(options)` and the `cors` option take
  options computed when the binary starts (`process.env.CORS_ORIGINS.split(',')`, a
  helper's array, `?:`), read as the `cors` middleware 2.8.6 reads them; a value it
  would read differently (a RegExp, a function `origin`, an unknown option) fails the
  start with the reason. `app.listen(port, host, callback)` takes any value expression,
  read as Node's `server.listen()` reads it; the callback runs when the server listens,
  before the code after `await app.listen()`. `app.get(Token)` returns the provider.
- **Fixed when the application is built.** `app.useGlobalPipes/Guards/Interceptors(new
  X())`, `app.setGlobalPrefix(prefix)` (a constant) and `app.enableShutdownHooks()` shape
  the routes, so each call site must run exactly once, in source order, before
  `app.listen()`: `if (flag) app.useGlobalInterceptors(...)` works when the branch runs,
  and otherwise the start fails naming the site.
- **Failed starts** exit as on Node: a rejection of the bootstrap (a helper throws,
  `createApp()` throws, a hook throws inside `listen()`, the port is taken or not a
  number) is the unhandled rejection's status 1, or the `.catch()` handler's; a throw in
  the listen callback ends the process with status 1 whatever handles the bootstrap.
- **Diagnostics** of bootstrap code are reported statement by statement (not only the
  first of a function, as in method bodies), and a statement that reads a name a failed
  statement declared is left out.
- **Express's layer** (M15 B2, `difftest/apps/express-settings` and `express-defaults`,
  both build modes). What the application mounts on Express runs before the router in
  the order it was called, then what `init()` mounts (the `cors` option, Nest's default
  parsers):
  - `app.set(name, value)`, `app.enable(name)`, `app.disable(name)`, also on
    `app.getHttpAdapter().getInstance()` (in a call chain, a `const` used only so, or
    passed to a parameter typed `Express`): `trust proxy` (`true`, a hop count, an
    address list or comma-separated string with proxy-addr's `loopback`/`linklocal`/
    `uniquelocal`, CIDR and netmask forms), `x-powered-by`, `etag` (`true`, `false`,
    `'weak'`, `'strong'`) and `query parser` (`true`, `false`, `'simple'`). Express reads
    them per request: `@Ip()`, `req.ip`, `req.ips`, `req.protocol`, `req.secure`,
    `req.hostname`, the `X-Powered-By` header (404s included), `res.send`'s ETag,
    `req.query`.
  - `bodyParser: false` and `rawBody: true` of `NestFactory.create()`;
    `app.useBodyParser('json' | 'urlencoded' | 'text' | 'raw', options)`; `app.use([path
    or paths, ]json(options))` with `json`/`urlencoded`/`text`/`raw` of express or
    body-parser. body-parser 2.4's options are read where the code computes them
    (`limit` as bytes 3.1 parses it, `inflate`, `strict`, `extended`, `parameterLimit`,
    `depth`, `defaultCharset`); with `rawBody: true`, the parsers Nest creates
    (`useBodyParser`, its defaults) keep `req.rawBody`; `init()` skips its JSON or
    urlencoded parser when one of that name is mounted (also under another path); a
    parser that read the body leaves it to no later one. Errors are body-parser's
    http-errors as Nest answers them (413, 415, 400).
  - `app.useStaticAssets(path, { prefix, ...options })`: `express.static` (serve-static
    2.2 over send 1.2) with the options `ServeStaticModule` takes, mounted at `prefix`.
- **Express middleware** (M15 B4): `app.use([path | paths, ]middleware)`, also on the
  Express instance, one middleware per call, mounted in call order among the parsers,
  settings, static files and `app.enableCors()` above (`init()` adds the `cors` option
  and Nest's default parsers after them):
  - a function of the application, written in `app.use()` or declared at the top level
    of a file (`export function noindex(req, res, next) { ... }`, `export const f =
    (req, res, next) => ...`), `async` too. `(req, res, next)`, or `(err, req, res, next)`
    for error middleware (Express decides by `fn.length`). `req` is the object the
    route's `@Req()` and `getRequest()` get later (properties the middleware sets stay;
    `req.body` as far as a parser read it), `res` has the methods of `@Res()` (`setHeader`,
    `header`, `status`, `json`, `send`, `redirect`, `end`, `sendStatus`, `cookie`, ...).
    `next()` and `next(err)` (`err`: `new X(...)` as `throw` takes it, or a caught error /
    the `err` parameter) must be the last thing the function does: Express runs the rest of
    the stack inside `next()`. A throw or a rejected promise is `next(err)`; errors reach
    Nest's error handler as in Nest (an HttpException's reply, a 500 with
    `ExceptionsHandler`'s line for another error). Under a path, `req.url` is relative to
    it (router 2's `trimPrefix`; `req.originalUrl` stays whole); mounts match
    case-insensitively, at a `/` or the end.
  - `helmet(options)` of helmet 8: the build runs the installed helmet with the options
    (literals known when the application is built) and records the headers its middleware
    sets and removes; the binary makes the same changes on every request it sees
    (`X-Powered-By` removed for the rest of it).
  - `cookieParser(secret)` of cookie-parser 1.4 (a string, a list of strings, or none,
    computed at startup too): `req.cookies` (cookie 0.7's `parse`), `req.signedCookies`
    (cookie-signature 1.0's HMAC-SHA256 `s:` values, `false` when tampered), JSON cookies
    (`j:`) and `req.secret`.
  The headers middleware sets are on every later reply: the route's, Nest's 404 and error
  replies, static files and CORS preflights (`Vary` added to as `vary()` does).

Four messages about the bootstrap's form (M23):

- ``the HTTP adapter of `NestFactory.create()` must be `new ExpressAdapter()` or `new
  FastifyAdapter()` written as the argument here, not chosen when the application starts:
  the binary is built for one adapter``;
- ``this `NestFactory.create()` is not in the bootstrap nest-ultrafast reads: the entry
  file's top-level statements and the functions of the application they call``;
- `a statement after the awaited call of the bootstrap function is not supported yet`;
- `` `swagger.DocumentBuilder` of a namespace import of @nestjs/swagger is not supported in
  the bootstrap's code: import `DocumentBuilder` by its name ``.

What is still not supported gets a located diagnostic with the reason. A probe app (a copy
of `difftest/apps/bootstrap-config` with this `main.ts`, checked at M15 B2 and again at
`4582fe2`, the same; help lines left
out; `rawBody: true` is accepted since B2):

```ts
import { ConfigService } from '@nestjs/config';
import { NestFactory } from '@nestjs/core';
import type { NestExpressApplication } from '@nestjs/platform-express';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule, { rawBody: true });
  const config = app.get(ConfigService);
  app.enableCors({ origin: (origin, done) => done(null, true) });
  app.setGlobalPrefix(config.get('PREFIX') ?? 'api');
  app.enableVersioning();
  app.set('query parser', 'extended');
  process.on('SIGTERM', () => void app.close());
  await app.listen(process.argv[2] ?? 3000);
}

bootstrap().then((value) => console.log('started', value));
```

```
error[NU0006]: `.then()` is supported here as `.then(() => { ... })` without parameters and `.catch(handler)` last
  --> src/main.ts:17:13
error[NU0006]: the global prefix must be known when the application is built here: a string, or an expression of literals and `const`s of them (not `process.env` or a value of `ConfigService`, read when the binary starts: the prefix is part of every route's path, which nest-ultrafast fixes when it builds)
  --> src/main.ts:10:23
error[NU0006]: an `origin` function of the CORS options is not supported yet: the `cors` middleware calls it per request with a callback
  --> src/main.ts:9:20
error[NU0006]: `app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet
  --> src/main.ts:11:3
error[NU0006]: `query parser` 'extended' is not supported yet: Express then parses `req.query` with qs (nested objects and arrays), which is not reproduced; its default 'simple' and `false` are
  --> src/main.ts:12:27
error[NU0006]: `process.on()` is not supported: the binary has no `process` events (`unhandledRejection`, `uncaughtException`, `warning`, signals other than `app.enableShutdownHooks()`'s), so the handler would never run
  --> src/main.ts:13:3
error[NU0006]: `process.argv` is not supported: the binary is started with its own command line, not `node dist/main.js ...`, so a dispatch on the arguments would see other values
  --> src/main.ts:14:20
error: could not translate /path/to/app (7 errors)
```

Other refusals of bootstrap code, each with its reason: Sentry and OpenTelemetry setup
calls (`@sentry/*`, `@opentelemetry/*`), undici's `setGlobalDispatcher()`, worker threads
and cluster, dotenv's loaders (env files load through `ConfigModule.forRoot()`; since
0.15.0, in every file: [below](#env-files-outside-configmoduleforroot)), a second
`NestFactory.create()`, an adapter other than `new ExpressAdapter()` or
`new FastifyAdapter()`, what `app.listen()`
resolves to (the HTTP server), a module-level `const` of the entry file computed after
other top-level code, a statement after the call of the bootstrap function, and the
methods of the application that later slices add (Swagger setup). Of Express's layer (B2), each with its reason: other Express
settings (`json spaces`, `strict routing`, views, ...; reading one with `app.set(name)`),
`query parser` 'extended' (qs), a function as a setting, the Express instance used other
than for its settings (`typeof instance.set`, `instance.use()`, `instance.get()`), the
HTTP adapter itself (`const adapter = app.getHttpAdapter()`, `getHttpServer()`), a parser
type other than the four, a `type`, `verify` or `reviver` option, a static path not known
when the application is built, a `prefix` with path-to-regexp syntax, and Fastify's
`useStaticAssets(options)` form. In Nest, `NestFactory.create()` and every synchronous
method of the application run in its ExceptionsZone: a throw there is logged by
`ExceptionHandler`, the lines `bufferLogs` kept are flushed, and the process ends with
status 1 before any `catch` or `.catch()` handler of the application runs; under
`abortOnError: false` the error is rethrown to the application instead. Since M16 the
binary does the same, for both values of `abortOnError` (the value is read from the
options): a constructor or factory that throws in `NestFactory.create()`, and a method of
the application refused at startup (among the methods above, only values computed at
startup throw: a `trust proxy` address or range proxy-addr refuses, a `limit` bytes cannot
read, a `parameterLimit`/`depth`/`defaultCharset` body-parser refuses, an `etag` or `query
parser` value Express does not know). It writes its own line naming the error instead of
Nest's `ExceptionHandler` entry, flushes the kept lines, and then exits with status 1, or
rejects with the error (under `abortOnError: false`, the error a constructor or factory
threw reaches the application's `catch` as in Nest). What runs outside the zone is not
zoned in the binary either: the Express instance's `set()` and `use()`, and `json(options)`
or `cookieParser(secret)`, which the code calls before `app.use()`, reject the bootstrap
(the `.catch()` handler runs, nothing kept is flushed). `difftest/apps/zone-abort`,
`zone-rethrow`, `zone-abort-plain` and `zone-rethrow-plain` (with and without `bufferLogs`
and a `.catch()` handler) compare all of it in `difftest/startup.mjs`. The binary's
refusal of such a value cannot be caught like Nest's throw, so a `try` (with a `catch` or a
`finally`) around such a call, directly or through functions of the application, is
NU0006 at the call: under `abortOnError: false` for `app.set()`, `app.useBodyParser()` with
options and `app.use()` with a path, whatever `abortOnError` is for the Express instance's
`set()`/`use()` and for `json(options)` (and `urlencoded()`, `text()`, `raw()`) inside
`app.use()`. `app.get()` of a token no module provides is NU0009 at build time.

The first one's help says why: ``only `const`s of literals and `process.env` reads (and
of functions) are supported yet: this value is computed by code nest-ultrafast does not
run here``. Also diagnosed, each with its reason: a `.catch()` handler that does not end
with `process.exit()` (whether Node then exits depends on what the failed start left
open), a chained `.catch()`, handler arguments that read the error or call application code,
`process.on()`/`process.once()`, `let` and `var`, `const`s computed by helper functions,
Express middleware beyond the forms above (B4: helmet options not known when the application is built,
with functions (a CSP directive computed per request), or that make helmet throw (its
message is quoted); one of helmet's single middlewares (`helmet.frameguard()`);
`cookieParser(secret, options)` (cookie's `decode`); middleware of other packages, each
with its reason (compression: its gzip/deflate/br bytes come from Node's zlib;
express-rate-limit, morgan, pino-http, nestjs-pino); a middleware a call of the
application returns (`app.use(makeMiddleware())`); `next()` that is not the last thing
the middleware does, passed on or called from a function inside it, or `next('route')`;
a function of more than four parameters (Express never calls it); two middlewares in one
`app.use()`; assigning `req.url` (and the other properties of Express's request);
`res.once()` and the other response methods `@Res()` lacks),
`app.useGlobalFilters()`, `app.get()` with options, of a controller, a value or an alias
token, or after `app.listen()`, a provider method that is async or returns an Observable,
`app.resolve()` with a context id or options, or of a provider with a `scope` (Nest
creates a new instance per context), `app.select()`, `app.get(Logger)` (real Nest throws
`Nest could not find Logger element` there, since no module provides `Logger`), a logger
of another package (`useLogger(app.get(PinoLogger))`), a logger object as the `logger`
option (`logger: new AppLogger()`: Nest writes `InstanceLoader`'s lines through it, one
per module in the order its injector settles each module's promises, which is not
reproduced), `new AppLogger()` as the logger (classes with methods are created as
providers), the application's own logger with `bufferLogs: true` in an application of
more than one module (the buffer replays those `InstanceLoader` lines into it), an
application logger that extends `ConsoleLogger` (`super.log()` prints Nest's own line
format, which the binary writes in its own form, and its protected hooks such as
`getTimestamp()` are not reproduced) or another package's class, and logger methods
that are async or no methods,
`new Logger(context, options)`, objects or errors as `Logger` arguments, a `Logger` line
before `NestFactory.create()`, a RegExp or function `origin`, an options function, CORS
options from `process.env`, unknown CORS keys, CORS enabled twice, a host that is not a
string, Swagger setup in a form the build cannot compute ([Swagger setup](#swagger-setup),
since M16) and other HTTP adapters.

Since the M4 quick wins, the bootstrap may also call:

- `app.setGlobalPrefix(prefix)` and `app.setGlobalPrefix(prefix, { exclude: [...] })`,
  before `listen`. The prefix is a string literal of literal segments and whole-segment
  `:name` parameters; it is joined to every route path as Nest does
  (`addLeadingSlash`, no trailing slash, `''` and `'/'` mean none). Each `exclude` entry
  is a path string (all methods) or `{ path, method: RequestMethod.X }`, in
  path-to-regexp 8 syntax (`:id`, `*name`, `{...}` groups), with Nest's conversion of a
  legacy `*` (`'legacy/*'` becomes `legacy/{*path}`); an excluded route is served
  without the prefix. Requests that no route matches get Nest's JSON 404 under the
  prefix and on an excluded path, and Express's own HTML 404 page anywhere else, as on
  the real Express application;
- `app.enableShutdownHooks()` and `app.enableShutdownHooks(['SIGTERM', ...])`, any
  number of times: on one of the signals (Nest's default list when none are given),
  `onModuleDestroy()` and `beforeApplicationShutdown(signal)` run while the server goes on
  answering, then the server stops listening and closes its connections (an idle one at
  once, a busy one after its response), then `onApplicationShutdown(signal)`. With
  `@nestjs/platform-express` 12.7.0 or later installed, responses from the signal on have
  `Connection: close` and end their connection
  ([Releases before a fix](#releases-before-a-fix), C1). The hooks
  run in Nest's order (modules in reverse of the init order, each module's instances by
  hierarchy level descending, the hooks of a level together, a hook that throws logged
  and skipped), and the process then re-raises the signal, as Nest's
  `process.kill(process.pid, signal)` does (Unix only);
- webpack's hot-reload block after `listen`, exactly
  `if (module.hot) { module.hot.accept(); ... }` with `module` the ambient CommonJS
  `module` (`declare const module: any;` in the entry file is skipped). Run by plain Node
  it does what Node does: in a CommonJS build `module.hot` is `undefined` and the block
  is skipped; in an ES module there is no `module`, so `bootstrap()` rejects with a
  `ReferenceError` after the server started, and the process exits with status 1 (the
  binary prints `module is not defined in ES module scope`; Node 26 words it as
  `ERR_AMBIGUOUS_MODULE_SYNTAX`).

Since M9, `NestFactory.create(RootModule, options)` takes an options object, read
option by option ([architecture.md](architecture.md#options-of-nestfactorycreate)):
`instrument: ObserveInstrument` of `@nestjs/observe`'s `createObserveModule()` (as
`nest new` writes it), and Nest's options given with Nest's default value, which
change nothing: `autoFlushLogs: true`, `bodyParser: true`, `forceCloseConnections:
false`, `preview: false`, `rawBody: false`, `return503OnClosing: false`, `snapshot:
false` (since M20 `forceCloseConnections` takes either value; in 0.2.1 also `abortOnError: true`, `bufferLogs: false` and `cors: false`, which
take either value since 0.3.0, as do `logger` and `cors`, above). Every other option or
value is a diagnostic at the option. The fixture
`crates/nest-ultrafast-cli/tests/fixtures/unsupported-create-options` gives:

```
error[NU0006]: `ObserveModule` of @nestjs/observe is not an instrument
  --> src/main.ts:6:17
error[NU0006]: a logger object as the `logger` option of `NestFactory.create()` is not supported: Nest then writes its `InstanceLoader` lines through it, one per module in the order its injector settles each module's promises, which nest-ultrafast does not reproduce; the option takes an array of log levels, `true` or `false` written here, and the application's own logger is supported from `app.useLogger(app.get(AppLogger))` on, after `NestFactory.create()`
  --> src/main.ts:9:5
error[NU0006]: `snapshot` of `NestFactory.create()` must be `true` or `false` here
  --> src/main.ts:10:15
error[NU0006]: `unknownOption` is not an option of `NestFactory.create()` that nest-ultrafast supports
  --> src/main.ts:11:5
```

(At `f2f7bd3`, the `logger` line at `4582fe2`; since 0.3.0 the fixture's `logger` is
`console as never`, since `logger: false` is supported now; since M15 B2 its `rawBody:
true` is too, and `bodyParser` takes either value: see the bootstrap as application code
above; since M15 B3 a logger object is refused for the `InstanceLoader` order.) Each
carries the help ``` `NestFactory.create(AppModule, options)` supports `instrument:
ObserveInstrument` (@nestjs/observe), `abortOnError`, `bodyParser`, `bufferLogs` and
`rawBody` (`true` or `false`), `logger` (an array of log levels, `true` or `false`),
`cors` (`true`, `false` or the options of `app.enableCors()`) and Nest's default values
of ... ```. The other values of the defaulted options say why (`autoFlushLogs: false`,
`preview: true`, `return503OnClosing: true`, `snapshot: true` likewise), and so do
`httpsOptions` (``the binary serves HTTP only``), `cookies`, `forceConsole`,
`moduleIdGeneratorAlgorithm`, `routeConflictPolicy` and `routeResolutionStrategy`.
Other messages: ``an HTTP adapter other than `new ExpressAdapter()` or `new
FastifyAdapter()` written here (`NestFactory.create(AppModule, adapter, options)`) is not
supported`` ([Fastify](#applications-on-fastify)), ``` `instrument` must be the
`ObserveInstrument` that `createObserveModule()` of @nestjs/observe returns here ```,
``` `NestFactory.create()` takes the root module and, optionally, options here ```,
``the options of `NestFactory.create()` must be an object literal here``.

A call on `app` that is not supported names itself; the test fixture
`crates/nest-ultrafast-cli/tests/fixtures/unsupported` gives (at `4582fe2`; since M15 the
help describes the application as a value):

```
error[NU0006]: `app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet
  --> src/main.ts:6:3
   = help: the application `NestFactory.create()` returns is a value: functions may take it and return it, and its methods `useGlobalPipes/Guards/Interceptors(new X())`, `enableCors(options)` (options computed at startup too), `setGlobalPrefix(prefix)` (known when the application is built), `enableShutdownHooks(signals)`, `get(Token)`, `useLogger(...)`, `flushLogs()`, `listen(port, host, callback)` and `getUrl()` run where the code calls them
```

Prefix and shutdown messages: ``` `app.setGlobalPrefix()` takes a prefix and optional options ```,
``the global prefix must be known when the application is built here: ...`` (above),
``the global prefix may only have literal segments and whole-segment `:name` parameters here``,
``the options of `app.setGlobalPrefix()` must be an object literal here``,
``only the `exclude` option of `app.setGlobalPrefix()` is supported yet`` (`version`, ...),
``` `exclude` must be an array literal here ```,
``an excluded route must be a path or `{ path, method }` here``,
`the path of an excluded route must be a string literal here`,
``the method of an excluded route must be a `RequestMethod` member here``,
``an excluded route takes `path` and `method` here (no `version`)``,
``an excluded route needs a `path` ``,
``` `a(b)` is not a path Nest can exclude: Unexpected ( at index 1 ``` (path-to-regexp's
own error), ``options of `app.enableShutdownHooks()` are not supported yet``,
`the signals must be an array literal of strings here`, `a signal must be a string literal here`.

Since M16, an excluded path that ends with `/` (or is empty) is refused when the installed
`@nestjs/core` is older than 12.6.1: before that release Nest matched such a path as
written (`'health/'` as `/health/`), which excludes other routes than the `/health` that
12.6.1 and later match and the binary reproduces (see [releases before a
fix](#releases-before-a-fix)). From `crates/nest-ultrafast-cli/tests/floors.rs` (a
scratch app with `@nestjs/core` 12.5.0 installed; 12.6.0 alike, 12.6.1 accepts it):

```
error[NU0006]: the excluded path "health/" ends with `/`: @nestjs/core 12.5.0, before 12.6.1, matches it as written, "/health/", and so excludes other routes from the prefix than 12.6.1 and later, which match "/health" and which nest-ultrafast reproduces: exclude "/health", or update @nestjs/core to 12.6.1 or later
  --> src/main.ts:7:42
   = help: `app.setGlobalPrefix()` takes a string and optionally `{ exclude: [...] }` with paths (strings) or `{ path, method: RequestMethod.X }` objects
```

### Env files outside `ConfigModule.forRoot()`

Since 0.15.0. The binary's `process.env` takes env files only from
`ConfigModule.forRoot()` of `@nestjs/config`, which loads them before any code of the
application. Any other load in a file Node runs is NU0006 at the import or the call
(`handler.mjs` `checkEnvFileLoads`, after the code is compiled), wherever it sits: at the
top level of any file, in the bootstrap, a constructor, a field initializer, a method, or a
function nothing calls. Before, only `dotenv.config()` in the bootstrap was refused and the
rest was neither refused nor run, a silent difference: Node then sees the files' variables
in `process.env` and the binary does not (dotenv 17 and 18 also print an `injected env`
line unless `quiet`). Refused:

- the `config` entry loaded for its effect: `import 'dotenv/config'` (and
  `'dotenv/config.js'`), `require()`, `import()` and `import x = require()` of it, and the
  same entry of dotenv-expand, dotenv-flow and @dotenvx/dotenvx;
- a call of, or a reference to, a loader: dotenv's `config()`, `configDotenv()`,
  `populate()` (and `_configVault()` of dotenv 16 and 17), dotenv-expand's `expand()`,
  dotenv-flow's `config()`, `load()` and `unload()`, @dotenvx/dotenvx's `config()` and
  `set()`, through a namespace, default or named import, an alias, `import x = require()`
  or a re-export from another file of the application;
- `require('dotenv')` (and of the relatives): its value is untyped (`any`), so what is
  done with it cannot be followed; and the module object (`import * as dotenv`) used other
  than as `dotenv.member`.

A file Node runs is one the entry file's imports reach (the load order of
`loadorder.mjs`) or one TypeORM loads through a `migrations` glob. Not refused, because
Node's `process.env` does not change there: `import 'dotenv'` and type imports (no loader
runs), `parse()` of a string (a call translated code reaches is NU0010 as the package's
code; one nothing reads changes nothing), and files `node dist/main.js` never loads (a
TypeORM CLI data source, `prisma.config.ts`, seeds, tests). Probed in Node 26.15.0 with
dotenv 16.6.1, 17.4.2 and 18.0.10, dotenv-expand 13.0.0, dotenv-flow 4.1.0 and
@dotenvx/dotenvx 2.38.2: every loader above sets `process.env`, a bare import leaves it
alone. The compiler's own refusal of bootstrap code shares the message (it read
``` `dotenv.config()` in the bootstrap is not supported yet: ... ``` before), and a load it
reported is reported once. Tests: `crates/nest-ultrafast-cli/tests/env_files.rs`. A probe app
(`main.ts` with `import 'dotenv/config'`, a config file calling `dotenv.config()` at its
top level, a provider's constructor calling `config` imported as `loadEnv`; at `cd85c83`):

```
error[NU0006]: `loadEnv()` (`config()` of dotenv) is not supported yet: it loads env files into `process.env`, and the binary does not run dotenv; env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application
  --> src/app.module.ts:8:5
error[NU0006]: `dotenv.config()` is not supported yet: it loads env files into `process.env`, and the binary does not run dotenv; env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application
  --> src/database.config.ts:3:1
error[NU0006]: `import 'dotenv/config'` is not supported yet: it loads env files into `process.env` when its file loads, and the binary does not run dotenv; env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application
  --> src/main.ts:1:1
```

### Applications on Fastify

M23. `NestFactory.create<NestFastifyApplication>(AppModule, new FastifyAdapter())` of
`@nestjs/platform-fastify` (options after the adapter as above) builds an application that
answers as Nest on Fastify does: find-my-way's matching (paths are case-sensitive, a
trailing slash counts, static before parameter, `maxParamLength` 100, Fastify's own 400
and 414 bodies), the content type parsers with their errors and the 1 MiB `bodyLimit`,
fast-querystring's flat `@Query()`, `reply.send()`'s headers (no `X-Powered-By`, no
`ETag`), and `app.listen(port)` on `localhost` only. `request` in guards, interceptors and
`@Req()` is Fastify's: `method`, `url`, `originalUrl`, `headers`, `params`, `query`,
`body`, `ip`, `host`, `hostname`, `protocol` and what the application sets itself.

It needs `@nestjs/platform-fastify`, `@nestjs/core` and `@nestjs/common` `>=12.6.2
<13.0.0`, with `fastify` `>=5.12.8 <6.0.0`, `find-my-way` `>=9.10.2 <10.0.0`,
`secure-json-parse` `>=4.1.1 <5.0.0` and `fast-querystring` `>=1.1.2 <2.0.0` as they load
them, and nothing of Express. An older release is a NU0010 at the `new FastifyAdapter()`:
``` `new FastifyAdapter()` is not supported with this release: @nestjs/core 12.6.1, before
12.6.2, answers malformed URLs, unmatched routes, forms and a 205 in other ways, which
nest-ultrafast does not reproduce: update Nest's packages to 12.6.2 or later ```. One
change inside the range is modelled: from fastify 5.12.10 (`@nestjs/platform-fastify`
12.7.2) a `Content-Type` whose parameters do not parse (`application/json; a`) is a 415.

What is refused, each at its place:

| What | Message |
| --- | --- |
| an option of the adapter (`logger`, `trustProxy`, ...) | NU0006 ``the option `logger` of `new FastifyAdapter()` is not supported yet: Fastify's defaults are reproduced`` |
| a Fastify instance, or options that are no object literal | NU0006 ``` `new FastifyAdapter()` takes no Fastify instance and no options known only at run time here: Fastify's defaults are reproduced ``` |
| `cors`, `rawBody: true`, `bodyParser: false`, `forceCloseConnections: true`, `instrument` in `NestFactory.create()` | NU0006 ``the option `cors` of `NestFactory.create()` is not supported on Fastify yet: ...`` with the reason |
| `app.register()`, `inject()`, `use()`, `enableCors()`, `useBodyParser()`, `enableShutdownHooks()` | NU0006 ``` `app.register()` is not supported on Fastify: ... ``` with the reason |
| `app.getHttpAdapter()` and `getInstance()` (hooks, decorators, plugins) | NU0006 ``` `app.getHttpAdapter()` is not supported on Fastify: the adapter and the Fastify instance (`getInstance()`, its hooks, decorators and plugins) are not exposed ``` |
| an options object of `app.listen()` | NU0006 ``an options object of `app.listen()` is not supported on Fastify yet: it takes a port and a host here`` |
| a host that is no IP address or `'localhost'` written there | NU0006 ``the host of `app.listen()` on Fastify must be an IP address or 'localhost' written here (`app.listen(port, '0.0.0.0')`): ...`` |
| `//` in a route path or the global prefix | NU0002 ``a route path with `//` is not supported on Fastify yet: find-my-way matches both slashes there``, NU0006 ``a global prefix with `//` ...`` |
| two routes of one method whose paths differ in parameter names at most | NU0002 ``the route `GET /a/:y` is declared twice for Fastify's router (as `/a/:x` before): Nest's start fails there (`Method 'GET' already declared for route ...`)`` |
| `@Res()`, `@Sse()` | NU0003 ``` `@Res()` is not supported on Fastify yet: what a handler does with Fastify's reply is not reproduced ```, NU0001 ``` `@Sse()` is not supported on Fastify yet ``` |
| `@RouteConfig()`, `@RouteConstraints()`, `@RouteSchema()` | NU0001 ``` `@RouteConfig` is not supported yet ``` |
| another property of the request (`raw`, `log`, `id`, `routeOptions`, `server`, ...), and Express's `request.get()` | NU0004 ``` `request.raw` of Fastify's request is not supported yet ```, ``` `request.get()` is Express's: Fastify's request has no such method (read `request.headers`) ``` |
| packages reproduced as they answer on Express: `@nestjs/platform-express`, `@nestjs/serve-static`, `@nestjs/throttler`, `@nestjs/passport`, `@nestjs/cache-manager`, `@nestjs/observe`, `express`, `body-parser`, `cookie-parser`, `helmet`, `multer`, `passport`, `passport-jwt`, `passport-local`, `hbs`; also `fastify` and `@nestjs/platform-fastify/multipart` (imports of types only are none) | NU0010 ``` `@nestjs/throttler` is not supported in an application on Fastify: its guard is reproduced on Express's request and response ```, with the reason of each package |
| `SwaggerModule` (the decorators of @nestjs/swagger are accepted) | NU0010 ``` `SwaggerModule` of @nestjs/swagger is not supported on Fastify yet: its pages are reproduced as Express serves them ``` |

It does not matter how such a package gets into the application. `import`,
`import x = require()`, `require()` and `import()` are refused where they name it. What a
file of the application re-exports (`export { X } from`, `export *`) is refused where the
application uses it: ``` `ThrottlerGuard` of @nestjs/throttler is not supported in an
application on Fastify: its guard is reproduced on Express's request and response ```.

Module classes that configure middleware (`configure(consumer)`) and exception filters are
refused as on Express. The tests are `crates/nest-ultrafast-cli/tests/fastify.rs`.

**Static files.** `app.useStaticAssets({ root, prefix })` is @fastify/static's route
`<prefix>*` for `GET` and `HEAD`: a more specific route of the application wins, the global
prefix does not move it, guards and interceptors do not run, and a missing file is Nest's
404. Only the plain spelling of a path is served (`//`, `.`, `..`, `\` and, on a file system
that ignores case, another case are 403), a directory answers with its index without a
redirect, and 412 and 416 are Nest's JSON errors. `root` is an absolute path known when the
application is built (`join`/`resolve` of `__dirname` or `process.cwd()`, or a string), and
the files are read while the application runs. The options `index` (`false` or an array),
`extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge` in milliseconds,
`immutable`, `acceptRanges` and `decorateReply` are reproduced.

**Views.** `app.setViewEngine({ engine: { handlebars }, templates })`, `handlebars` being
`import handlebars from 'handlebars'`, with `@Render('name')` is @fastify/view, which calls
Handlebars without hbs: the same templates as with hbs on Express (its row under
[NU0010](#nu0010-unsupported-package-api-or-version)) are supported, but
there is no `layout.hbs`, `layout` and `settings` in the data are plain data, a property that
is not the object's own renders empty (with Handlebars' notice on stderr), and a name with
another extension (`page.html`) is that file. The build checks the views that routes name.
A view is read on every request; under `NODE_ENV=production` its compiled template is kept
(100 entries, two for each view).

They need `@fastify/static` `>=10.1.10 <11.0.0` with `@fastify/send` `>=4.2.1 <5.0.0` and
`mime` 3.0.0, `@fastify/view` 10, 11 or 12, and `handlebars` `>=4.7.6 <5.0.0`: another
release is a NU0010 at the call. Also refused:

| What | Message |
| --- | --- |
| `wildcard: false`, `redirect: true`, `setHeaders`, `list`, `preCompressed`, `allowedPath`, `serve`, `constraints`, `prefixAvoidTrailingSlash` | NU0006 ``the option `setHeaders` of `app.useStaticAssets()` is not supported on Fastify yet`` |
| a relative `root`, an array or none | NU0006 ``the option `root` of `app.useStaticAssets()` must be an absolute path here (with another one @fastify/static fails the start)`` |
| a `prefix` with other characters than a plain path's | NU0006 ``the option `prefix` of `app.useStaticAssets()` must be a plain path here that starts with a slash, such as '/public/'`` |
| `index` as a string, `maxAge: '1d'`, a value known only at run time | NU0006 ``the option `maxAge` of `app.useStaticAssets()` must be a number of milliseconds (...)`` |
| a second mount with the same prefix, or without `decorateReply: false` | NU0006 ``a second `app.useStaticAssets()` without `decorateReply: false` is not supported on Fastify: ...`` (Node fails the start) |
| another engine, `app.setViewEngine('hbs')`, a second call | NU0006 ``the view engine `ejs` is not supported on Fastify: only `handlebars` is`` |
| `layout`, `options`, `viewExt`, `defaultContext`, `propertyName`, `production`, `maxCache`, `includeViewExtension` | NU0006 ``the option `layout` of `app.setViewEngine()` is not supported on Fastify yet`` |
| `@Render()` without `app.setViewEngine()` | NU0001 ``` `@Render('index')` without `app.setViewEngine()` in the bootstrap is not supported on Fastify: ... ``` (Node answers 500) |

### Standalone application contexts

M19, since 0.16.0. `NestFactory.createApplicationContext(M,
options)` is a create of its own kind (`handler.mjs` `bootCall`, `bootstrap.mjs`
`createContext`; IR 33 `bootstrap.context`, LIR 28 `Bootstrap.context`): the container,
the instances and `init()`'s hooks at the call (runtime `boot::create`, `di.rs`
`initialize_context`), no HTTP layer, and the binary ends as Node does once the
bootstrap has settled and no ref'd timer is left. The value it returns, and any value
typed `INestApplicationContext`, is Nest's application for the bootstrap code
(`isNestApplication`), and its methods are read by `contextMethod`:

- `get(token)` and `get(token, { strict })` with the options written in place (`appGet`):
  a class provider, `ConfigService`, or a string token (a string or a `const` of one) whose
  provider is `useValue` or `useFactory`, read as a value (a class or an alias under a
  string token is refused by the lowering). A token no module provides is no build
  error on a context: `appGetProviders` marks it `missing` and the runtime throws Nest's
  `UnknownElementException` text when the call runs (`boot::Provided::Missing`); on the
  HTTP application it stays NU0009. `{ strict: true }` needs the context the call runs
  on (`contextOf`: the value `createApplicationContext()` or `select()` returned, through
  `const`s): on the root context Nest searches `contextModule`, the container's first
  module, which is Nest's own `InternalCoreModule` (`scanner.scan()` registers it first
  in every 12.x release), so an application provider is always missing there; on a
  selected context, the selected module (`strictModule`).
- `select(module)` (`selectOf`, `resolveContext` once the module graph is read): a module
  class, found when that class itself is imported or is the root, or the `const` that an
  `imports` list holds (Nest's default module ids are by reference, so a
  `X.register()` made in the call is never found and is refused). A module class the
  container lacks is Nest's `UnknownModuleException` when the call runs; a dynamic module
  nobody imports is refused (its message names the class, which the build does not work
  out). The selected context is not wrapped in Nest's exception proxy (`js::ClassRef::App
  { selected: true }`): its throws are plain rejections, as in Nest without select
  options.
- `await app.resolve(Class)` as on the HTTP application; `await app.init()` returns the
  context (Nest's `init()` returns at once when initialized); `await app.close()` or
  `return app.close()` (`boot::close`): `onModuleDestroy`, `beforeApplicationShutdown`,
  `onApplicationShutdown` with the signal `undefined`, again on each call (Nest's
  `shutdownPromise` only joins concurrent calls, from 12.0.2); `useLogger()` flushes the
  buffer (`createApplicationContext()` calls `flushLogsOnOverride()`, `log.rs`
  `flush_logs_on_override`) and `flushLogs()`.

Release differences inside 12.0.0 to 12.7.6 that a context meets, from the published
`@nestjs/core` tarballs: a failed `init()` flushes the buffered lines from 12.1.3 (the
existing `flushOnInitFailure` switch, R12); `select(m, { abortOnError })` exists from
12.3.0 (refused); module metadata as the root from 12.5.1 (refused); 12.7.5 calls a
hook once for an instance two modules share (a factory returning an imported provider),
which the binary does not model, for the HTTP application either (an open item). The other changes (`init()`/`close()` re-entry, the exception proxy's
`abortOnError` source, `InstanceLinksHost` re-indexing after lazy loads) do not change
what the subset does. `difftest/startup.mjs` runs the `sample-18-context`, `context` and
`context-rethrow` apps; the same 15 scenarios matched at `@nestjs/core` 12.0.1 (12.0.0's
JavaScript, with common 12.0.0, platform-express 12.0.1, express 5.2.1) and 12.7.6 in
both modes (a scratch probe at `7e0c376`).

A shutdown hook that throws or rejects is now logged as Nest logs it (`di.rs`
`hook_failed`: `Logger.error(reason, reason?.stack)` through `log::call`), for
`app.close()` and for a signal after `enableShutdownHooks()`; an error whose text is not
reproduced keeps the binary's line. Refused, each at the call or the option, with
`CONTEXT_HELP`: `select(m, options)`, `get(t, { each })`, options not written in place,
a `strict` that is not `true` or `false`, a strict `get()` whose context the build cannot
tell, `get()` of a module class, `init()`/`close()`/`useLogger()`/`flushLogs()` on a
selected context, `enableShutdownHooks()` on a context, a `close()` whose promise is kept
or read, the HTTP options (`HTTP_OPTIONS`), `instrument`, `forceConsole`, a second
context, module metadata or a package's module as the root, and `init()`/`close()`
through an `INestApplicationContext` that is the HTTP application. Tests:
`crates/nest-ultrafast-cli/tests/standalone_context.rs`. Its probe of eight calls (at
`82e1cab`; help lines left out):

```
error[NU0006]: `{ each: true }` of `app.get()` is not supported yet: Nest then returns every instance of the token, as an array
  --> src/main.ts:7:25
error[NU0006]: `strict` of `app.get()` must be `true` or `false` written here
  --> src/main.ts:8:33
error[NU0006]: `app.get(CtxModule)` of a module class is not supported: Nest returns the module's own instance, which nest-ultrafast does not make
  --> src/main.ts:9:11
error[NU0006]: the options of `app.select(module, options)` are not supported yet: `{ abortOnError }` there exists from @nestjs/core 12.3.0 on (before, Nest ignores it) and wraps the selected context in its own `ExceptionsZone`
  --> src/main.ts:10:25
error[NU0006]: `app.select()` takes a module class or the `const` holding a dynamic module the modules import (`imports: [dynamicModule]`) here: Nest finds a dynamic module by the object the `imports` hold, so one made in the call is never found
  --> src/main.ts:11:14
error[NU0006]: `init()` of a context `app.select()` returned is not supported yet: Nest's selected context is a context of its own (its `init()` runs the hooks again, its `useLogger()` flushes nothing); call it on the context `NestFactory.createApplicationContext()` returned
  --> src/main.ts:13:9
error[NU0006]: `app.enableShutdownHooks()` on a standalone application context is not supported yet: the binary listens for shutdown signals while an HTTP application serves
  --> src/main.ts:14:3
error[NU0006]: `app.select(LOOSE)` selects a dynamic module that no module of the application imports: Nest throws its `UnknownModuleException` there, naming the dynamic module's class, which nest-ultrafast does not work out
  --> src/main.ts:12:3
```

### Swagger setup

Since M16 the bootstrap may serve the OpenAPI document with `@nestjs/swagger`:

```ts
const config = new DocumentBuilder().setTitle('Cats').addBearerAuth().build();
const document = SwaggerModule.createDocument(app, config, { extraModels: [Owner] });
SwaggerModule.setup('docs', app, document, { jsonDocumentUrl: 'docs/openapi.json' });
if (process.env.DOCS === 'on') SwaggerModule.setup('more', app, () => SwaggerModule.createDocument(app, config));
```

The document depends on the whole application (its routes, the decorators' metadata,
the compiler plugin's), not on a request, so the build computes it: it emits the
application as `nest build` does with the tsc builder (the application's own TypeScript,
`@nestjs/swagger`'s compiler plugin from `nest-cli.json` with its options), runs it
in Node (`NestFactory.create(AppModule, { preview: true })`: no provider is created, no
lifecycle hook runs), replays the global prefix, and calls `createDocument()` and
`setup()` with the arguments the source gives. It records what each `setup()`
registers on Express (the UI page, `swagger-ui-init.js`, the JSON and YAML documents,
the guard that answers 404 for swagger-ui-dist's stock `index.html` and `LICENSE`, and
the static mount of swagger-ui-dist) and probes each answer; the binary serves those
bytes and headers, and the static files through the same `send` port as
`app.useStaticAssets()` (304, 206, 416, HEAD, ETag), from one zstd frame inside the
program that it decompresses on the first request. The run is made twice: when the two
differ (a `Date` or `Math.random()` in a decorator), the build refuses at the
`createDocument()` call. A `setup()` under an `if` (or any other code the bootstrap runs
at startup) is computed as if it ran and served only when the code reaches it; a
`createDocument()` or `setup()` that runs before the `app.setGlobalPrefix()` the build
replayed is refused at startup. A `setup()` after `app.listen()` is refused: Nest has
mounted its router and its 404 handler by then, so real Nest answers 404 for everything it
registers; the build refuses a call it sees running after one (later in a block around
it, in the callback of `app.listen()`, or in a function of the application called after
it) at the call, and the binary refuses any other at startup, naming the call
(`` `SwaggerModule.setup()` (src/main.ts:9:3) after `app.listen()` (Express mounts it
after the router then) ``). `difftest/apps/swagger-setup` (76 cases) and the
official sample `difftest/apps/sample-11-swagger` (22 cases) compare every answer with
real Nest in both modes; at the floors (`@nestjs/core` 12.0.1 since M18, 12.5.0 before,
and `@nestjs/swagger` 12.1.2, whose guard answers 404 for every method where 12.1.3 answers only GET and HEAD) alike.

The files cost size: `difftest/apps/hello-world` with one `setup()` added (swagger-ui-dist
5.35.0, 32 files, 12,467,151 bytes, packed into a 1,699,148-byte zstd frame) builds to 14,343,920
bytes instead of 12,587,680 with the engine and 3,973,088 instead of 1,917,344 with
`--native` (release build of 8b6ce48, Apple M5, macOS 27.2, rustc 1.98.1). `check` and
`build` need Node.js 22.15 or later for the zstd compression. Refused, each at its source
(`crates/nest-ultrafast-cli/tests/swagger_setup.rs`):

```
error[NU0006]: the arguments of `DocumentBuilder.setTitle()` must be known when the application is built (the document is computed then): `process.env.TITLE ?? 'Cats'` is not a literal
  --> src/main.ts:7:49
   = help: nest-ultrafast computes what `SwaggerModule.setup()` serves when the application is built, by running the application's modules in Node (`NestFactory.create(AppModule, { preview: true })`) with the installed @nestjs/swagger: it supports `const config = new DocumentBuilder()....build()` (one chain, arguments known when the application is built), `const document = SwaggerModule.createDocument(app, config, options)` and `SwaggerModule.setup(path, app, document, options)` (a plain path; options without functions, `patchDocumentOnRequest` or `customSwaggerUiPath`), also under a condition the code computes at startup; the document itself is not available to the application's code
error[NU0006]: the OpenAPI document `SwaggerModule.createDocument()` returns is computed when the application is built: the application's code may only pass it to `SwaggerModule.setup()` here (reading or changing it is not supported)
  --> src/main.ts:9:3
error[NU0006]: a `DocumentBuilder` is supported as one chain `new DocumentBuilder()....build()` here, not kept in a variable
  --> src/main.ts:7:19
error[NU0006]: the options of `SwaggerModule.setup()`: a function is not supported here (nest-ultrafast does not carry the application's functions into the build-time run of @nestjs/swagger yet)
  --> src/main.ts:8:105
```

Other messages: ``the path of `SwaggerModule.setup()` must be a plain path known when the
application is built here (...; no route parameters)``, `` `customSwaggerUiPath` of
`SwaggerModule.setup()` is not supported yet: it serves Swagger UI from another
directory``, ``what `SwaggerModule.setup()` serves cannot be computed: the swc builder of
nest-cli.json: nest-ultrafast computes what `SwaggerModule.setup()` serves from the
JavaScript the tsc builder emits`` (and for tsconfig `paths`, which `nest build`'s
tsconfig-paths hook rewrites, and a root module its file does not export), ``the
OpenAPI document differs between two runs of the application at build time (...)``,
``` `SwaggerModule.setup()` registers what nest-ultrafast does not reproduce: ... ```
(a route or a middleware the binary has no model of), ``` `SwaggerModule.setup()` after
`app.listen()` (src/main.ts:8:9) is not supported: Nest has mounted its router and its 404
handler by then, so Express would put what `setup()` registers after them; call it before
`app.listen()` ``` (at the `setup()` call, `crates/nest-ultrafast-cli/tests/swagger_setup.rs`), and, for a call outside the
bootstrap's own code or before `NestFactory.create()`, `` `SwaggerModule` of
@nestjs/swagger is not supported here: nest-ultrafast computes what
`SwaggerModule.setup()` serves when the application is built, from the bootstrap
function's own calls after `NestFactory.create()` ``.

Other messages: ``` `app.listen()` takes exactly a port here ```,
``the port must be a number or `process.env.NAME` (with a number as default) here``,
``the host must be a string or `process.env.NAME` (with a string as default) here``,
`cannot find the invoked bootstrap function`, `unsupported statement in the entry file`,
`the root module must be a class declared in this application`, `<n> is not a TCP port`,
``` `app.get()` takes a class here: `ConfigService`, or a class provider of the application ```,
``` `app.get()` after `app.listen()` is not supported yet: call it before ```,
``` `app.useLogger()` takes `false`, an array of log levels or a `Logger` of @nestjs/common (`new Logger(context)`, or a `const` of one) here; ... ``` (the statement form; the bootstrap read as code also takes a provider of the application, above),
``a `.catch()` handler of `bootstrap()` that does not end with `process.exit()` is not supported yet: ...``.

## NU0007: unsupported class member

A provider or controller may contain fields (with or without an initializer), methods,
getters, static fields and methods, `@Inject()` properties (M4) and a constructor whose
parameters are injected by type or with `@Inject(token)`, optionally `@Optional()`, with
a body (M10, see NU0004); it may extend classes of the application (M10). A module class
may only have static methods (its dynamic modules).

```
error[NU0007]: setters are not supported yet
  --> src/cats.service.ts:12:3
```

Other messages: ``extending `Logger` of a package is not supported yet``,
`only a class of this application can be extended here: a mixin or another expression cannot`
(`implements` is fine), ``` `PlainChild` uses the constructor of `Plain`, which has no
decorator: TypeScript records no parameter types for it, so Nest would inject nothing; add
`@Injectable()` to `Plain` ```, `decorated methods of a base class (route handlers, package listeners) are not supported yet`,
`module inheritance is not supported yet`, `module classes with members other than static methods are not supported yet`,
`only fields, methods, getters, static fields and methods and a constructor are supported in classes yet`,
``` `@InjectRepository` on constructor parameters is not supported yet ```
(any decorator but `@Inject` and `@Optional`; `on properties` for a property),
``` `@Inject` must be called: `@Inject()` ```, `` `@Inject()` takes one token ``,
`` `@Optional()` takes no arguments ``, ``` `@Optional()` on a property needs `@Inject()` ```,
`static injected properties are not supported`,
`constructor parameters must be plain ASCII names here` (`injected properties`),
`default values of constructor parameters are not supported yet`,
``` injecting `JwtService` from a package is not supported yet ``` (`Reflector` from
`@nestjs/core` is injected since M3b, and the services of the supported packages),
`injecting a module class is not supported yet`, ``` `abstract` methods are not supported yet ```,
`fields need a plain ASCII identifier name here`, `route handlers need a plain identifier name`.

On a class that translated code creates with `new` (M4 quick wins, see NU0004):
``static blocks of `User` are not supported yet``, ``setters of `User` are not supported yet``,
``methods of `User` are not supported yet: it is created with `new` in translated code``,
`computed and private member names are not supported yet`,
`constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here`.

## NU0009: dependency injection that Nest rejects at startup

Wiring that makes `NestFactory.create()` throw. The build resolves the modules with the
runtime's own container (see [architecture.md](architecture.md#dependency-injection))
and reports Nest's exception message word for word: the first paragraph as the message,
the rest as help, at the source of the problem (the constructor parameter, the
`imports`/`providers`/`exports` entry). `node difftest/wiring.mjs` compares these with
what real Nest prints for every fixture in `crates/nest-ultrafast-cli/tests/fixtures/wiring`.

```
error[NU0009]: Nest can't resolve dependencies of the CatsController (LoggerService, ?). Please make sure that the argument CatsService at index [1] is available in the AppModule module.
  --> src/cats.controller.ts:9:5
   = help: Potential solutions:
           - Is AppModule a valid NestJS module?
           - If CatsService is a provider, is it part of the current AppModule?
           - If CatsService is exported from a separate @Module, is that module imported within AppModule?
             @Module({
               imports: [ /* the Module containing CatsService */ ]
             })

           For more common dependency resolution issues, see: https://docs.nestjs.com/faq/common-errors
error[NU0009]: Nest cannot create the BModule instance.
The module at index [0] of the BModule "imports" array is undefined.
  --> src/b.module.ts:5:13
   = help: Potential causes:
           - A circular dependency between modules. Use forwardRef() to avoid it. Read more: https://docs.nestjs.com/fundamentals/circular-dependency
           - The module at index [0] is of type "undefined". Check your import statements and the type of the module.

           Scope [AppModule -> AModule]
```

The cases, with the Nest exception each one mirrors:

| Fixture | Wiring | Nest's exception |
| ------- | ------ | ---------------- |
| `missing-provider` | a dependency no visible module provides | `UnknownDependenciesException` |
| `not-exported` | provided by an imported module that does not export it | `UnknownDependenciesException` |
| `interface-token` | a parameter typed with an interface (its token is `Object`) | `UnknownDependenciesException` (the "import type" variant) |
| `provider-cycle` | two providers that inject each other from two files | `UndefinedDependencyException` for the class whose file loads second |
| `module-cycle` | two modules that import each other | `UndefinedModuleException`, with Nest's scope |
| `unknown-export` | an export the module neither provides nor imports | `UnknownExportException` |
| `provider-in-imports` | an `@Injectable()` class in `imports` | `InvalidClassModuleException` |
| `declared-later` | a dependency declared further down the same file | Node's `ReferenceError: Cannot access 'X' before initialization` |
| `unknown-token` | `@Inject('CONFIG')` that nothing provides | `UnknownDependenciesException` (the token quoted) |
| `token-not-exported` | a token a dynamic module provides but does not export | `UnknownDependenciesException` |
| `factory-unknown-symbol` | a `useFactory` whose `inject` names a symbol nothing provides | `UnknownDependenciesException` for the factory's token, `Symbol(PREFIX)` |
| `unknown-export-token` | an exported string token the module does not provide | `UnknownExportException` |
| `property-token` | an `@Inject('PREFIX')` property nothing provides | `UnknownDependenciesException`, the property variant |
| `existing-missing` | `useExisting` of a token nothing provides | `UnknownDependenciesException` for the alias |

Also covered by the container's unit tests: a class that injects itself
(`UnknownDependenciesException`), a provider that injects its own token (unless
`@Optional()`), an `undefined` entry in `providers`, `controllers` or `exports`
(`UndefinedModuleEntryException`), providers that are visible only through a re-exported
module or a global module, and an export of a module class the module does not import.

## NU0008: project setup

The application root cannot be loaded as a Nest project. The frontend reads the tsconfig
and the entry file the way `nest build` and `nest start` do (the rules, with the Nest CLI
code they follow, are at the top of `frontend/lib/project.mjs`):

- **nest-cli.json**: `nest-cli.json` or `.nest-cli.json` in the application directory.
  Without one, a [Nest monorepo](https://docs.nestjs.com/cli/monorepo) workspace above it
  whose `projects` has the directory as `root`: `--app apps/admin` reads the `admin` project
  the way `nest build admin` does, from the workspace. `--app` at the workspace reads its
  default project (the top-level values), as `nest build` does.
- **tsconfig**: `compilerOptions.tsConfigPath` (the project's, else the top-level one),
  else tsconfig.build.json, else tsconfig.json. A solution-style tsconfig (`files: []` and
  `references`, as Nx writes) is not a program: the program is the first referenced
  project, in the order listed, that holds the entry file. Only that project is
  type-checked.
- **entry file**: `entryFile` and `sourceRoot` name a file in the build output: `nest start`
  runs `<outDir>/<sourceRoot>/<entryFile>.js`, else `<outDir>/<entryFile>.js`. The entry is
  the source file TypeScript compiles to it, so `entryFile: "backend/src/main"` under
  `rootDir: ".."` is `backend/src/main.ts`. When no source file compiles to either (no
  outDir, or a build other than `nest build`), and for the swc, webpack and rspack builders,
  it is `<sourceRoot>/<entryFile>.ts`.

```
error[NU0008]: entry file src/backend/src/server.ts is not part of the TypeScript program
  --> src/backend/src/server.ts:1:1
   = help: check `sourceRoot`/`entryFile` in nest-cli.json and `include` in tsconfig; `nest start` runs dist/src/backend/src/server.js, else dist/backend/src/server.js, and no source file compiles to either
```

Other messages:

- `no tsconfig.json in the application root`
- `entry file src/main.ts is not part of the program of any project tsconfig.json references (tsconfig.spec.json, tsconfig.app.json)`
- `apps/gateway/tsconfig.missing.json, the tsconfig nest-cli.json names, does not exist`
- `cannot parse nest-cli.json: <the JSON error>`

Measured for 0.3.0 over the real-app corpus cache (`corpus/.cache/real` then, inside the
repository; since M15 `~/.cache/nest-ultrafast/corpus-real`:
the frontend run on each of the 42 apps' `appDir` before and after this loading, Apple M5,
32 GB, 2026-12-15): the 6 apps that stopped at NU0008 all get past it, and the other 36
report exactly what they did before. The column is what that recount found; where the
full corpus run at `0f99d65` found more, the
[corpus](../corpus/real/README.md#apps) has the current stop.

| App | Layout | Now stops at |
| --- | --- | --- |
| wikidocs | output-relative `entryFile` | NU0006, NU0004 |
| swetrix | Nest monorepo project directory | NU0006, NU0010 |
| goat-it-api | solution tsconfig | NU0006, NU0010 |
| ghostfolio | solution tsconfig | NU0000: 2 errors, the 2 its own `tsc -p apps/api/tsconfig.app.json` reports |
| shipkeep | solution tsconfig | NU0000: 379 errors, the 379 its own `tsc -p` reports (211 TS2307: workspace packages not built); with them built (the corpus's `prepare`), `main.ts` (2 NU0006) |
| openclockwork | solution tsconfig | a crash of the frontend's `main.ts` reader on its `app.enableCors()` options, fixed in `0f99d65`; now its modules are read (module diagnostics) |

## NU0010: unsupported package API or version

Since M5, official packages are supported one by one, each by a module of its own
([architecture.md](architecture.md#packages)). For a supported package, the build
checks two things where the package is used:

- **The installed version.** The support reproduces the package's behavior as it was
  written and difftested against one version, and accepts that version up to the next
  major (for a 0.x package, the next minor), which a daily drift workflow difftests as
  they are released; the packages it runs are checked the same way, as Node would load
  them from it ([version policy](architecture.md#version-policy)). Anything older than
  the tested version, a next major, or a prerelease fails the build: it was never
  compared, and the binary may answer differently.
- **The API and its options.** Only the listed exports and methods are translated, and
  their options must be literals the build can read (see below). Each unsupported
  option is a diagnostic of its own, naming it.

| Package | Versions | What runs with it (checked) | Translated |
| --- | --- | --- | --- |
| `@nestjs/serve-static` | `>=12.1.1 <13.0.0` | `express` `>=5.2.1 <6.0.0` (as the core), `serve-static` `>=2.2.1 <3.0.0`, `send` `>=1.2.1 <2.0.0`, `mime-types` 3.0.2 and `mime-db` 1.54.0 exactly ([why](architecture.md#version-policy)) | `ServeStaticModule.forRoot(...options)` with `rootPath`, `serveRoot`, `useGlobalPrefix`, `exclude` and `serveStaticOptions` (`fallthrough`, `redirect`, `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge`, `immutable`, `acceptRanges`) |
| `@nestjs/cache-manager` | `>=12.0.5 <13.0.0` | `cache-manager` `>=7.2.9 <8.0.0`, `keyv` `>=5.6.0 <6.0.0` | `CacheModule.register(options?)` with `ttl` (milliseconds) and `isGlobal`; `CacheInterceptor` by class (`@UseInterceptors()` on a controller or handler, or an `APP_INTERCEPTOR` provider with `useClass`); `@CacheTTL(ms)` and `@CacheKey(key)` with literals, on a handler or a class; `get`, `set`, `del` and `clear` of the cache injected as `@Inject(CACHE_MANAGER)` or by the `Cache` class |
| `@nestjs/event-emitter` | `>=12.0.3 <13.0.0` | `eventemitter2` `>=6.4.9 <7.0.0` | `EventEmitterModule.forRoot(options?)` with `global`; `emit` and `emitAsync` of an injected `EventEmitter2`; `@OnEvent(event, options?)` on methods of providers and controllers with a string event and `prependListener`, `priority` (a finite number) and `suppressErrors: true` |
| `@nestjs/config` | `>=12.1.1 <13.0.0` | `dotenv` `>=18.0.3 <19.0.0`, `es-toolkit` `>=1.53.1 <2.0.0` (both loaded by the package) | `ConfigModule.forRoot(options?)` once per application, with `envFilePath` (a path or an array of paths), `load` (configuration factories), and `true`/`false` for `isGlobal`, `cache`, `ignoreEnvFile`, `override`, `skipProcessEnv` (and `validatePredefined`/`ignoreEnvVars`, which change nothing without validation); `ConfigModule.forFeature(config)`; `ConfigModule` imported by itself; `registerAs(name, factory)` with a string name; `get` and `getOrThrow` of an injected `ConfigService`. A configuration factory (a function, `registerAs(name, function)`, or a `const` or default export of one) is translated like a `useFactory`, with the NU0004 subset |
| `@nestjs/swagger` | `>=12.1.2 <13.0.0` | `SwaggerModule.setup()`'s answers and swagger-ui-dist's files, computed at build time ([Swagger setup](#swagger-setup)); its decorators only record metadata, which the build leaves out | its decorators that only record OpenAPI metadata (`@ApiTags`, `@ApiOperation`, `@ApiResponse` and its `@Api*Response` and `@ApiDefaultResponse` shortcuts, `@ApiProperty`, `@ApiPropertyOptional`, `@ApiResponseProperty`, `@ApiHideProperty`, `@ApiParam`, `@ApiQuery`, `@ApiBody`, `@ApiHeader`, `@ApiHeaders`, `@ApiBearerAuth`, `@ApiBasicAuth`, `@ApiCookieAuth`, `@ApiOAuth2`, `@ApiSecurity`, `@ApiExcludeEndpoint`, `@ApiIncludeEndpoint`, `@ApiExcludeController`, `@ApiExtraModels`, `@ApiConsumes`, `@ApiProduces`, `@ApiSchema`, `@ApiExtension`, `@ApiCallbacks`, `@ApiWebhook`) on controllers, route handlers, DTOs and classes created with `new`; `getSchemaPath()` and `refs()` |
| `@nestjs/platform-express` (file uploads, M16) | `>=12.5.0 <13.0.0` (since M18 above Nest core's floor: below 12.5.0 the multer forms are refused, [releases before a fix](#releases-before-a-fix)) | `multer` `>=2.5.0 <3.0.0`, `busboy` `>=1.6.0 <2.0.0`, `streamsearch` `>=1.1.0 <2.0.0`, `append-field` `>=1.0.0 <2.0.0` and `type-is` `>=1.6.18 <2.0.0` (`media-typer` `>=0.3.0 <0.4.0`), as multer loads them | `FileInterceptor(name, options?)`, `FilesInterceptor(name, maxCount?, options?)`, `FileFieldsInterceptor([{ name, maxCount? }], options?)`, `AnyFilesInterceptor(options?)` and `NoFilesInterceptor(options?)` in `@UseInterceptors()`, with literal names and counts and literal options `limits` (numbers, arithmetic on them), `preservePath`, `defParamCharset`, `defCharset`; `MulterModule.register(options?)`, `MulterModule.registerAsync({ imports, inject, useFactory })` and `MulterModule` by itself; files kept in memory ([file uploads](#file-uploads-multer)) |
| `@nestjs/jwt` | `>=12.0.5 <13.0.0` | `jsonwebtoken` `>=9.0.2 <10.0.0`, `ms` `>=2.1.3 <3.0.0` (jws and jwa float under jsonwebtoken's own ranges) | `JwtModule.register(options)` (`global` written as `true`/`false`; with `@nestjs/config`, no `process.env` read or call in the options: they run where the module is defined), `JwtModule.registerAsync({ imports, inject, useFactory, global })` (a factory that reads `process.env` or values it injects, or, since `d859b70`, calls methods of the class instances it injects: `inject: [ConfigService]`, `useFactory: (config: ConfigService) => ({ secret: config.get('JWT_SECRET') })`, see [NU0005](#nu0005-unsupported-module-metadata-or-provider)), `JwtModule` imported by itself or re-exported (`exports: [JwtModule]`), and `sign`, `signAsync`, `verify`, `verifyAsync`, `decode` of an injected `JwtService` with HMAC secrets (HS256, HS384, HS512); `instanceof JsonWebTokenError`/`TokenExpiredError`/`NotBeforeError`. `useClass`, `useExisting`, `extraProviders`, `secretOrKeyProvider` and `secretOrPrivateKey` written in the call are NU0010 |
| `@nestjs/passport` | `>=12.0.2 <13.0.0` | `passport` `>=0.7.0 <0.8.0`; strategies: `passport-jwt` `>=4.0.1 <5.0.0` (`jsonwebtoken` `>=9.0.2 <10.0.0`, `passport-strategy` `>=1.0.0 <2.0.0`), `passport-local` `>=1.0.0 <2.0.0` (`passport-strategy` `>=1.0.0 <2.0.0`), each resolved from the application's file that names it | `PassportModule` imported by itself, `PassportModule.register({ defaultStrategy, session, property: 'user' })` (literals; they change nothing for the guards here); strategies `class X extends PassportStrategy(Strategy, name?)` of passport-jwt and passport-local, with or without a constructor, code before `super(...)`, and `super(options)` an object literal evaluated as written (passport-jwt: `jwtFromRequest` one of `ExtractJwt.fromAuthHeaderAsBearerToken()`, `fromAuthHeaderWithScheme(s)`, `fromHeader(n)`, `fromUrlQueryParameter(n)`, `fromBodyField(n)` or `fromExtractors([...])` of them, `secretOrKey` (HMAC), `ignoreExpiration`, `algorithms`, `audience`, `issuer`, `passReqToCallback`; passport-local: `usernameField`, `passwordField`, `passReqToCallback`), and their `validate(...)` (sync or async, a user, a falsy value, `[user, info]`, or a throw); `AuthGuard(name)` in `@UseGuards()`, and classes that extend it: empty, with `canActivate(context)` (calling `super.canActivate(context)`, awaited or not) and with `handleRequest(err, user, info, context, status)` (`err` and `info` may be tested, thrown again — also `throw err \|\| new X()` — compared with `instanceof`, and passed to `super.handleRequest(...)`; `context` only passed on to it); `req.user` and `req.authInfo`. Other strategies (OAuth, API keys, `passport-strategy`'s `Strategy`), `AuthGuard()` without a name, `AuthGuard([...])`, `PassportModule.registerAsync()`, `property` other than `'user'`, `secretOrKeyProvider`, `jsonWebTokenOptions`, an application function as `jwtFromRequest`, `callbackArity`, and replacing `getRequest`, `getResponse`, `getAuthenticateOptions`, `logIn` or `options` of `AuthGuard()` (NU0007) are NU0010; reading `handleRequest`'s `context` is NU0004 |
| `@nestjs/typeorm` (M13) | `>=12.0.3 <13.0.0` | `typeorm` `>=0.3.31 <0.4.0` or `>=1.1.3 <2.0.0` (loaded by the package; its `DataSource` is checked where it is used; the two majors send the same statements for these forms, compared at M13 T1, T2 and T3, except that 1.x throws a `TypeORMError` for an `undefined` or `null` where value that 0.3.x leaves out, that `whereInIds()` of one id (the row `save()` loads and updates, `update(id)`, `delete(id)`) is `= $n` in 1.x and `IN ($n)` in 0.3.x, and that 0.3.x writes the names into the statement of `hasTable()` (migrations), and, in query builders (M13 T4), that 0.3.x lists the columns `select()` names in the entity's column order (1.x in the order they were named) and writes an `ORDER BY` of a selection's alias without quotes (1.x quotes it): the binary does what the installed major does), `pg` `>=8.21.0 <9.0.0` (loaded by typeorm; 8.21.0 difftested at M13 T2): the binary talks to Postgres itself, as node-pg does | `TypeOrmModule.forRoot(options)` (with `@nestjs/config`, no `process.env` read in the options: they run where the module is defined) and `TypeOrmModule.forRootAsync({ imports, inject, useFactory })`, once per application, with `type: 'postgres'`, `url` (`postgres://user:password@host:port/database`, no query parameters) or `host`, `port`, `username`, `password`, `database` (node-pg's defaults and `PGHOST`, `PGPORT`, `PGUSER`, `PGPASSWORD`, `PGDATABASE` fill what is missing), `synchronize`, `logging` and `autoLoadEntities` `false`, `entities: [User, ...]` (entity classes), `migrationsRun` (M13 T3) with `migrations: [Migration1700000000000, join(__dirname, '../migrations/*.js')]` (migration classes, or `join()` of node:path with `__dirname` and a glob of `*`, `**` and `?` resolved at build time against the compiled paths of the program's files, which must export migration classes only; a migration class has `up(queryRunner)` made of `await queryRunner.query('<SQL>')` statements and at most a literal `name` field; TypeORM's `migrations` table, the pending migrations by name in timestamp order and their records run in one transaction at startup), `retryAttempts` and `retryDelay`; `DataSource` injected by type or with `@InjectDataSource()`, and its `query(sql, parameters?)` (rows through pg-types' default parsers, `[rows, rowCount]` for `UPDATE`/`DELETE`, `QueryFailedError` with the server's message). Entity classes (M13 T2): `@Entity()`/`@Entity(name)`/`@Entity({ name })` (table names by `DefaultNamingStrategy`), `@Column`, `@PrimaryColumn`, `@PrimaryGeneratedColumn()`/`('increment')`/`('uuid')`, `@CreateDateColumn`, `@UpdateDateColumn` with the options `type`, `name`, `nullable`, `default`, `unique`, `length`, `precision`, `scale`, `comment`, `charset`, `collation` and constraint names, of the types `int`, `int2`, `int4`, `int8`, `integer`, `smallint`, `bigint`, `numeric`, `decimal`, `real`, `float4`, `float8`, `double precision`, `varchar`, `character varying`, `char`, `character`, `text`, `uuid`, `boolean`, `bool`, `timestamp`, `timestamptz`, `timestamp with/without time zone`, `date`, `json`, `jsonb` (or the type `string`/`number`/`boolean`/`Date` gives), `@ManyToOne`/`@OneToMany`/`@OneToOne(() => Entity, inverse?, options?)` with `nullable`, `onDelete`, `onUpdate`, `cascade`, `orphanedRowAction`, `deferrable`, `createForeignKeyConstraints`, `@JoinColumn({ name })`, and `@Index`/`@Unique`/`@Check` with literal arguments; `TypeOrmModule.forFeature([User, ...])` and `@InjectRepository(User)`; the repository's `find`, `findBy`, `findOne`, `findOneBy`, `findOneOrFail`, `findOneByOrFail`, `count`, `countBy`, `exists`, `existsBy` with `select` (an object), `where` (an object or an array of them; on a relation, a find operator compares its join column), `order` (`'ASC'`/`'DESC'`/`1`/`-1` or `{ direction, nulls }`), `skip`, `take`, and the operators `In`, `Not`, `IsNull`, `LessThan`, `LessThanOrEqual`, `MoreThan`, `MoreThanOrEqual`, `Like`, `ILike`, `Between`, `Equal`, `And`, `Or` (the SQL is TypeORM's, without joins; rows become instances of the entity class as TypeORM hydrates them; `EntityNotFoundError`, `EntityPropertyNotFoundError` and `TypeORMError` texts are exact). Writes (M13 T3): `create()` and `create(plain)` (an instance of the entity class as `new` makes it, with the fields `useDefineForClassFields` defines, then the plain object's columns), `merge(entity, ...plains)`, `save(entity)` of one entity or plain object (the row loaded by its primary key, the changed columns compared as TypeORM compares them, then `INSERT ... RETURNING` of generated, default and date columns or `UPDATE` of the changed columns with `CURRENT_TIMESTAMP` for the update date column, between `START TRANSACTION` and `COMMIT`, `ROLLBACK` on failure; nullable columns left `undefined` become `null` and the returned values are merged into the same object), `insert(values)` (`InsertResult`), `update(criteria, values)` (`UpdateResult`, `undefined` values left out) and `delete(criteria)` (`DeleteResult`) with an id, an array of ids or an object of columns (values or find operators) as criteria; values written as TypeORM's `preparePersistentValue()` makes them (`design:type` Boolean columns as `1`/`0`, json as `JSON.stringify()`, a `Date` of a `date` column as its local date). Query builders (M13 T4): `repository.createQueryBuilder(alias?)` (the alias defaults to the class name) and on it `select()`/`addSelect()` (strings and arrays of strings, with an alias), `where()`/`andWhere()`/`orWhere()` with condition strings and their parameters, `setParameter()`/`setParameters()`, `innerJoin()`/`leftJoin('alias.relation', 'joined', condition?, parameters?)` of the main alias's many-to-one, one-to-many and one-to-one relations, `orderBy()`/`addOrderBy()` (with `NULLS FIRST`/`LAST`, or an object), `skip()`/`take()` (with joins TypeORM's two queries: the page's distinct primary keys over the query as a subquery, then the rows of those entities), `limit()`/`offset()`, `getMany()`, `getOne()`, `getCount()`, `getManyAndCount()` (the count skipped when the page tells the total, as `lazyCount()` does), `getRawMany()`, `getRawOne()`; `insert().values(object or array).orIgnore().execute()` (`InsertResult`, generated values merged into the value objects by row, `ON CONFLICT DO NOTHING`), `update(Entity?, values?).set(values).where(...).execute()` (`UpdateResult`) and `delete().where(...).execute()` (`DeleteResult`). The SQL is TypeORM's: property names become `"alias"."column"` as its `replacePropertyNamesForTheWholeQuery()` regular expression finds them, `:name` becomes `$n` in the order of appearance (a name used again gets its number again) and `:...list` one parameter per element; `TypeORMError` texts (parameter keys, order directions, numeric inputs, unknown aliases and relations, empty write criteria) and `EntityPropertyNotFoundError`/`UpdateValuesMissingError` are exact. Written in the call: another `type`, `synchronize`/`logging`/`autoLoadEntities` other than `false`, `entities` entries that are no entity classes (glob paths, schemas), `ssl`, `extra`, `name`, any other option, `useClass`/`useExisting`, `dataSourceFactory`, `extraProviders`, `forFeature()`/`@InjectRepository()` of anything but an entity class (custom repositories) or with a data source name, `@InjectDataSource(name)`, a second `forRoot[Async]()`, the other exports of typeorm (`EntityManager`, `Raw`, `Any`, ...), the other methods of the query builders (`leftJoinAndSelect`, `innerJoinAndSelect`, `groupBy`, `having`, `setLock`, `from`, `into`, `orUpdate`, `returning`, `getQuery`, `stream`, ...) and functions (subqueries, `Brackets` factories) or spreads as their arguments and the other repository methods (`upsert`, `softDelete`, `restore`, `remove`, `increment`, `preload`, ...) are NU0010, as are `migrationsRun` other than a boolean, `migrations` entries that are paths (TypeORM reads them relative to the working directory), `join(__dirname, ...)` in an ECMAScript module (no `__dirname`) or with a glob using braces or brackets, migration files that export anything else, and migration classes whose `up()` does anything else (parameters, other calls, conditions) or that have other fields with values, a constructor, static members or a base class, and so is, on an entity class, anything else: methods, accessors, a constructor, static members, a base class, other decorators (class-transformer's, class-validator's) and options (`eager`, `lazy`, `select`, `array`, `enum`, `transformer`, `referencedColumnName`, ...), other column types, `@DeleteDateColumn`, `@VersionColumn`, `@ManyToMany`, `@RelationId`, a column whose type TypeORM cannot guess, an entity without a primary column, relations to an entity with a composite primary key; what a factory returns is checked when the data source is created ([Known differences](#known-differences)) |
| `@nestjs/observe` | `>=0.3.30 <0.4.0` | nothing it sends: it is reproduced unconnected | `export const { ObserveModule, ObserveInstrument } = createObserveModule();` without options, once, at the top level of a file; `ObserveModule.forRoot(options)` once, with `appKey` and `appSecret` the placeholders `'YOUR_APP_KEY'` and `'YOUR_APP_SECRET'` (literal, or the fallback of `process.env.NAME ?? ...` or `\|\|`), a string `serviceId` and a boolean `enabled`; `instrument: ObserveInstrument` in `NestFactory.create()` |
| `@prisma/client` (M14) | `7.10.1` exactly (`prisma` and the generated client too: its `clientVersion` 7.10.1 and engine hash `d1b3f37`) | `@prisma/adapter-pg` 7.10.1 exactly, `pg` `>=8.21.0 <9.0.0` (loaded by the adapter): the binary compiles each query with Prisma's own query compiler (the `query-compiler` crate of prisma-engines at `d1b3f37`, the engine the generated client ships as WASM) and runs the plan on its own Postgres client as adapter-pg does | The prisma-client-js generator's client (`node_modules/.prisma/client`, read from its `config`: schema, runtime data model and parameterization schema), datasource `postgresql`, no preview features. A class of the application that extends `PrismaClient` with `super({ adapter: new PrismaPg(options) })` (options: a connection string, or `connectionString`, `host`, `port`, `user`, `password`, `database` and `max`; node-pg's defaults and `PG*` variables fill what is missing), one instance of it; `$connect()` and `$disconnect()` on it (no statement: Prisma 7 connects lazily; the pool is created by the first query and ended by `$disconnect()`); and `await <client>.<model>.<action>(args)` on an instance of that class (an injected dependency or `this`) for `findUnique`, `findUniqueOrThrow`, `findFirst`, `findFirstOrThrow`, `findMany`, `count` (with or without `select`), `aggregate` (`_count`, `_avg`, `_sum`, `_min`, `_max`) and `groupBy` (`by`, the aggregates, `where`, `orderBy`), with `where` (scalar filters: `equals`, `in`, `notIn`, `not`, `lt`, `lte`, `gt`, `gte`, `contains`, `startsWith`, `endsWith`, `mode: 'insensitive'`, `AND`, `OR`, `NOT`; relation filters: `some`, `none`, `every`, `is`, `isNot`, a to-one relation's own filter and `null`), `select`, `include` and `omit` (relations to-one and to-many at any depth, each with its own `where`, `orderBy`, `take`, `skip`, `cursor`, `distinct`, `select`/`include`; `_count` with `select` of relations, a relation's `where`, or `true`), `orderBy` (a relation's field too), `cursor`, `distinct`, `take` (negative too) and `skip`; String, Int, Float, Boolean, DateTime (a `Date`), Json, enums, nulls, Decimal (Prisma's decimal.js `Decimal`: `JSON.stringify` and string conversion) and Bytes (a `Uint8Array`: `JSON.stringify`, `length`, indices). Writes: `create`, `createMany` (`skipDuplicates`), `createManyAndReturn`, `update`, `updateMany`, `updateManyAndReturn`, `upsert`, `delete` and `deleteMany`, with nested writes (`create`, `createMany`, `connect`, `connectOrCreate`, `disconnect`, `set`, `upsert`, `update`, `delete` of relations) and `increment`/`decrement`/`multiply`/`divide`/`set`, the client's internal transaction around them and its value generators (`now()`, `@updatedAt`, `uuid()`, `cuid()`). Errors: `e instanceof Prisma.PrismaClientKnownRequestError` with `e.code`, `e.meta`, `e.clientVersion` and `e.name`. Raw SQL: `$queryRaw`/`$executeRaw` as a tag or of a `Prisma.sql` value, `$queryRawUnsafe`/`$executeRawUnsafe`, `Prisma.sql`, `Prisma.join`, `Prisma.raw`. Interactive transactions: `$transaction(callback, options)` awaited or returned where it is called, the callback an arrow function written there (`async` or not, at most one parameter) that the binary calls with the transaction's client `tx` as Prisma does: `BEGIN` (and `SET TRANSACTION ISOLATION LEVEL ...` for `isolationLevel`) on one pooled connection, the callback's queries, raw SQL and nested writes on `tx` there (also in methods of the application it is passed to, parameters typed `Prisma.TransactionClient`), `COMMIT` and the callback's result, or `ROLLBACK` and its error (an `HttpException` thrown inside answers its status); `maxWait` (2 s) and `timeout` (5 s) as Prisma's timers, P2028 when they pass ([Known differences](#known-differences)). Relations run as Prisma's plans do: one statement per level, the children of a level at once (`Promise.all`), so with a pool of several connections the statements land on the connections in Node's order. The arguments are serialized and parameterized as the client does (`serializeJsonQuery`, `parameterizeQuery`), so the SQL and its parameters are Prisma's. Written in the code: other `PrismaClient` options (`log`, `errorFormat`, `omit`, `transactionOptions`, ...), another adapter, a second argument of `new PrismaPg()`, a `PrismaClient` used directly (not through a class that extends it), the other `$` methods (`$extends`, `$on`, ...), `$transaction([...])` (the array form), `$transaction()` on `tx` (a nested transaction), a `$transaction()` callback that is no arrow function written there, that assigns a variable of the enclosing function or reads one the method assigns again (the callback runs on a copy of them), a `$transaction()` neither awaited nor returned, the other actions, a query that is neither awaited where it is called nor returned by an async function (Prisma runs a query only when its promise is awaited), spread or more arguments, other generated client versions, the `prisma-client` (TypeScript) generator, and Prisma 6 and older; what the arguments hold is checked when the query runs ([Known differences](#known-differences)) |
| `@nestjs/schedule` (M17) | `>=12.0.0 <13.0.0` | `cron` 4.4.0 exactly (every 12.x release pins it; since M17b 4.4.1 and 4.4.2 too, which an override can put under it), `luxon` `>=3.7.0 <4.0.0` (loaded by cron, which takes `~3.7.0`); the zones come from the IANA database jiff-tzdb bundles, the release of the oracle Node's ICU (2026e) ([why](architecture.md#nestjsschedule-m17)) | `ScheduleModule.forRoot(options?)` in a module's `imports`, with the literal options `cronJobs`, `intervals` and `timeouts`; on methods of providers and controllers, `@Cron(expression, options?)` with a constant expression (a string, `CronExpression.X`, a `const`, folded templates and arithmetic) and the constant options `name`, `timeZone`, `utcOffset`, `waitForCompletion`, `disabled`, `threshold`, `initialDelay` and `unrefTimeout`, `@Interval([name,] ms)` and `@Timeout([name,] ms)` with constants; `doesExist`, `getCronJob` (and the job's `start`, `stop`, `lastDate`, `fireOnTick`), `getCronJobs`, `deleteCronJob`, `getIntervals`, `getTimeouts`, `deleteInterval` and `deleteTimeout` of an injected `SchedulerRegistry`, on the jobs the decorators declare ([below](#nestjsschedule-and-nestjsthrottler-m17)); since M17b `addCronJob`, `addInterval`, `addTimeout`, `getInterval`, `getTimeout` on run-time entries and `@Cron()`'s expression and `timeZone` from `process.env` |
| `cron` (M17b) | `4.4.0`, `4.4.1`, `4.4.2` exactly | `luxon` `>=3.7.0 <4.0.0` (the copy cron loads; only its `DateTime`s) | `new CronJob(...)`, `CronJob.from({ ... })`, `new CronTime(...)`, a job's and a time's methods, the six `DateTime` methods ([below](#cron-luxon-and-jobs-made-at-run-time-m17b)) |
| `@nestjs/throttler` (M17) | `>=6.6.0 <7.0.0` (6.6.0 is the first release that accepts Nest 12) | nothing else: its guard, the in-memory `ThrottlerStorageService` and `normalizeIp` are reproduced for the installed release | `ThrottlerModule.forRoot(options)` (a list of throttlers, or `{ throttlers, setHeaders, errorMessage, ipv6SubnetPrefix }` with a string `errorMessage`) and `ThrottlerModule.forRootAsync({ imports, inject, useFactory })`, each throttler's `name`, `ttl`, `limit`, `blockDuration` and `setHeaders`, the in-memory storage; `ThrottlerGuard` as `APP_GUARD` (`useClass`), in `@UseGuards()`, and as the base of an application class that overrides `canActivate` (`super.canActivate(context)`), `getTracker` (`super.getTracker(req)`), `generateKey`, `shouldSkip`, `throwThrottlingException` (`super.` too) or `getErrorMessage`; `@Throttle({ name: { limit, ttl, blockDuration } })` and `@SkipThrottle(obj?)` on controllers and handlers with constant values (`seconds()` to `weeks()` too); `ThrottlerException` thrown, caught and tested with `instanceof` ([below](#nestjsschedule-and-nestjsthrottler-m17)) |
| `zod` (M21) | `>=4.6.7 <5.0.0` | nothing else: the schemas are read at build time and validated by the runtime's port of zod 4's classic API with its `en` messages ([architecture.md](architecture.md#standard-schema-zod-and-valibot-m21)) | schemas in a top-level `const` (in any file) that `@Body()`, `@Query()` or `@Param()` (`{ schema }`), `@SerializeOptions({ schema })` or `new StandardSchemaSerializerInterceptor(reflector, { schema })` name: `z.object({ ... })` (keys every object inherits refused), `z.string()`, `z.number()`, `z.boolean()`, `z.array(schema)`, `z.enum([...strings])`, `z.literal(string, number, boolean or null)`, `.int()`, `.min(n)`, `.max(n)`, `.optional()`, `.nullable()`, without custom messages; a shape's value may name another schema `const`. `z.config()` anywhere, other builders and methods (those of `z.coerce` and `z.iso` too), a function of anything but the package's own namespace (an object cast to its type), optional chaining, computed access (`z['string']()`) and spread arguments, and calls of zod in translated code (`.parse()`, `.safeParse()`) are NU0010 |
| `valibot` (M21) | `>=1.5.0 <2.0.0` | nothing else: the schemas are read at build time and validated by the runtime's port of valibot 1 with its messages and `_stringify` | the same places as zod: `v.object({ ... })` (an array taken as an object; keys an object or an array inherits refused), `v.string()`, `v.number()`, `v.pipe(schema, v.transform((input) => ...), ...)` with an arrow function of one plain parameter, compiled as application code; without custom messages. `setGlobalConfig()`, `setGlobalMessage()`, `setSchemaMessage()` and `setSpecificMessage()` anywhere, other schemas and actions, an async transform, a function of anything but the package's own namespace (an object cast to its type), optional chaining, computed access and spread arguments, and calls of valibot in translated code are NU0010 |
| `hbs` (M22) | `>=4.1.1 <5.0.0` (the copy Express loads; 4.1.0 renders without the prototype-access options) | `handlebars` `>=4.7.6 <5.0.0` (its parser checks the views at build time; the runtime's port renders them) | `app.setViewEngine('hbs')` (or views named with their extension, `@Render('page.hbs')`) with `app.setBaseViewsDir()` and `@Render('name')` ([architecture.md](architecture.md#server-side-views-m22)): `.hbs` templates of text, comments, `{{path}}`, `{{{path}}}`, `{{&path}}`, `{{#if}}`, `{{#unless}}` and `{{#each}}` of one path with `{{else}}`, and `~`. Everything else in a template a route names is NU0010 at its line; calls of hbs itself are refused where they are written |

An option value is a literal (string, number, boolean, `null`, `undefined`), an array or
object literal of them, a `const` holding one, or, for a path, `join`/`resolve`/`dirname`
of `node:path` over strings, `__dirname` (CommonJS), `dirname(fileURLToPath(import.meta.url))`
and `process.cwd()`. The binary computes such a path when it starts, as Node does: a
path from the compiled module's location is taken from the binary's (`<app>/dist/app`),
one from `process.cwd()` from its working directory.

The fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported-packages` gives (three of its seven):

```
error[NU0010]: `rootPath`: `where` is not a literal
  --> src/app.module.ts:10:17
   = help: nest-ultrafast reads `ServeStaticModule.forRoot()` options that are literals: `rootPath` (a string, or a path built with `join`/`resolve`/`dirname` from `__dirname`, `import.meta.url` or `process.cwd()`), `serveRoot`, `useGlobalPrefix`, `exclude` (paths) and `serveStaticOptions` (`fallthrough`, `redirect`, `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge` in milliseconds, `immutable`, `acceptRanges`)
error[NU0010]: `renderPath` is not supported yet: the fallback serves every path (`{*any}`)
  --> src/app.module.ts:11:7
   = help: nest-ultrafast reads `ServeStaticModule.forRoot()` options that are literals: `rootPath` (a string, or a path built with `join`/`resolve`/`dirname` from `__dirname`, `import.meta.url` or `process.cwd()`), `serveRoot`, `useGlobalPrefix`, `exclude` (paths) and `serveStaticOptions` (`fallthrough`, `redirect`, `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge` in milliseconds, `immutable`, `acceptRanges`)
error[NU0010]: `ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet
  --> src/app.module.ts:15:5
   = help: nest-ultrafast supports `ServeStaticModule.forRoot()` of @nestjs/serve-static
```

and, with another version installed (a copy of that fixture with the installed
`@nestjs/serve-static` faked as 12.0.0, at `6ddc6c5`; the same error follows at `15:5`,
the second call; the help line as the frontend of `8edcd0e` writes it, with every
package's range):

```
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0
  --> src/app.module.ts:9:5
   = help: nest-ultrafast supports @nestjs/serve-static >=12.1.1 <13.0.0, @nestjs/cache-manager >=12.0.5 <13.0.0, @nestjs/event-emitter >=12.0.3 <13.0.0, @nestjs/observe >=0.3.30 <0.4.0, @nestjs/config >=12.1.1 <13.0.0, @nestjs/swagger >=12.1.2 <13.0.0, @nestjs/jwt >=12.0.5 <13.0.0, @nestjs/passport >=12.0.2 <13.0.0, @nestjs/typeorm >=12.0.3 <13.0.0, typeorm >=0.3.31 <0.4.0 or >=1.1.3 <2.0.0, @prisma/client 7.10.1, @nestjs/platform-express >=12.5.0 <13.0.0, @nestjs/throttler >=6.6.0 <7.0.0, @nestjs/schedule >=12.0.0 <13.0.0
```

**@nestjs/swagger (M10).** Its decorators only record metadata, so the build leaves
them out ([why](architecture.md#nestjsswagger)) after checking each one in every file
Node loads: the version (once, at the first decorator), that it is called, where it is
(a method decorator on a class throws in Node), and its arguments, which run when the
class is defined and so must only read values that exist then: literals, object and
array literals, template strings of primitives, functions, module-level bindings
initialized by then, properties of enums, classes, namespace imports and object
literal `const`s, and `getSchemaPath()`, `refs()`, `Object.values()`/`Object.keys()`.
On a provider or a module class they stay NU0001 (`` `@ApiTags` is not supported yet ``).
Since M16 its compiler plugin is accepted with the tsc builder: the build emits the
application with it (its metadata reaches only `createDocument()`, which the build runs,
[Swagger setup](#swagger-setup)), and the order in which Node loads the application's
files follows that emit (the plugin adds an `import` of each file whose classes its
metadata names, or a `require()` in a decorator's arguments under CommonJS). With the
webpack builder it stays NU0010 (`the compiler plugin of @nestjs/swagger is not supported
with the webpack builder: ...`); with the swc builder it only writes `metadata.ts`.
The fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported-swagger` gives (nine of
its eleven; the others are NU0001 for `@ApiTags()` on a provider and NU0003 for a DTO
extending `PartialType()`):

```
error[NU0010]: the compiler plugin `@nestjs/graphql` is not supported: with the tsc builder it rewrites the JavaScript that `nest build` emits, which the build does not reproduce
  --> nest-cli.json:7:17
   = help: remove it from `compilerOptions.plugins`, or build with the swc builder
error[NU0010]: `@ApiProperty()`: `example()` runs code when the class is defined: nest-ultrafast accepts literals, object and array literals, classes, enums, module-level `const`s and functions (which it does not call) here
  --> src/cat.dto.ts:14:27
error[NU0010]: `@ApiProperty()`: `CONFIG.docs!` could be `null` or `undefined` when this decorator runs: nest-ultrafast reads properties of enums, classes, namespace imports and object literal `const`s here
  --> src/cat.dto.ts:18:31
error[NU0010]: `@ApiTags()` takes tag names (strings) here: for an object, @nestjs/swagger reads `name` and warns about `parent` and `kind` when the class is defined
  --> src/cats.controller.ts:13:10
error[NU0010]: `@ApiResponse()` takes an object literal of options here: @nestjs/swagger reads its properties and writes `type`, `isArray` and `description` into it when the class is defined
  --> src/cats.controller.ts:19:16
error[NU0010]: `@ApiExtension()` takes a key that starts with `x-` (a string literal) here: @nestjs/swagger throws when the class is defined otherwise
  --> src/cats.controller.ts:20:17
error[NU0010]: a function `enum` of `@ApiQuery()` is called when the class is defined; pass the enum itself here
  --> src/cats.controller.ts:21:36
error[NU0010]: `@ApiLink` of @nestjs/swagger is not supported yet
  --> src/cats.controller.ts:22:3
error[NU0004]: `swagger/apiOperation` is metadata that the decorators of @nestjs/swagger write, which the build leaves out; reading it is not supported
  --> src/doc.guard.ts:9:42
```

(the `help` of the decorator lines lists what is accepted). Other messages:
``` `@X` of @nestjs/swagger applies to a class or a method, not to a field ``` (and the
other places), ``` `@X` must be called: `@X()` ```, ``` `X` is not initialized yet when
this decorator runs (it is declared later, or in a file that is still loading) ```,
``` `X` is `undefined` when this decorator runs: its file is still loading (a circular
import) ```, ``` `X` is not a value of the module scope ```, ``` `X` is a getter, which
runs code here ```, ``` `@ApiHeaders()` takes an array literal of header options here
```, and ``` `@X` of @nestjs/swagger is supported on controllers, route handlers, DTOs
and classes created with `new` only ``` (on a provider's method). The CLI plugin is
accepted with the swc builder, which only writes `metadata.ts` from it.

Under `@nestjs/swagger` 12.1.2 ([releases before a fix](#releases-before-a-fix)),
`getSchemaPath()` and `refs()` arguments that may make it throw when the class is
defined are refused; from `crates/nest-ultrafast-cli/tests/floors.rs` (the `help` line
left out):

```
error[NU0010]: `getSchemaPath()` of @nestjs/swagger 12.1.2, before 12.1.3, may throw a TypeError when the class is defined, as it reads `.name` of the options of the class's first `@ApiSchema()`, which are not known here to be an object, while 12.1.3 and later read `undefined` and go on: pass a class whose first `@ApiSchema()` takes an object literal (or a class without one, or a string), or update @nestjs/swagger to 12.1.3 or later
  --> src/cats.controller.ts:33:50
error[NU0010]: `refs()` of @nestjs/swagger 12.1.2, before 12.1.3, may throw a TypeError when the class is defined, as it reads `.name` of each model, which is not known here to be a class, while 12.1.3 and later read `undefined` and go on: pass classes by their names, or update @nestjs/swagger to 12.1.3 or later
  --> src/cats.controller.ts:39:47
```

**Since 0.5.0 (M11), more argument shapes that only read literal values are
accepted**, each as Node evaluates it when the class is defined (`valueOf()` in
`frontend/lib/packages/values.mjs` follows the value and checks that every module-level
binding on the way is initialized then): a property read through an object literal's
shorthand (`EXAMPLES = { INDUSTRY }`, then `EXAMPLES.INDUSTRY.CODE`, also through imports
and `export *` barrels) or through spreads of object literals (`{ ...CORE, ...EXTRA }`,
the last entry wins); an element of an array literal at a literal index (`RATES[0].code`,
with no spread or hole at or before it); an initializer that is itself an accepted name
(`ENUMS = { F: ns.FallbackEnum }`); `source` and `flags` of a regular expression literal
`const`; `+` of strings, numbers and booleans (`'Lead days. ' + HELP + 30`), each operand
checked the same way and typed as one of those (or `null`/`undefined`); and spreads of
array literal `const`s (`enum: [...ROLES, 'x']`, `@ApiProduces(...MIME_TYPES)`). The
spreads rest on two assumptions the build does not prove: that the built-in array
iterator is not replaced (no application of the real-app corpus assigns
`Array.prototype[Symbol.iterator]`), and that such a `const` array is not changed after
it is defined, which the property reads of object literal `const`s already assume. A
property counts only where TypeScript's declaration of it is an object literal entry, so
a declared type (`CONFIG: { docs?: string }`) stays rejected. The fixture
`crates/nest-ultrafast-cli/tests/fixtures/swagger-values` accepts each form in
`values.dto.ts`, `values.controller.ts` and `constants.ts` and locates ten neighbours in
`rejected.dto.ts`; four of them (at `6ddc6c5`; the `help` line, the same on all ten, left
out):

```
error[NU0010]: `@ApiProperty()`: `OPTIONS` is not a string, number or boolean: `+` takes only those here (it converts other values by calling their methods, or throws)
  --> src/rejected.dto.ts:20:45
error[NU0010]: `@ApiProperty()`: `...ROLE_SET` iterates a value that is not known to be an array when this decorator runs: nest-ultrafast spreads array literal `const`s here
  --> src/rejected.dto.ts:23:25
error[NU0010]: `@ApiProperty()`: `REGEX.UK_POSTCODE.global`: nest-ultrafast reads only `source` and `flags` of a regular expression here
  --> src/rejected.dto.ts:32:27
error[NU0010]: `@ApiProperty()`: `EXAMPLES.DOM.RATES[1]` could be `null` or `undefined` when this decorator runs: nest-ultrafast reads properties of enums, classes, namespace imports and object literal `const`s here
  --> src/rejected.dto.ts:35:27
```

The other six: the spread of a string `const` (`[...NAME]`) and `+` of a `bigint`
(`'Big: ' + BIG`, which throws in Node) with the first two messages, and the
`could be null or undefined` message for an index after a spread (`AFTER_SPREAD[1]`), at
a hole (`HOLES[0]!`), a property of a spread call result (`DYNAMIC.k`, from
`{ ...dynamicBase() }`) and a shorthand of a `let` (`HOLDER.current`). Node throws
`TypeError: Cannot read properties of undefined (reading 'code')` when it defines the
class with `RATES[1].code`, so that rejection is needed, not only cautious.

**Nest itself.** (An application on Fastify: [its own ranges](#applications-on-fastify).)
Nest core is checked the same way, where the application calls
`NestFactory.create()`: `@nestjs/core` (where `NestFactory` is declared),
`@nestjs/common` and `@nestjs/platform-express` (as Nest loads them from it) must be
`>=12.0.0 <13.0.0` (since M18; `>=12.5.0` from M16, `>=12.6.2` before), Express (from the
adapter) `>=5.2.1 <6.0.0` (since M18; `>=5.3.0` before: `@nestjs/platform-express` pins
5.2.1 below 12.2.0), and rxjs (from `@nestjs/core`) `>=7.8.2 <8.0.0`. Where the
application uses `ValidationPipe`, the class-validator and class-transformer that
`@nestjs/common` loads must be `>=0.15.1 <0.16.0` and `>=0.5.1 <0.6.0`, reported at the
`new ValidationPipe()`; `ClassSerializerInterceptor` checks class-transformer alike.
`FileTypeValidator` without `skipMagicNumbersValidation: true` (M16b) needs the file-type
that `@nestjs/common` loads at exactly 22.3.0 (every supported `@nestjs/common` pins it,
and each of its minors detects more: [why](architecture.md#version-policy)), with strtok3
`>=10.8.0 <11.0.0`, token-types `>=6.2.0 <7.0.0`, @borewit/text-codec `>=0.2.3 <0.3.0`,
@tokenizer/inflate `>=0.6.1 <0.7.0` and uint8array-extras `>=1.6.0 <2.0.0` as it loads
them, reported at the `new FileTypeValidator()` or `addFileTypeValidator`; a missing
file-type is reported there too (Nest would log a warning and detect nothing).
Express's own dependencies are left to the [drift workflow](difftest.md#ci)
([why](architecture.md#version-policy)). From the tests in
`crates/nest-ultrafast-cli/tests/build.rs` (scratch apps with one `package.json` changed;
the texts as the frontend of `5a21bc4` writes them):

```
error[NU0010]: @nestjs/core 13.0.0 is installed; nest-ultrafast supports >=12.0.0 <13.0.0
  --> src/main.ts:5:21
   = help: nest-ultrafast supports NestJS (@nestjs/common, @nestjs/core, @nestjs/platform-express) >=12.0.0 <13.0.0 on express >=5.2.1 <6.0.0 and rxjs >=7.8.2 <8.0.0, class-validator >=0.15.1 <0.16.0 and class-transformer >=0.5.1 <0.6.0: the versions it was difftested against, up to the next major (0.x: the next minor)
error[NU0010]: @nestjs/core runs express 6.0.0, which nest-ultrafast does not reproduce: it supports express >=5.2.1 <6.0.0
  --> src/main.ts:5:21
error[NU0010]: @nestjs/common runs class-validator 0.14.1, which nest-ultrafast does not reproduce: it supports class-validator >=0.15.1 <0.16.0
  --> src/main.ts:7:22
```

(each the only error of its app; the `help` line is the same on all three). A prerelease
such as `13.0.0-beta.1` or `12.7.0-rc.1` is reported like `13.0.0`, and so is 11.x
(`11.2.14`); express 5.2.0 like 6.0.0.

An application on Nest 12.0 to 12.4 whose lockfile is old can pass this check and still
stop at what Express runs where the bootstrap uses it (M15): body-parser `>=2.4.0 <3.0.0`
and qs `>=6.17.2 <7.0.0` are ranged from the releases the tested Express installs, so a
body-parser 2.3.0 or a qs 6.16.1 that an old lockfile keeps is a located `NU0006`
(`express runs body-parser 2.3.0, which nest-ultrafast does not reproduce: it supports
body-parser >=2.4.0 <3.0.0`); `npm update` of those packages resolves it. The real-app
corpus has four apps whose lockfile keeps such a release (currencyinfo body-parser 2.3.0;
orderrestro and swetrix qs 6.16.1, idenplane qs 6.17.1; measured at `3f9733b`).

<a id="releases-before-a-fix"></a>**Releases before a fix (M16, M18).** The floors are
`@nestjs/core`, `@nestjs/common` and `@nestjs/platform-express` 12.0.0 (since M18; from M16
12.5.0, the releases e-invoice-eu installs) and `@nestjs/swagger` 12.1.2. The runtime
reproduces the newest behaviour of each range. A later release inside it that changed what
an application of the subset does is listed in `frontend/lib/versions.mjs`: in
`MODELLED_IN` where the runtime answers as the installed release does (one switch of the
`releases` record each, [architecture.md](architecture.md#version-policy)), or in
`FIXED_IN` where, under an older installed release, each form that answers differently is a
located diagnostic naming both versions (the forms around it are accepted). Found by
diffing each package's `dist` release by release between the floor and 12.6.2 (swagger:
12.1.3) and probing every behavioural change against real Nest on Node 26.15.0: M16's rows
at 12.5.0, 12.6.0 and 12.6.3; M18's at the releases on both sides of each fix (one probe
app at 14 releases from 12.0.1 to 12.5.0, the repository's difftest at 12.0.0's JavaScript,
and probe apps per switch at the releases around each fix, 12.0.1, 12.0.2, 12.1.0 to
12.1.3 and 12.2.0, and at the lockfile's 12.6.3, in both modes). `@nestjs/core` and `@nestjs/platform-express` 12.0.0 declare `@nestjs/*` ^11
peers and do not install without `--legacy-peer-deps`; their JavaScript is 12.0.1's, which
the probes and the `floor` job install instead:

| Fixed in | What differs before it | Reachable? | Here |
| --- | --- | --- | --- |
| `@nestjs/core` 12.6.1 | an `exclude` path of `app.setGlobalPrefix()` that ends with `/` (or is empty) is matched as written, so `'health/'` excludes no route | yes (`difftest/apps/bootstrap`'s `'Mixed/Case/'`: 2 cases differ at 12.5.0 and 12.6.0) | NU0006 at the entry (above) |
| `@nestjs/swagger` 12.1.3 | `getSchemaPath(X)` throws a TypeError when the class is defined if X's first-written `@ApiSchema()` has no options; `refs(x)` if `x` is null or undefined | yes, in decorator arguments | NU0010 at the argument (below); calls of classes whose `@ApiSchema()` takes an object literal, of classes without one, of strings, and `refs()` of classes are accepted |
| `@nestjs/platform-express` 12.6.1 | multer's body may hold `__proto__` (an own key of the null-prototype body) and `constructor[prototype]`; a `NaN` `parts`, `fieldNestingDepth` or `fieldArrayIndexLimit` limit is passed to multer (which refuses it when the interceptor is created) | yes | modelled: the installed release decides (`crates/nest-ultrafast-runtime/tests/multer.rs` against 12.5.0) |
| `@nestjs/platform-express` 12.7.0 | `fieldNestingDepth` defaults to 32 (5 from 12.7.0); a file name with a NUL character is accepted (`Invalid file name` from 12.7.0); a route's `NaN` limit replaces the module's | yes | modelled, as above |
| `@nestjs/common` 12.7.0 | `ParseFilePipe` gives files grouped by field to each validator as one file; an empty `fileType` matches every type | yes | modelled, as above |
| `@nestjs/platform-express` 12.7.0 | `app.useStaticAssets()`, and the swagger-ui-dist mount `SwaggerModule.setup()` makes with it, serves a path that is not in plain form; from 12.7.0 `serveFiles()` passes it on to the next handler (Nest's 404 unless another one answers): a backslash, an empty, `.` or `..` segment, or a `%XX` escape of `/`, `\`, an ASCII letter or digit, `-`, `.`, `_` or `~` (`isCanonicalFilePath`; the query string does not count; a `#` fragment does, which the binary never sees: a [known difference](#known-differences)). `ServeStaticModule` mounts `express.static` itself and is not affected | yes (`/static/h%65llo.txt`, `/static//hello.txt`, `/docs/swagger%2Dui.css`: the file at 12.5.0 to 12.6.3, a 404 from 12.7.0) | modelled: the build reads the release `@nestjs/core` loads (`frontend/lib/versions.mjs` `MODELLED_IN.serveFiles`, LIR `Bootstrap.serveFiles`), the runtime's static layer checks the path as `serveFiles()` does (`crates/nest-ultrafast-runtime/src/packages/serve_static/mod.rs` `is_plain_file_path`); 15 cases in `express-settings` and 13 in `swagger-setup` |
| `@nestjs/common` 12.6.0 | `@Res()` of an overriding method inherits the `passthrough` of the method it overrides (real Nest 12.5.0 sends the return value, 12.6.0 leaves the response to the handler) | no: a parameter decorator on a method that is not a route handler is NU0001, a decorated method of a base class NU0007 | nothing to refuse |
| `@nestjs/core` 12.6.0 | the response object a custom parameter decorator returns goes through its pipes (`ParseIntPipe` answers 400 at 12.5.0) | no: a decorator made with `createParamDecorator` reads only `getRequest()` and `request.res` is NU0004 | nothing to refuse |
| `@nestjs/common` 12.6.0 | `normalizePath()` of a path starting with `{/` made the group required | no: only `RouterModule` calls it (unsupported), and controller/route paths starting with `{/` route alike at 12.5.0 (and optional groups are NU0002) | nothing to refuse |
| `@nestjs/schedule` 12.0.2 (M17) | a cron job's `initialDelay` timer starts the job even when another job has replaced it under its name since | yes | NU0010 at `initialDelay` (`FIXED_IN.scheduleInitialDelay`) |
| `@nestjs/schedule` 12.0.3 (M17) | `beforeApplicationShutdown` does not wait for a running `waitForCompletion` tick (the process exits without it); a job named `__proto__` | yes (`difftest/apps/schedule-shutdown`) | NU0010 at the option and the name (`FIXED_IN.scheduleWaitForCompletion`); `schedule-jobs` and `schedule-shutdown` are refused at 12.0.0 |
| `@nestjs/schedule` 12.0.4 (M17) | a class that is also provided through `useExisting` registers its jobs twice (an unnamed job runs twice, a named one fails the start with "already exists") | yes | NU0010 at the alias (`FIXED_IN.scheduleAliasedJobs`) |
| `cron` 4.4.1 (M17b) | a job scheduled after a repeated (fall-back) hour also runs in it: New York `0 0 2 * * *` from 2026-10-31T06:00Z is `01:00-05:00` before, `02:00-05:00` from 4.4.1 (128 of 350,400 generated cases differ from 4.4.0) | yes (an application's own cron, or an override under `@nestjs/schedule`) | reproduced per job (`MODELLED_IN.cronRepeatedHour`, the runtime's `CronRelease.repeated_hour_fix`) |
| `cron` 4.4.2 (M17b) | daily jobs fire twice at a southern spring-forward jump: Sydney `0 30 2 * * *` from 2026-10-02T18:00Z is `03:30+11:00` before, `03:00+11:00` in 4.4.2 (32 of the cases differ from 4.4.1) | yes (bookorbit overrides `@nestjs/schedule`'s cron to 4.4.2) | reproduced per job (`MODELLED_IN.cronSouthernJump`, `CronRelease.southern_jump_fix`); `difftest/apps/schedule-cron-442` |
| `@nestjs/throttler` 6.7.0 (M17) | the default tracker is `req.ip` as it is; from 6.7.0 `normalizeIp()` (IPv4-mapped IPv6 as IPv4, other IPv6 masked to `ipv6SubnetPrefix`, /64 by default), and from 6.8.0 NAT64 `64:ff9b::/96` as IPv4 | yes | modelled: the installed release decides (`MODELLED_IN.throttlerTracker`; `throttler` has IPv6, mapped, NAT64 and zone cases) |
| `@nestjs/throttler` 6.7.1 (M17) | `limit`, `ttl` and `blockDuration` are used as they are, with `\|\|` fallbacks (a `0` falls back to the module's value); from 6.7.1 `toNumber()` and `??`. Also: an empty throttler list logs a warning | yes | NU0010 for a value that is not a positive number (`FIXED_IN.throttlerNumbers`); an empty list is refused at every release |
| `@nestjs/throttler` 6.8.0 (M17) | an expired block is lifted after the hit is recorded (before it from 6.8.0: differs for `limit: 0` only); `skipIf` is not awaited; an `ignoreUserAgents` expression's `lastIndex` is not reset | `limit: 0` only from 6.7.1 on | modelled (`MODELLED_IN.throttlerBlockOrder`); `skipIf` and `ignoreUserAgents` are refused at every release |
| `@nestjs/platform-express` 12.0.2 (R1, M18) | Nest's 404 handler is mounted at the global prefix as written, and `app.use('api', ...)` never matches: under a prefix without a leading slash (`'api'`, `'api/v1/'`) every unmatched request gets Express's HTML page (`Cannot GET /api/nope`), not Nest's JSON 404; `'/api'` works | yes (11 difftest apps use such prefixes) | modelled (`MODELLED_IN.prefixNotFound`; LIR `GlobalPrefix.written` keeps the prefix as written, since the lowering normalizes it) |
| `@nestjs/core` and `@nestjs/platform-express` 12.1.3 (R2, M18) | an excluded path that no route matches (`DELETE /health` when only `GET` exists, `GET /health/x`) gets Express's HTML 404: from 12.1.3 core hands the excluded paths to the adapter, which mounts the 404 handler on each, so both packages must have the fix | yes (`bootstrap`) | modelled (`excludedNotFound`, true only when both are 12.1.3 or later) |
| `@nestjs/common` 12.0.2 (R3, M18) | the 21 built-in subclasses of `HttpException` leave the `errorCode` option out of the body (`{"message":"gone","error":"Not Found","statusCode":404}`); `HttpException` itself keeps it | yes (`exceptions`' `/codes/*`) | modelled (`builtinErrorCode`) |
| `@nestjs/core` 12.0.2 (M18) | the exception filter adds no `errorCode` to the body of an `HttpException` whose response is not an object (`new HttpException('plain', 409, { errorCode })` answers `{"statusCode":409,"message":"plain"}`) | yes (`exceptions`) | modelled (`filterErrorCode`, keyed on core apart from common's switch, since overrides can mix the two) |
| `@nestjs/common` 12.0.2 and 12.0.3 (R4, M18) | `ParseUUIDPipe`'s default `'all'` accepts any 8-4-4-4-12 hexadecimal string (from 12.0.3 a v1 to v8 UUID with the RFC variant, or the nil or max UUID), and `version: '3'` any variant (the variant `[89AB]` from 12.0.2) | yes (`params`' `/uuid/*`, `params-custom`'s `/items/any`) | modelled (`uuidAll`, `uuidV3Variant`) |
| `@nestjs/common` 12.1.2 (M18) | `ParseUUIDPipe` `version` 1, 2, 6 and 8 have no pattern, so every value fails with `Validation failed (uuid v 1 is expected)`, and `'all'` reads `uuid v all is expected` | only through a cast: the older `.d.ts` types `version` as `'3'`, `'4'`, `'5'` or `'7'`, so `nest build` fails there too | NU0010 at `version` (`FIXED_IN.uuidVersions`); the numeric 3, 4, 5 and 7 answer alike and are accepted |
| `@nestjs/common` 12.1.1 (R5, M18) | `fatal` is written to stdout like `log`, with no stack read | yes | modelled (`consoleLogger1211`); the binary keeps writing every logger line on stderr ([known difference](#known-differences)), and `difftest/startup.mjs` and `logs.mjs` count FATAL as a stdout level below 12.1.1 |
| `@nestjs/common` 12.1.1 (R6, M18) | `NEST_LOG_LEVEL` is not read: every level is on unless the code sets levels, and an invalid value gives no warning | yes | modelled (`consoleLogger1211`) |
| `@nestjs/common` 12.1.1 (R7, M18) | a `Logger` keeps the levels its own `ConsoleLogger` got at its first call; levels set later (`app.useLogger(levels)`, the `logger` option) do not reach it, so a `new Logger(ctx)` used before can print what the levels leave out | yes | modelled per context and `timestamp` option (`consoleLogger1211`); where the application sets levels, a `Logger` the runtime cannot tell apart from another one is NU0010 (`FIXED_IN.loggerInstances`): a second `new Logger()` with the same context and option, a field of a class two modules provide, a module's `providers: [Logger]`, one made anew on each call |
| `@nestjs/common` 12.2.0 (R8, M18) | `ConsoleLogger` tells a stack from a context in `error(message, x)` otherwise: no case for one argument, a second argument is a stack only when it matches `/^(.)+\n\s+at .+:\d+:\d+/`, and `undefined` there is a second message | yes (`caught-errors`) | modelled (`loggerArgs`); an `e.stack` that Nest prints as the context or a message, with V8's frames (`Logger.error('static', e.stack)` of a two-line error), or whose reading depends on V8's first frame (a one-line `TypeError` a built-in threw) answers a 500 and logs why, at run time (below); the `floor` job leaves `caught-errors` out by name |
| `@nestjs/common` 12.2.0 (R9, M18) | `ValidationPipe`'s `stripProtoKeys` keeps an own `constructor` key whose value is falsy (`0`, `null`, `false`, `""`), at any depth, so a body without `transform` echoes it (class-transformer never copies the key, so `transform` and `whitelist` answer alike) | yes (`pipeline`) | modelled (`stripFalsyConstructor`) |
| `@nestjs/common` 12.2.0 (M18) | a JSON array or primitive given to a DTO whose rules all pass (only `@IsOptional()`) gets through; from 12.2.0 it is a 400 `Validation failed (object is expected)` | yes | modelled with R9's switch: the same release brought both |
| express 5.3.0, pinned by `@nestjs/platform-express` 12.2.0 and later (R10, M18) | `res.redirect()`'s body is `<p>Found. Redirecting to ...</p>` (5.3.0: an HTML document); `res.send(string)` sets the charset through content-type 1.0.5, which sorts the parameters (`text/csv; charset=utf-8; header=present`) and throws for types 2.x takes (a 500 with Nest's `ExceptionsHandler` line `TypeError: invalid parameter format`); `res.send(null)` with a type goes through that step; Content-Length is set beside a `Transfer-Encoding` | yes (`req-res`, `middleware`) | modelled (`express53`, read from the express `@nestjs/platform-express` loads, since overrides can mix them); content-type 1.0.5 ported (`content_type_105.rs`, compared with it in Node on 11,083 headers and 2,003 objects) |
| `@nestjs/core` 12.4.1 (R11, M18) | a provider's hierarchy level counts only its constructor dependencies, so one with only `@Inject()` properties runs `onModuleInit` and the other hooks before its dependency | yes (`providers`' `/hooks/order`) | modelled (`propertyHierarchy`) |
| `@nestjs/core` 12.1.3 (R12, M18) | with `bufferLogs: true`, a start that fails in `init()` (a hook throws, a bad or taken port) does not flush the buffered lines | yes | modelled (`flushOnInitFailure`) |
| `@nestjs/core` 12.1.1 (R13, M18) | `init()` does not flush the buffered lines, the server's `listen()` callback does: an application logger that throws while they are replayed is an uncaught exception (status 1, the `.catch()` handler not run) instead of a rejected `listen()` | yes | modelled (`listenFlush`; probed at 12.0.2, 12.1.0, 12.1.1, 12.1.2 and 12.1.3); the binary writes ``nest-ultrafast: the application's logger threw ... in the server's `listen()` callback: an uncaught exception`` where Node prints the error with its stack |
| `@nestjs/platform-express` 12.1.2 (M18) | `ExpressAdapter.reply()` keeps a `Content-Type` set before it only when it starts with `application/json` as written; any other (`Application/JSON`, `application/problem+json`) is replaced by `application/json` with `WARN [ExpressAdapter] Content-Type doesn't match Reply body, ...` | yes (middleware that sets `Content-Type` before a 404, a thrown exception or `next(err)`) | modelled (`jsonContentType`) |
| `@nestjs/platform-express` 12.2.0 (M18) | that check skips an object body without a `statusCode` of its own under a status of 400 or more (`new HttpException({ ... }, 404)`) | yes | modelled (`objectBodyWarning`); 12.3.0's change of the same function (an `Error` body) is unreachable: no reply of the subset sends one |
| `@nestjs/platform-express` 12.5.0 (F1, M18) | multer 2.2.0 to 2.4.0 (2.5.0 from 12.3.0) and Nest's wrapper of it (`multer.utils.js` and the interceptors changed at 12.0.4, 12.1.0, 12.1.1, 12.2.0, 12.3.0, 12.4.2 and 12.5.0) answer uploads with other messages and limits (`Unexpected field - bogus`; a file of exactly `fileSize` bytes is a 413) | yes (`multer`, `sample-29-file-upload`, `einvoice-nest`) | NU0010 at `FileInterceptor()`, `FilesInterceptor()`, `FileFieldsInterceptor()`, `AnyFilesInterceptor()`, `NoFilesInterceptor()`, `MulterModule.register()`/`registerAsync()` and `MulterModule` imported by itself (`FIXED_IN.multerUploads`; decision D1 of M18: no ports of older multer releases); `@UploadedFile()`/`@UploadedFiles()` alone stay accepted (Nest's code for them did not change, and only a refused interceptor fills them) |
| `@nestjs/common` 12.5.0 (F2, M18) | `ParseFilePipe` and its validators run other code (`parse-file.pipe.js` 12.0.2 and 12.5.0, `file-type.validator.js` 12.1.3, 12.2.0 and 12.3.0), and `FileTypeValidator` detects with file-type 22.0.2 to 22.2.0 before 12.3.3 | yes | NU0010 at `ParseFilePipe`/`ParseFilePipeBuilder` (`FIXED_IN.parseFilePipe`; `fileTypeDetection`, 12.3.3, is subsumed) |
| `@nestjs/core` 12.1.3 (S1, M20) | an event stream sends `Expire: 0` (not `Expires`), spreads the headers set before under the names as written, puts a missing id on the event object itself (one object emitted twice keeps its first id), serializes an object's `data` in the stream (a number or boolean `data` throws there and stalls the response), and ends an Observable that completes without an event as an empty response without the event-stream headers | yes (`difftest/apps/sse`, `sse-values`) | modelled (`sseMessageCopy`); the stalled response is refused at run time ([known differences](#known-differences)) |
| `@nestjs/core` 12.2.0 (S2, M20) | the `error` event of an error after the headers carries `err.message` of any `Error` (else the value) and nothing is logged; from 12.2.0 an HttpException's message, else `Internal server error`, with `RouterResponseController`'s `ERROR` line (12.3.0 and 12.5.0 refined which errors count as HTTP errors, for shapes the subset cannot make) | yes | modelled (`sseErrorEvent`); `difftest/logs.mjs` compares the line |
| `@nestjs/common` 12.1.0 (V1, M21) | `StandardSchemaValidationPipe.formatIssueMessages()` prints each path segment with `String(segment)`, so valibot's path items (objects) read `[object Object]` (`[object Object]: Invalid key: ...`); from 12.1.0 an object segment is printed by its `key` | yes (`standard-schema-valibot`) | modelled (`schemaPathKeys`); compared at common 12.0.0 in both modes |
| `@nestjs/common` 12.5.0 (V2, M21) | `StandardSchemaValidationPipe` has no `maxErrorMessagesLength`: every issue's message is in the 400 body (the option given is ignored); from 12.5.0 the messages after the first 1,000,000 characters (or the option's) are left out and `Further validation errors were omitted` ends the list | yes (`standard-schema-zod`, `standard-schema-valibot`) | modelled (`schemaMessagesCut`); compared at common 12.0.0 and 12.4.2 in both modes |
| `@nestjs/common` 12.7.0 (V3, M21) | `StandardSchemaSerializerInterceptor` serializes an array's items with `Promise.all` (every item's schema and `v.transform()` run, the first failing item's error wins) and joins every message of its `Serialization failed: ...` error; from 12.7.0 one item at a time up to the first that fails, the messages cut like the pipe's default | only in what a transform does and in the logged error's text past 1,000,000 characters | modelled (`schemaItemsInTurn`); 12.2.0's key-by-key `@SerializeOptions()` and 12.4.2's streaming bodies need no switch (only `{ schema }` is accepted, and no handler of the subset returns a stream) |
| `@nestjs/platform-express` 12.5.0 (W1, M22) | `@Render()` gives Express the handler's own object, on which `res.render()` leaves `_locals`; from 12.5.0 a copy | only when the application keeps the object (`views`, `GET /kept/json`) | modelled (`renderCopies`); compared at platform-express 12.0.1, 12.4.2, 12.5.0 and 12.7.6 in both modes. An array as the whole data below 12.5.0 is refused at run time. 12.7.0's own callback needs no switch: the headers that make `res.send()` throw are refused |
| `handlebars` 4.7.10 (W2, M22) | `{{value}}` of an object calls any truthy `toHTML` it has (`TypeError: string.toHTML is not a function` for JSON data's); from 4.7.10 only a function | yes (`views-extension`) | modelled (`toHtmlChecked`); a function is refused at run time at every release |
| `hbs` 4.4.0 (W3, M22) | a `settings` in the view's data without a views directory is the `TypeError` of using it; from 4.4.0 an error with hbs's own message | in the logged message | modelled (`viewSettingsChecked`), without the error's `code` ([known differences](#known-differences)) |
| `@nestjs/platform-express` 12.7.0 (C1, M23) | while the application shuts down, responses are as always and connections stay open until the server closes; from 12.7.0 `markShuttingDown()`, which core calls before the first hook in every 12.x, gives every response whose head Express writes from then on `Connection: close`, and its connection ends with it (requests in flight, idle and new connections, HEAD, 204, 304, 404, middleware). Not an event stream, whose own `Connection: keep-alive` stays, nor an answer that was ready while an event stream in front of it still ran, nor Node's own `417` | yes (every application with `enableShutdownHooks()`; `shutdown-answers`) | modelled (`closesOnShutdown`), whichever `@nestjs/core` is installed; compared at 12.6.3, 12.7.0 and 12.7.6 and with core and platform-express mixed. Fastify's adapter does the same from 12.7.0 on, where nothing starts a shutdown: `enableShutdownHooks()` and `app.close()` are refused |
| `@nestjs/common` 12.5.0 (V1, M24) | with `transform: true`, `ValidationPipe` leaves an own `constructor` on a list sent for a parameter typed with a class, `import type` or not; from 12.5.0 it deletes it | only the list's own keys and what `console.log()` prints of it | not reproduced ([known differences](#known-differences)): an array has no other properties here |
| `@nestjs/websockets` 12.5.0 (G1, M24) | the adapter below it answers handshakes, limits messages and closes clients in other ways | yes | NU0010 at the gateway (`FIXED_IN.gateways`) |
| `@nestjs/websockets` and `@nestjs/core` 12.6.0, `@nestjs/websockets` 12.7.2 (G2, M24) | a message takes other numbers of microtasks, so replies to several messages of one packet leave in another order | yes (`ws-pipeline`) | modelled (`plainParameters`, `directInterceptors`, `skipsInterceptors`) |
| `@nestjs/websockets` 12.7.0 (G3, M24) | the filters of an Observable that fails get the message's data; from 12.7.0 `undefined` | in what a filter reads | modelled (`streamsDropData`) |
| `@nestjs/platform-ws` 12.7.0 (G4, M24) | a message that waited in the queue is handled although its client has closed meanwhile | yes (`ws-pipeline`) | modelled (`dropsWaiting`) |
| `ws` 8.23.3 under `@nestjs/platform-ws` before 12.7.0 (G5, M24; each adapter pins an older `ws`, so only an npm override installs the pair) | from that `ws` on, the 426 of a gateway's own port without a `path` has `Connection: Upgrade` and `Upgrade: websocket`; from 12.7.0 the adapter answers itself, without them | yes (`ws-paths`) | modelled (`upgradeOn426`, `cutsOwnPorts`) |

The rest of the 12.5.0 to 12.6.2 changes are microtask scheduling inside Nest's
pipeline or features the subset refuses (versioning, `routeConflictPolicy`,
`StreamableFile`, the other pipes, JSON logger options), and swagger 12.1.3 changed only
the metadata its decorators record (no request reads it). The multer differences of
`@nestjs/platform-express` 12.6.1 and 12.7.0 (rows above) are reproduced for the
installed release rather than refused: each is one check or one constant
(`crates/nest-ultrafast-runtime/tests/multer.rs` compares them with 12.5.0, 12.6.3 and
12.7.2 given as `NEST_ULTRAFAST_MULTER_ORACLE`), and so is `serveFiles()` of 12.7.0: the
committed lockfile installs 12.6.3, the drift job's newest run 12.7.x and its `floor` job
12.0.1, so its cases run on both sides of the change every day.

Two other changes to the shutdown between 12.6.3 and 12.7.6 need no switch. `@nestjs/core`
12.7.0 (in one module) and 12.7.5 (across modules) call the hooks of an instance once that
is provided under several tokens; before, once per token. Such instances are refused at
every release (a factory that returns an injected provider: NU0004; an object with methods as
a value: NU0004 or NU0007), and `useExisting` runs them once at each. `@nestjs/core` 12.7.4 lets
a connection idle for 1 second instead of 5 once the server closes; the binary keeps none
([known differences](#known-differences)).

The rest of the 12.0.0 to 12.5.0 changes (M18) cannot be reached by an application of the
subset, or answer alike, area by area: versioning (`route-path-factory.js` 12.1.3 and
12.5.0, the media-type version 12.1.2 and 12.2.0) is refused; the middleware consumer
(`middleware/*`, changed at seven releases from 12.1.0 to 12.5.0) is refused as NU0007
(`configure(consumer)` checked in four module shapes); exception filters, request scopes,
`forwardRef`, lazy modules and dependency cycles (`injector.js` changed at nine releases)
are refused, and static DI matched at 12.0.1 (`di`, `providers` apart from R11,
`module-scope`, `wiring.mjs` 16/16); `StreamableFile`, the other pipes, the
serializer's streaming bodies, the JSON logger options, host filtering and `RouterModule`
(the only caller of common 12.0.2's `normalizePath`) are refused or unread (`@Sse`'s changes are S1 and S2 above, since M20); `ValidationPipe`'s
other changes concern `exceptionFactory`, nested validation, binary values, sparse arrays
or error lists over 1,000,000 characters; the body parsers' errors (12.3.0 to 12.5.0)
answer alike (`express-settings`' 413 cases); and a second signal during shutdown (core
12.0.2 and 12.1.3) is ignored at every release (two `SIGTERM`s 0 and 2 ms apart at 12.0.1
and 12.1.3: one shutdown line and death by the signal, in Nest and in the binary). Two
stay as they are on purpose: the wiring errors whose text changed in 12.1.0
(`INVALID_PROVIDER_MESSAGE`) and 12.3.0 (`UNDEFINED_MODULE_ENTRY_MESSAGE`) keep the newest
wording, since the application fails to start at every release and only NU0009's text
differs; and common 12.3.3's `stripProtoKeys`, which walks a body with a stack instead of
recursion, differs only for a body nested deeper than V8's stack (about 10⁴ levels), a
[known difference](#known-differences) (decision D3 of M18, the default taken for the owner).

The `floor` job of `.github/workflows/drift.yml` runs the whole difftest in both modes every
day at the floors: `@nestjs/core` 12.0.1, `@nestjs/common` 12.0.0 and
`@nestjs/platform-express` 12.0.1 (12.0.0's JavaScript; decision D2 of M18, so the job installs
without `--legacy-peer-deps`), `express` 5.2.1, `@nestjs/swagger` 12.1.2, `@nestjs/schedule`
12.0.0 and `@nestjs/throttler` 6.6.0. Express is pinned because `scripts/ci/drift.mjs` turns
every range into an npm override: unpinned, the job would install express 5.3.0 under
`@nestjs/platform-express` 12.0.1, a pair npm never installs. An app the check refuses only
for a release before a fix is left out and named (`bootstrap` for its trailing-slash
`exclude` entry, `multer`, `sample-29-file-upload` and `einvoice-nest` for F1 and F2,
`schedule-jobs` and `schedule-shutdown` for `waitForCompletion`), and two apps are left out
by name below a release (`LEFT_OUT`): `params-uuid` below common 12.1.2, whose options the
older types lack (`nest build` fails there too), and `caught-errors` below common 12.2.0,
whose `GET /log/lines` is refused at run time (R8 above), which no check can see. Any other
difference turns the job red. Measured locally at `5a21bc4` in both modes (Node 26.15.0,
Apple M5, macOS 27.2.1; `node scripts/ci/drift.mjs --pin @nestjs/core@12.0.1 --pin
@nestjs/common@12.0.0 --pin @nestjs/platform-express@12.0.1 --pin express@5.2.1 --pin
@nestjs/swagger@12.1.2 --pin @nestjs/schedule@12.0.0 --pin @nestjs/throttler@6.6.0`): the
only failing rows were those of `caught-errors`' `GET /log/lines` in `run.mjs` and
`logs.mjs`, now left out by name (`3f9733b`). The negative controls: the 12.0.1 oracle
against a binary built with every switch on fails 62 of 175 probe cases (R1 to R4, R9 and
U1; with the computed record only the 5 that differ at every release, below), and b3's
five switches forced on fail 11 of 93 startup scenarios (R6, R7, R12, R13); each switch
flipped the wrong way fails its runtime test. The floor of M16, 12.5.0, and its measurement are in
[history/measurements.md](history/measurements.md#nest-core-floor-1250-m16).


Other messages: ``` `serveRoot` must be a plain path such as `'/assets'` here (no
trailing slash or path-to-regexp syntax) ```, ``` `serveStaticOptions.setHeaders` is not
supported yet ```, ``` `transformIndexHtml` is not supported yet ```,
``` `serveStaticOptions.preCompressed` is an option of the Fastify loader, which
nest-ultrafast does not translate ``` (also `decorateReply`), ``` `serveStaticOptions.maxAge`
must be a number of milliseconds here (strings such as '1d' are not supported yet) ```,
``` `serveStaticOptions.index` must be `false`, a string or an array of strings ```
(also `extensions`), ``` `serveStaticOptions.dotfiles` must be 'allow', 'deny' or
'ignore' ```, ``` `x` is not an option of `ServeStaticModule.forRoot()` that
nest-ultrafast supports ```, ``a regular expression is not supported here`` (an
`exclude` RegExp), ``a function is not supported here``, ``` `__dirname` is not defined
in an ES module ```, ``@nestjs/serve-static runs send 2.0.0, which nest-ultrafast does not
reproduce: it supports send >=1.2.1 <2.0.0``, ``@nestjs/serve-static runs mime-db 1.55.0,
which nest-ultrafast does not reproduce: it supports mime-db 1.54.0``. After the frontend, the translator checks what
needs the whole program: ``` `exclude` entry "/api/{" of `ServeStaticModule.forRoot()` is
not a path: ... ``` (path-to-regexp 8's own error) and ``` `useGlobalPrefix` with the
global prefix ":v" is not supported yet: only plain prefixes such as 'api' are ```.

For `@nestjs/cache-manager` and `@nestjs/event-emitter`, the fixture
`crates/nest-ultrafast-cli/tests/fixtures/unsupported-cache-events` gives fourteen, among
them:

```
error[NU0010]: `CacheInterceptor` of @nestjs/cache-manager is supported by class only (`@UseInterceptors(CacheInterceptor)` or `{ provide: APP_INTERCEPTOR, useClass: CacheInterceptor }`): Nest creates it with its dependencies
  --> src/app.module.ts:8:18
error[NU0010]: `@CacheTTL()`: a function is not supported here
  --> src/app.module.ts:11:13
error[NU0010]: `async` is not supported yet: nest-ultrafast calls listeners synchronously, as eventemitter2 does without it
  --> src/app.module.ts:25:19
   = help: nest-ultrafast reads `EventEmitterModule.forRoot()` with the literal option `global`, `emit` and `emitAsync` of an injected `EventEmitter2`, and `@OnEvent(event)` with a string event and the literal options `prependListener`, `priority` and `suppressErrors: true`
error[NU0010]: `listenerCount()` of `EventEmitter2` (@nestjs/event-emitter) is not supported yet
  --> src/app.module.ts:29:24
   = help: nest-ultrafast supports `emit()`, `emitAsync()` of `EventEmitter2`
error[NU0010]: `stores` is not supported yet: nest-ultrafast reproduces the in-memory store of `register()` without stores
  --> src/app.module.ts:35:48
```

Other messages: ``` `CacheModule.registerAsync()` of @nestjs/cache-manager is not
supported yet ```, ``` `x` is not an option of `CacheModule.register()` that
nest-ultrafast supports ``` (`max`, `namespace`, `refreshThreshold`, `nonBlocking`, ...),
``` `ttl` must be a number of milliseconds here ```, ``` `@CacheKey()` takes a string
here (a factory function is not supported yet) ```, ``` `x` is not an option of
`EventEmitterModule.forRoot()` that nest-ultrafast supports ``` (`wildcard`, `delimiter`,
`maxListeners`, `ignoreErrors`, ...), ``` `@OnEvent()` takes a string event name here
(symbols and arrays are not supported yet) ```, ``` `suppressErrors` is supported as
`true` (the default) only ``` (with `false` a listener's error becomes an unhandled
rejection that ends the Node process), ``` `nextTick` / `promisify` / `objectify` is not
supported yet ```, ``` `priority` must be a finite number here ```, ``` injecting
`EventEmitterReadinessWatcher` of @nestjs/event-emitter is not supported yet ```, ``@OnEvent()``
on a class instead of a method, and
``@nestjs/cache-manager runs keyv 6.0.0, which nest-ultrafast does not reproduce: it supports
keyv >=5.6.0 <6.0.0``.

For `@nestjs/observe`, the fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported-observe`
gives eleven, among them:

```
error[NU0010]: `attachTraceIdToLogs` of `createObserveModule()` is not supported yet: nest-ultrafast reproduces its defaults (trace ids from `x-request-id` or a random UUIDv7, attached to every log line of a request)
  --> src/app.module.ts:4:75
error[NU0010]: `defaultTraceIdGenerator()` of @nestjs/observe at the top level of a file is not supported yet
  --> src/app.module.ts:6:19
error[NU0010]: `appKey` is not the placeholder 'YOUR_APP_KEY' of `nest new`: with a real key Observe sends telemetry, which nest-ultrafast does not reproduce
  --> src/app.module.ts:25:15
error[NU0010]: `appSecret` from the environment alone connects Observe once the variable is set (`npx @nestjs/observe link` writes it so): nest-ultrafast does not send telemetry; use `process.env.OBSERVE_APP_SECRET ?? 'YOUR_APP_SECRET'` to run unconnected, as `nest new` does
  --> src/app.module.ts:26:18
error[NU0010]: `endpoint` configures what Observe sends, and nest-ultrafast does not send telemetry: it reproduces Observe unconnected only
  --> src/app.module.ts:28:7
error[NU0010]: injecting `TracerService` of @nestjs/observe is not supported yet
  --> src/app.module.ts:10:40
```

Other messages: ``` `createObserveModule()` of @nestjs/observe is supported only as
`export const { ObserveModule, ObserveInstrument } = createObserveModule();` at the top
level of a file ``` (also for any other use of its result), ``` `createObserveModule()`
of @nestjs/observe is called more than once (first at src/x.ts): one per application is
supported ```, ``only one `ObserveModule.forRoot()` per application is supported``,
``` `ObserveModule.forRootAsync()` of @nestjs/observe is not supported yet ```,
``` `@Objective` of @nestjs/observe is not supported yet ```, ``` `x` is not an option of
`ObserveModule.forRoot()` that nest-ultrafast supports ``` (`debug`, `http`, `rpc`,
`ws`, `jobs`, `skipSpans`, `spanCollapse`, `outgoing`, ...), the "configures what
Observe sends" message for `otlp`, `openTelemetry`, `flushInterval`,
`shutdownFlushTimeout`, `maxTracesPerBatch`, `tracesSampleRate`, `runtimeMetrics`,
`runtimeMetricsInterval`, `forwardLogs`, `redaction` and `serviceVersion`,
``` `appKey` must be given, as `nest new` writes it ```, ``` `serviceId` must be a string
literal here ```, ``` `enabled` must be `true` or `false` here ``` and
``@nestjs/observe 0.3.29 is installed; nest-ultrafast supports >=0.3.30 <0.4.0``. A call
of any supported package's export at the top level of a file (outside functions and
classes) that its module does not read is reported the same way: it would run when the
file loads.

**At startup.** What turns Observe on can also come from the environment, which the
build cannot see. The binary resolves the keys as the agent does (the option's
expression, then `OBSERVE_APP_KEY`/`OBSERVE_APP_SECRET` in place of an empty or
placeholder value), and unless `enabled: false` it stops before it listens, with exit
status 1, when a key is then anything but its placeholder or `OBSERVE_ENDPOINT` is set:

```
nest-ultrafast: the environment configures @nestjs/observe to connect and send telemetry (appKey is taken from OBSERVE_APP_KEY, which is a key), which nest-ultrafast does not reproduce: it runs Observe only unconnected, with appKey and appSecret the placeholders from nest new. Unset it to run this binary, or run the application with Node to use Observe
```

(`OBSERVE_ENDPOINT is set and names a collector`; `..., which is empty` for a key set to
an empty string). The values are never printed.

For `@nestjs/config`, each of these was produced by `nest-ultrafast check` on a copy of
`difftest/apps/config` with one change:

```
error[NU0010]: `expandVariables` is not supported yet: nest-ultrafast reads env files without dotenv-expand
  --> src/app.module.ts:14:7
error[NU0010]: `validate` is not supported yet: nest-ultrafast does not run a validation function of the environment
  --> src/app.module.ts:14:7
error[NU0010]: `parser` is not supported: nest-ultrafast reads env files with dotenv's parser, the package's default
  --> src/app.module.ts:14:7
error[NU0010]: a second `ConfigModule.forRoot()` is supported with the same `envFilePath`, `ignoreEnvFile`, `override` and `skipProcessEnv` as the first: other ones would depend on the order the modules' files load
  --> src/cats/cats.module.ts:7:50
error[NU0010]: `set()` of `ConfigService` (@nestjs/config) is not supported yet
  --> src/app.controller.ts:24:17
   = help: nest-ultrafast supports `get()`, `getOrThrow()` of `ConfigService`
error[NU0010]: injecting `KEY` of @nestjs/config is not supported yet
  --> src/cats/cats.controller.ts:7:63
   = help: nest-ultrafast injects `ConfigService` of @nestjs/config
error[NU0010]: `registerAs()` is supported with a string name here
  --> src/cats/cats.config.ts:3:38
error[NU0010]: `{ a: 1 } as never` (load[2]) is not supported: a configuration factory is a function, or `registerAs(name, function)`, here
  --> src/app.module.ts:15:45
error[NU0010]: `envFilePath`: ``.env.${process.env.NODE_ENV}`` is not a literal
  --> src/app.module.ts:14:21
error[NU0010]: @nestjs/config 12.1.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0
  --> src/app.module.ts:11:5
```

(`validationSchema` and `validationOptions` say ``does not validate the environment``.
A `validate` function that calls a package is reported at that call instead, e.g.
e-invoice-eu's ``` `v.parse()` is code of the package valibot: `validate` of
`ConfigModule.forRoot()` would call it at startup, which is not supported ```. Several
`forRoot()` calls with the same environment options are supported since M16 b4 (each
assigns to `process.env` only what it does not hold yet, so the later ones change
nothing). `class X extends ConfigService` is supported since M16 b4 without a
constructor of its own (``a constructor in a class that extends `ConfigService` is not
supported yet``): Nest injects the shared configuration into the inherited constructor,
`get`/`getOrThrow` may be overridden, `super.get()`/`super.getOrThrow()` are the
package's (its `getOrThrow` calls `this.get()`, the override too); the subclass's own
instance has no cache and reads `process.env` even under `skipProcessEnv`, which
`forRoot()` sets on the package's instance only. Its other members (`set`, `changes$`,
...) may not be declared: ``` `set` of `ConfigService` cannot be replaced here ```.) The code of a
configuration factory is application code: what the subset does not cover is an
`NU0004` in the factory's file (`process.env.DATABASE_NAME?.trim()`: ``optional
chaining is not supported yet``), and a module that injects `ConfigService` without
seeing a `ConfigModule` is Nest's own `NU0009` (``Nest can't resolve dependencies of
the CatsController (?). Please make sure that the argument ConfigService at index [0]
is available in the CatsModule module.``). Other messages: ``` `x` is not an option of
`ConfigModule.forRoot()` that nest-ultrafast supports ```, ``` `isGlobal` must be
`true` or `false` here ``` (each flag), ``` `envFilePath` must be a path or an array of
paths here ```, ``` `load` must be an array literal of configuration factories here ```,
``` `ConfigModule.forFeature()` needs a configuration factory ```, ``` importing `X` of
@nestjs/config by itself is not supported yet ``` and ``@nestjs/config runs dotenv
19.0.0, which nest-ultrafast does not reproduce: it supports dotenv >=18.0.3 <19.0.0``
(es-toolkit likewise, resolved from @nestjs/config itself).

**At startup.** The env files are read when the binary starts, from its working
directory, as `forRoot()` reads them from Node's. What Nest's loading throws ends the
binary before it listens, with exit status 1 as in Node, but as one line on stderr
instead of Nest's `ERROR [ExceptionHandler]` and a stack:

```
nest-ultrafast: Environment variable "BAD" in ".env" contains a NUL character
```

(the package's own message; a file that exists but cannot be read gives ``reading the
env file .env: <the system's error>``).

<a id="file-uploads-multer"></a>
### File uploads (multer)

`@nestjs/platform-express`'s interceptors run multer 2.5.0 with its memory storage over
busboy 1.6.0, ported (`crates/nest-ultrafast-runtime/src/packages/multer`): which
requests are multipart (type-is), busboy's parser (boundaries, header blocks, parameters
and their charsets, RFC 5987 `filename*`, the latin1 default for parameters,
`preservePath`, truncation and every limit), multer's checks (files per field,
`fieldNameSize`, nesting and array-index limits) and its `req.body` (append-field, a
null-prototype object; Nest closes array gaps), the file objects (`fieldname`,
`originalname`, `encoding`, `mimetype`, `buffer`, `size`, in that order), and Nest's
mapping of the errors: 413 `File too large`, 400 for the other limits (`Too many files`,
`Unexpected file field - <field>`, `Field name missing`, ...), 400 `Multipart: Boundary
not found`, `Multipart: Unexpected end of form`, `Multipart: Malformed part header`, 415
`Unsupported content type` (a `multipart/*` type other than `form-data`), and a 500 for a
malformed `Content-Type` parameter. `crates/nest-ultrafast-runtime/tests/multer.rs`
compares busboy's events with busboy in Node on 3,607 generated bodies (malformed ones
included), and whole uploads with multer and Nest's code on 2,400 requests.

Each interceptor call makes a class of its own (Nest's `mixin()`), created in the module
of the controller that uses it with that module's `MULTER_MODULE_OPTIONS`: what
`MulterModule.register(options)` holds (evaluated where the module is defined, like any
value of the application) or `registerAsync()`'s `useFactory` returns, read when the
interceptor is created. Located NU0010s:

- `dest` and `storage` (disk storage writes files; storage engines are application
  code), `fileFilter`, `streamHandler`, `limits` as a function of the request, in an
  interceptor's options or in `register()`'s object. An interceptor's
  `storage: memoryStorage()` of multer is accepted: it is the default;
- an interceptor option that is not a literal (a limit must be a number, or arithmetic
  on numbers, the build can compute), an unknown option or limit, a field name or
  `maxCount` that is not a literal;
- `registerAsync()` with `useClass` or `useExisting`, or without `useFactory`;
- an interceptor made by these functions as a guard or pipe, or given to
  `useGlobalInterceptors()`;
- since M18, below `@nestjs/platform-express` 12.5.0 (the floor of Nest core is 12.0.0),
  each interceptor, `MulterModule.register()`/`registerAsync()` and `MulterModule` imported
  by itself: `` `FileInterceptor()` of @nestjs/platform-express 12.4.2, before 12.5.0,
  answers file uploads with other error messages and limits (Nest's multer interceptors
  changed up to 12.5.0, and it runs multer 2.2.0 to 2.4.0 before 12.3.0), which
  nest-ultrafast does not reproduce: update @nestjs/platform-express to 12.5.0 or later ``,
  and below `@nestjs/common` 12.5.0 `ParseFilePipe` and `ParseFilePipeBuilder`: ``
  `ParseFilePipe` of @nestjs/common 12.4.2, before 12.5.0, validates uploaded files with
  other code (its file pipe and validators changed up to 12.5.0, and it detects types with
  another file-type release before 12.3.3), which nest-ultrafast does not reproduce: update
  @nestjs/common to 12.5.0 or later `` (`crates/nest-ultrafast-cli/tests/floor_refusals.rs`;
  [releases before a fix](#releases-before-a-fix)). `@UploadedFile()` and
  `@UploadedFiles()` by themselves stay accepted.

Options a `registerAsync()` factory returns are read when the interceptor is created: a
`dest`, `storage`, `fileFilter`, a `limits` function, a limit that is no number or that
multer refuses (`Expected limits.x to be a non-negative integer or Infinity`), or an
options value that is no plain object stops the application at startup with
`nest-ultrafast does not support ...` naming it.

### @nestjs/schedule and @nestjs/throttler (M17)

**@nestjs/schedule.** The build reads each `@Cron()`, `@Interval()` and `@Timeout()` with
its arguments folded to constants, and asks the application's own cron (the copy
@nestjs/schedule loads) what Node would: `CronJob.from()` and `sendAt()` with the same
arguments. Whatever makes Node's start fail is refused at the decorator, quoting cron's
message: an invalid expression, zone or UTC offset, both `timeZone` and `utcOffset`, a
date that never comes. Located NU0010s besides those: two jobs of one kind under one name
(Nest's `... with the given name (x) already exists`), two schedule decorators on one
method, an option that is not a constant or not one of cron's, `ScheduleModule.forRoot()`
at the top level of a file or with options that are not literals, and `forRootAsync()`.
Until M17b, importing `cron`, `addCronJob()`, `addInterval()`, `addTimeout()`,
`getInterval()`/`getTimeout()` and a job's `nextDate()`/`nextDates()` were refused too;
what M17b accepts and still refuses is [below](#cron-luxon-and-jobs-made-at-run-time-m17b).
With `difftest/apps/schedule` changed for the purpose (at `8edcd0e`):

```
error[NU0010]: `@Cron("0 0 30 2 *")` fails when Nest mounts the job, which ends its start: CronError: Something went wrong. No execution date was found in the next 8 years. ...
  --> src/jobs.service.ts:28:9
error[NU0010]: `@Cron("* * * * *")` fails when Nest mounts the job, which ends its start: CronError: Invalid timezone.
  --> src/jobs.service.ts:31:9
```

(the `help` of the two `@Cron()` lines, the package's, left out; the `addTimeout()` line this
run also printed is gone since M17b). A zone ICU knows but
the bundled IANA database lacks (`PST`, `SystemV/*`, `+09:00`), or a process zone (`TZ`,
`/etc/localtime`) that is not exactly a bundled name, cannot be checked at build for a job
without `timeZone`: the binary refuses it when it mounts the job, and the start fails
naming the zone ([known differences](#known-differences)). Under a release before a fix
(`FIXED_IN`, [above](#releases-before-a-fix)): `initialDelay` before 12.0.2,
`waitForCompletion` and a job named `__proto__` before 12.0.3, and a class with jobs that
is also provided through `useExisting` before 12.0.4.

**@nestjs/throttler.** The module's options are the application's value, read by the
guard on each request as the package reads them. Located NU0010s: `storage` (a Redis or
an application storage: the binary reproduces the in-memory one only),
`@InjectThrottlerStorage()` and `@InjectThrottlerOptions()`, the options `getTracker`,
`generateKey`, `skipIf` and `ignoreUserAgents` and a function `errorMessage` (override the
guard's method instead, where there is one), `getTracker`/`generateKey` in `@Throttle()`,
`@Throttle()`/`@SkipThrottle()` values that are not constants, `useClass`/`useExisting`,
`forRoot()` without options or with an empty list, `process.env` reads or calls in
`forRoot()` beside `@nestjs/config`; in a class that extends `ThrottlerGuard`, a
constructor, `super.generateKey()` and any other member of the guard (`handleRequest`,
`getRequestResponse`, `setResponseHeader`, `onModuleInit`, `resolveValue`, `toNumber`,
`options`, ...: NU0007), and `new ThrottlerGuard()`. Under 6.6.0 to 6.7.0, a `limit`, `ttl`
or `blockDuration` that is not a positive number (the message names `6.6.0, before
6.7.1`). Function values a `forRootAsync()` factory returns (`skipIf`, a `Resolvable`)
are refused when a request meets them: a 500 with the reason in the log. With
`difftest/apps/throttler` changed for the purpose (at `8edcd0e`; help lines left out):

```
error[NU0010]: `storage` replaces ThrottlerModule's in-memory `ThrottlerStorageService`: nest-ultrafast reproduces the in-memory storage only (a Redis storage keeps its counts in a server it does not reach)
  --> src/app.module.ts:13:61
error[NU0010]: `skipIf` is not supported yet: it is a function the guard calls with the `ExecutionContext`; override `shouldSkip()` in a class that extends `ThrottlerGuard`
  --> src/app.module.ts:13:81
```

### cron, luxon and jobs made at run time (M17b)

Since 0.14.0. An application's own `import { CronJob, CronTime }
from 'cron'` is the package `cron` (`frontend/lib/packages/cron.mjs`), accepted at exactly
4.4.0, 4.4.1 and 4.4.2 (decision D2 of M17b: the three patch releases that differ only around
DST changes, reproduced by two switches; [architecture.md](architecture.md#cron-releases-and-jobs-made-at-run-time-m17b)).
`@nestjs/schedule`'s own cron is checked against the same three. The luxon `DateTime`s cron
returns are the package `luxon` (`luxon.mjs`), read through `@types/luxon`'s declarations, but
luxon is not an application package: its functions are refused. Located refusals, each at
the argument or call, with the exact text:

- another cron release: `` cron 4.3.5 is installed; nest-ultrafast supports 4.4.0, 4.4.1, 4.4.2 ``
  (at the import's first use);
- `` `onComplete` of `new CronJob()` is not supported yet: write `null` or `undefined` there,
  or leave it out `` (also `context` and `errorHandler`, also of `CronJob.from()`: cron would
  call them, and `errorHandler` would replace cron's own error line);
- `` a command as `onTick` of `new CronJob()` (cron spawns it as a child process) is not
  supported ``;
- `` the time of `new CronJob()` must be a cron expression (a string) here: a `Date` or luxon
  `DateTime` (a job that runs once) is not supported yet ``;
- an `onTick` that is not an arrow function written there:
  `` `onTick` of `new CronJob()` must be an arrow function written here ... ``, and the rules
  of functions that run later ([NU0004](#timer-globals-and-functions-that-run-later-m17b));
- `CronJob.from()` with anything but an object literal of `key: value` properties, an
  option cron does not read (`` `x` is not an option of `CronJob.from()` (it reads ...) ``),
  one given twice, or without `cronTime` or `onTick`;
- `` `toFormat()` of `DateTime` (luxon) is not supported yet `` (any method but `toISO()`,
  `toJSDate()`, `toMillis()`, `valueOf()`, `toJSON()` and `toString()`), and `` arguments of
  `toISO()` of `DateTime` (luxon) are not supported yet ``;
- `` a `CronTime` of cron used as a number or a string is not supported `` (cron's
  `toString()`/`toJSON()` of a time is not ported), `` `cronTime` of `CronJob` (cron) is not
  supported yet `` and `` `validateCronExpression()` of `CronTime` (cron) is not supported yet ``;
- luxon's own functions (`DateTime.now()`, `DateTime.fromISO()`, `fromJSDate()`, ...):
  `` `fromJSDate()` of `DateTime` (luxon) is not supported yet ``;
- printing a `DateTime` with `console.*`, also a level down (a property of the value's type,
  an element of its array or tuple type): `` printing a luxon `DateTime` is not supported:
  luxon's `util.inspect` form of it (`DateTime { ts: ..., zone: ..., locale: en-US }`) names
  the default locale of the host (from `LANG` and `LC_ALL`), which nest-ultrafast does not
  reproduce: print `toISO()` instead `` (`` printing a value that holds a luxon `DateTime`
  (its property `at`) is not supported: ... ``), and with Nest's `Logger` (`` printing a luxon
  `DateTime` with Nest's logger is not supported: `ConsoleLogger` prints it with
  `util.inspect`, and luxon's ... ``). Its ISO text is reproduced: `toISO()`, a template,
  `String(dt)`, `JSON.stringify()` and what a route returns.

What only the running process shows answers as cron does: its errors (`You can't specify both
timeZone and utcOffset`, `Invalid timezone.`, `ERROR: You specified an invalid date.`, the
eight-year text with `DateTime.local().toISO()`) are thrown with cron's text; a zone ICU knows
and the bundled database lacks is refused there (`Thrown::unsupported`: a 500 and a log line
in a request); printing a `DateTime` the types do not show (a value typed `any`, or deeper
than a level) is refused there. `SchedulerRegistry.addCronJob()`,
`addInterval()` and `addTimeout()` take the run-time objects (the `Timeout` of
`setInterval()`/`setTimeout()` itself, so `getInterval()` returns the same object), and a
second entry under one name throws Nest's `Cron Job with the given name (a) already exists.
Ignored.` (a 500 with the `ExceptionsHandler` line, as in Nest).

**Decorator arguments from the environment** (M17b): `@Cron()`'s expression and `timeZone`
may be `process.env.NAME ?? 'text'` or `process.env.NAME || 'text'` (also
`process.env['NAME']`), in place or through module-level `const`s, read when the job is
mounted. Exact as long as nothing assigns `process.env` unseen before then: translated code
refuses such an assignment (and since 0.15.0 so does the
code every other file runs when it loads: top-level statements, unread values such as
`Object.assign(process.env, ..)`, static initializers and blocks, the application's
decorators, `extends` expressions, computed names and `enum` members,
[above](#top-level-code-of-files-other-than-the-entry-file); before that a top-level
`process.env.X = ...` outside the entry file, and until `193ec39` such an unread value or
decorator, was silently not run) and the binary's view of it changes only when
`@nestjs/config` loads its files, before any application code. What can still write it
unseen is a package's code (a package's call at load time in a value nothing reads, a
package's decorator), the application's code that JavaScript calls implicitly at load time
(a setter, `toString()`, an iterator) and the forms the best-effort load-time check still takes
as pure: [known differences](#known-differences); since `31fb6a2` the check is default-deny, so `process.env.MODE ??= ..`, a destructured
`Object.assign(process.env, ..)` and an aliased decorator writing it are refused too. Refused
(NU0010, located): next to `@nestjs/config` (`` the expression of `@Cron()` reads
`process.env.NU_EXPR` where the class is defined: whether @nestjs/config has loaded the env
files by then depends on the order Node loads the files in, which is not reproduced yet; read
the variable in a job made at run time ... ``); a binding not initialized when the decorator
runs (`` `X` is not initialized yet when this decorator runs ...: Node throws a
`ReferenceError` there ``, or `` `X` is `undefined` when this decorator runs: its file is still
loading (a circular import) ``); a fallback that is not a constant string (`` the value of
`process.env.NU_Y ?? ...` without the variable must be a constant string here ``); and any
other computed argument, `process.env.X!` included (it may be `undefined`), with the
`is not a literal` message, which now lists the two forms. `name`, `utcOffset`, `@Interval()`
and `@Timeout()` stay constants only. `job.stop()` and `job.fireOnTick()` of cron's `CronJob`
may stand alone as statements (their promises never reject); every other promise left alone
stays refused (fire-and-forget promises are a candidate for M17c).

The gap this left (found in M17b, older than it), dotenv loaded outside the bootstrap and
neither refused nor run, is closed in 0.15.0: every such load is
NU0006 ([env files outside `ConfigModule.forRoot()`](#env-files-outside-configmoduleforroot)),
so the binary's `process.env` takes env files only from `@nestjs/config`.

For a copy of `difftest/apps/schedule-dynamic` with a probe controller added (at `5216f6b`,
help lines left out):

```
error[NU0010]: `onComplete` of `new CronJob()` is not supported yet: write `null` or `undefined` there, or leave it out
  --> src/probe.controller.ts:11:54
error[NU0010]: `toFormat()` of `DateTime` (luxon) is not supported yet
  --> src/probe.controller.ts:17:53
```

## NU0011: no lowering yet

Both backends build from one lowered program (LIR, see
[architecture.md](architecture.md#one-lowering-two-backends)): the engine (engine mode,
`nest-ultrafast build`, the default) runs it, and the native build
(`nest-ultrafast build --native`) prints Rust from it.
What the lowering cannot express fails the build, at the construct, whichever backend
was asked for: a build never leaves code out, and never falls back to the other backend
on its own. The construct still has to pass every other check first, so a program with
other diagnostics reports those.

The lowering covers everything the translator supports: guards, interceptors and pipes
(with `ExecutionContext`, `Reflector`, `request.query`, `next.handle()` and RxJS
`pipe()`), `APP_*` providers, classes created with `new`, and the supported packages.
What is left are constructs LIR has no instruction for, reported at the method: an arrow
function used as a value (``an arrow function used as a value is not supported yet``), a
callback that is not an arrow function, a call of a method that takes an
`ExecutionContext` or a `CallHandler`, and a package module whose middleware the
lowering cannot describe (at the module call). The frontend rejects the first three in
applications already (`NU0004`), and the native build could not compile them before it
read LIR either; every supported package describes its middleware. So no difftest app
reaches `NU0011` today; the translator's tests cover it on hand-written IR:

```
error[NU0011]: an arrow function used as a value is not supported yet
  --> src/cats.controller.ts:15:3
   = help: nest-ultrafast lowers an application once for both backends (the native build and `--engine`), and this has no lowering yet
```

These codes come from the translator (`crates/nest-ultrafast-translate/src/lower.rs`),
not the frontend; the help line still calls engine mode `--engine`, the flag it had
before M7, which is still accepted. Problems with the engine binary itself (missing,
another LIR version, not an engine) are build errors without a code, since they are not
about the application's source; they come after the application's diagnostics, and a
missing engine names `--native` as the alternative:

```
error: cannot find the nest-ultrafast engine at <checkout>/target/release/nest-ultrafast-engine: build it with `cargo build --release -p nest-ultrafast-engine`, or set NEST_ULTRAFAST_ENGINE to an engine binary (or build with `--native`, which compiles the application with cargo instead)
```

A `--native` build without cargo stops with
``cannot run `cargo`: Rust (cargo) is needed only for `--native` builds; install it (https://rustup.rs) or build without `--native` (engine mode needs no Rust)``.

## Reporting a diagnostic: the issue link

Since 0.11.1, a failing `check` or `build` prints, after `error: could not translate ...`,
a `note:` line and up to three links that open
`.github/ISSUE_TEMPLATE/unsupported.yml` ("Unsupported API or construct") with its fields
filled in (`crates/nest-ultrafast-cli/src/report.rs`). The user-facing page with a real
example is the site's [Diagnostics: reporting a diagnostic](https://junjuny0227.github.io/nest-ultrafast/diagnostics.html#reporting-a-diagnostic).

```
error: could not translate /path/to/app (7 errors)
note: report what nest-ultrafast does not support yet in one click: each link opens a prefilled issue form with the diagnostic and its source line (review it before you submit)
  NU0010 src/app.module.ts:10:17: https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml&code=NU0010&location=src%2Fapp.module.ts%3A10%3A17&environment=...&message=...&title=...&snippet=rootPath%3A%20where%2C
  NU0010 src/app.module.ts:11:7: https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml&...
  NU0010 src/app.module.ts:12:18: https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml&...
  4 more distinct diagnostics: add the output of `npx nest-ultrafast check --json` to the issue
```

GitHub fills an issue form's fields from query parameters named after the field ids, so
the form's ids and `report.rs`'s keys are one contract: `code`, `location`, `message`,
`package`, `snippet`, `environment` (plus the issue's `title`; the form's optional
`check-json` field is left for the user).

- **Which codes.** All but `NU0000` and `NU0009`. A TypeScript error is reported by `tsc`
  and so by `nest build` too, and an `NU0009` is the exception real Nest stops with at
  startup, word for word (`difftest/wiring.mjs`): both are the application's to fix.
  `NU0008` keeps its link: the project is read the way `nest build` reads it, so a project
  `nest build` builds that stops here is a gap (all three corpus apps that stopped at it
  were). The form's text tells a user whose own `tsc` passes to file an `NU0000` by hand.
- **How many.** One link per distinct `(code, message)`, the first three in printed order,
  then one line counting the rest. In `corpus/real/results.json` (41 apps checked as they
  are) an app has a median of 28 diagnostics and up to 2,135, and still a median of 16
  and up to 433 distinct reportable `(code, message)` pairs; a link is about 600 to 8,000
  bytes, so a link each would bury the diagnostics. The same message at forty call sites
  is one gap, which is why links go per distinct message; `check --json` has them all.
- **Fields.** The code, `file:line:column` and the message come from the diagnostic. The
  package is filled in only when the message names one (`<pkg> <version> is installed`,
  `<pkg> runs <dep> <version>`, `the package <pkg>`, else the first scoped name such as
  `@nestjs/serve-static`), with the version the message states or else the one in the
  nearest `node_modules/<pkg>/package.json` above the application; never guessed from the
  location. The snippet is the located line of the application's file, trimmed, counted
  with TypeScript's line breaks (`\n`, `\r\n`, `\r`, U+2028, U+2029), so it is the line
  the location means. The environment is the CLI's version, the resolved `@nestjs/core`,
  `node --version` (run only when a link is printed) and the OS and architecture; what
  is unknown is left blank.
- **Length.** Every value is percent-encoded (everything but `A-Za-z0-9-._~`). A link is
  at most 8,000 bytes, under the roughly 8 KB GitHub accepts: the identifying fields go
  whole, the title is cut to 100 characters, and the snippet takes what is left, cut with
  `…` at a character boundary.
- **Output contracts.** The note comes after the summary line, so the diagnostics and
  that line are unchanged: `corpus/run.mjs` reads `error[NU....]` heads and the summary,
  `difftest/wiring.mjs` reads an `NU0009`'s help until the next `error` line, and
  `check --json` (the real-app corpus's input) has no links and the same shape.
  `crates/nest-ultrafast-cli/tests/check.rs` (`issue_links`) decodes a link of a fixture
  with CRLF line ends and a U+2028 and checks every field.

## Machine-readable output: `check --json`

Since 0.3.0, `nest-ultrafast check --json` prints
the outcome as one JSON document on stdout instead of text on stderr. The exit status is
the same as without `--json`, and nothing is written to stderr. Keys are sorted. Three
shapes:

- `"status": "supported"` (exit 0) with `modules`, `controllers`, `providers`, `routes`
  and `packages` (the supported packages the application uses);
- `"status": "unsupported"` (exit 1) with `stage`, the part that reported the problems
  (`frontend`, `wiring` for `NU0009`, or `lowering` for `NU0011`), and `diagnostics`,
  every one of them, each with `code`, `message`, `file`, `line`, `column` and, when the
  diagnostic has help text, `help`;
- `"status": "error"` (exit 2) with `error`, the message the text output prints after
  `error:`.

Real output of this checkout's CLI (`./target/debug/nest-ultrafast` at `4582fe2`, M15,
macOS arm64, 2026-12-17); the unsupported one is a single line with all 9 diagnostics of the test
fixture, shortened here to two and with its help text cut:

```
$ nest-ultrafast check --json --app difftest/apps/bootstrap
{"status":"supported","modules":3,"controllers":8,"providers":3,"routes":26,"packages":[]}
$ nest-ultrafast check --json --app difftest/apps/nest-new
{"status":"supported","modules":2,"controllers":1,"providers":1,"routes":1,"packages":["@nestjs/observe"]}
$ nest-ultrafast check --json --app crates/nest-ultrafast-cli/tests/fixtures/unsupported
{"status":"unsupported","stage":"frontend","diagnostics":[{"code":"NU0006","message":"`app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet","file":"src/main.ts","line":6,"column":3,"help":"the application `NestFactory.create()` returns is a value: ..."},{"code":"NU0004","message":"`this.cats` is an injected provider: only its methods can be called (`this.cats.method()`)","file":"src/cats.controller.ts","line":10,"column":12,"help":"..."}, ...]}
$ nest-ultrafast check --json --app /nonexistent-dir
{"status":"error","error":"no application at /nonexistent-dir: No such file or directory (os error 2)"}
```

The [real-app corpus](../corpus/real/README.md) runs `check --json` on every app and
records each diagnostic with its stage. The test
`crates/nest-ultrafast-cli/tests/check.rs` (`json_output_has_the_outcome_the_text_has`)
checks that the JSON carries what the text prints: the counts, every diagnostic in its
order, and the stage.

## Installation, `check` and `--target` errors

These are about the installation or the command line, not the application, so they have
no code either. Each is one `error:` line (the launcher's start with `nest-ultrafast:`),
and nothing is written.

**Exit statuses.** `build` exits 1 on any error, diagnostics included. `check` exits 0
when the application is supported, 1 when it has diagnostics (printed exactly as `build`
prints them) and 2 when it cannot look at the application (no directory at `--app`, no
Node.js, no frontend). A usage error (an unknown flag, a `--target` value that is not a
platform, `--target` with `--native`) exits 2 with clap's message, which lists the six
platforms for `--target`. The npm launcher exits 2 when it cannot start the CLI.

**The npm launcher** (`npx nest-ultrafast`, `npm/nest-ultrafast/lib/platform.mjs`):

- On Windows: `Windows is not supported yet: the runtime does not handle shutdown signals
  there, so enableShutdownHooks() would silently never run the application's hooks. Use
  WSL2 (the linux packages) or Docker; native Windows is planned.`
- A platform without a package: `nest-ultrafast has no binaries for <os>-<cpu>; it ships
  for darwin-arm64, darwin-x64, linux-x64-gnu, linux-arm64-gnu, linux-x64-musl,
  linux-arm64-musl. Build it from a checkout of https://github.com/junjuny0227/nest-ultrafast instead.`
- A Linux whose C library it cannot tell: `cannot tell whether this Linux uses glibc or
  musl (neither /usr/bin/ldd nor Node's report says), so nest-ultrafast cannot pick its binaries.`
- The platform package missing (`npm install --omit=optional`, or a `node_modules` from
  another machine): `the binaries for this machine are in @nest-ultrafast/<platform>,
  which is not installed. npm installs it with nest-ultrafast, as the optional dependency
  that matches this os, cpu and libc: install again without --omit=optional (or
  --no-optional), and do not reuse a node_modules copied from another platform.`

**An installed CLI** (`crates/nest-ultrafast-cli/src/paths.rs`):

- The main package not found from the platform package: ``cannot find the
  `nest-ultrafast` package from <dir>: @nest-ultrafast/<platform> holds only the
  binaries, the TypeScript frontend is in `nest-ultrafast`; install it with `npm i -D
  nest-ultrafast@<version>`, or set NEST_ULTRAFAST_FRONTEND``.
- The two packages at different versions: ``the `nest-ultrafast` package at <dir> is
  version <a>, but @nest-ultrafast/<platform> is <b>; they are released together: install
  `nest-ultrafast` again``.
- `--native`: `` `--native` compiles the application against the Rust sources of the
  runtime crate, which the npm package does not ship: build without `--native` (no Rust
  needed), or from a checkout of https://github.com/junjuny0227/nest-ultrafast (`cargo
  run --release -p nest-ultrafast-cli -- build --native --app <dir>`), or set
  NEST_ULTRAFAST_RUNTIME to that checkout's crates/nest-ultrafast-runtime``. It comes after
  the application's own diagnostics.
- A CLI binary copied out of both its package and its checkout: ``cannot find <part>:
  this nest-ultrafast (<path>) is neither in an installed @nest-ultrafast/<platform>
  package nor in the checkout it was built from; install it with `npm i -D
  nest-ultrafast`, or set NEST_ULTRAFAST_<PART>``.
- A `NEST_ULTRAFAST_FRONTEND` or `NEST_ULTRAFAST_RUNTIME` that names no file: `cannot find
  <part> at <path>: <variable> names no file; point it at one or unset it`. An override is
  never replaced by a default.

**`build --target <platform>`** (`paths.rs`, `engine.rs`):

- The target's package not installed: `` `--target <platform>` needs the <platform>
  engine, which is in the @nest-ultrafast/<platform> package, and that is not installed
  (npm installs only this machine's): install it with `npm i --no-save --force
  @nest-ultrafast/<platform>@<version>` (npm refuses a package for another platform
  without `--force`; `--no-save` keeps it out of package.json, where every later `npm
  install` would need `--force` too), or set NEST_ULTRAFAST_ENGINE to a <platform>
  engine``. The version is the CLI's own; the package must have it, or the build says so.
- From a checkout, no engine built for the target: `` `--target <platform>` needs the
  <platform> engine, and there is none at <checkout>/target/<triple>/release/nest-ultrafast-engine:
  build it with `cargo build --release -p nest-ultrafast-engine --target <triple>` (with a
  linker for that target), or set NEST_ULTRAFAST_ENGINE to a <platform> engine (the one
  in the @nest-ultrafast/<platform> npm package)``.
- An engine of another platform, wherever it came from: ``the engine <path>
  [(NEST_ULTRAFAST_ENGINE)] is a linux arm64 musl executable, not a linux-x64-musl one
  (x86_64-unknown-linux-musl); `--target linux-x64-musl` needs the linux-x64-musl
  engine``. The check reads the executable's header: Mach-O and its cpu, or ELF, its
  machine and its loader (glibc's `ld-linux`; none or `ld-musl` for musl), so a musl
  engine is refused for a `-gnu` target too.
- A `darwin-*` target on Linux: ``the engine <path> is a macOS binary, which only macOS
  can sign (`codesign`): build darwin targets on macOS``.

## Requests the build cannot see

Diagnostics cover the source code. A few kinds of *request* need parsing that
nest-ultrafast does not implement yet. The translated app does not guess at them: it
answers `500 {"statusCode":500,"message":"Internal server error"}` and writes the reason
to stderr (`nest-ultrafast: answered POST /x with a 500: nest-ultrafast does not support
... yet`). These are:

- urlencoded bodies with bracket keys (`a[b]=c`, `a[]=1`), which `qs` turns into nested
  objects and arrays (with `extended: false`, which qs reads with depth 0, only a key that
  starts with a bracket: `[a]=b`; other bracket keys stay flat, as there);
- request bodies with `Content-Encoding: gzip`, `deflate`, `br` or `zstd`;
- JSON bodies in a UTF-16 or UTF-32 (or UTF-7) charset;
- (M3b) a JSON array reaching a `ValidationPipe` with `whitelist` for a class without a
  rule, or before `@nestjs/common` 12.2.0 one whose rules it passes (class-validator
  deletes every element, which leaves gaps), and a
  `ValidationPipe` on a parameter typed with a class from a package or a JavaScript
  built-in other than `String`, `Number`, `Boolean`, `Array`, `Object`, `Date` and `Buffer`.
  Without `transform` and the validator's options (`whitelist`, ...) the value passes as it
  came; with them the build refuses such a class where its instance would come out (NU0003).
  A class imported with `import type`, `Function` in tsc's metadata, is served as Nest does:
  the handler gets a function with the value's properties. Of that function, what is neither
  a property, `typeof`, a spread, `Object.keys()`, JSON nor printing is refused;
- (M5) a conditional request for a static file (`If-Modified-Since`,
  `If-Unmodified-Since`, `If-Range`) with a date that is neither an HTTP date
  (`Sun, 06 Nov 1994 08:49:37 GMT`, the weekday and seconds optional) nor ISO 8601 in
  UTC, but has a digit in it. `send` reads it with V8's `Date.parse`, which accepts many
  more forms, some in the local time zone; text without a digit is `NaN` in both.
- (M21) a zod or valibot schema reading a key of an object of a built-in class. A `Date`,
  `Map` or `Set` is an object without properties of its own, as in Node (`size` of a `Map`
  or `Set` is read); a key that names a method of its class (`getTime`, `get`), and any key
  of another built-in object (a `Buffer`, a `URL`), is refused.
- (M22) a view changed since the build to a template outside the subset, and a view that
  reads what only V8 or Express gives (a function in the data, a built-in prototype's
  member, an object of a built-in class, Express's `settings`): the
  [site's list](https://junjuny0227.github.io/nest-ultrafast/compatibility.html#requests-the-binary-answers-with-a-500)
  has every form.

Real Nest answers these normally, so for them the binary is knowingly different. They
are listed here so that the difference is never silent.

## Known differences

Behavior that nest-ultrafast knowingly does not reproduce, with no diagnostic because
the source code does not show it:

- **V8's detail of a circular structure.** `JSON.stringify()` of an object that contains
  itself (a handler that returns one, too) throws the same `TypeError: Converting circular
  structure to JSON` and answers the same 500; the message lacks V8's lines about where the
  circle starts and closes (`--> starting at object with constructor 'Object'`).
- **(M22) A `settings` in a view's data before hbs 4.4.0.** A `settings` that is no object
  and has no views directory answers the same 500 and logs the same message (switch W3); the
  log lacks the `{ code: 'ERR_INVALID_ARG_TYPE' }` Node prints after its `TypeError`.
- **A request target with a fragment or in absolute-form.** Node gives Express the
  request target as the client sent it (`req.url`), with a `#` fragment
  (`GET /docs/#x`) and with the scheme and host of an absolute-form target
  (`GET http://host/path`, the form proxies send). The binary's HTTP layer cannot keep
  either: hyper parses the target with the `http` crate, which drops everything from `#`
  on (`PathAndQuery::from_shared`) before any of the binary's code runs, and hyper keeps
  no copy of the raw request line, so a fragment can be neither reproduced nor detected
  and refused. The binary's `req.url` is the path and query alone. hyper does keep the
  scheme and host of an absolute-form target, so a static directory redirect rebuilds
  them as serve-static does (`url.format()` of Node's `url.parse()`: scheme and host in
  lower case, an empty port dropped, `url.parse()`'s escapes in the path and query;
  `http://127.0.0.1/static/docs` -> `Location: http://127.0.0.1/static/docs/` in both).
  Routing, `req.path`, `req.query`, route parameters, statics and Swagger's files answer
  the same for a target in origin-form and for an absolute-form target whose host is a
  plain name or IP literal and whose port is empty or digits (an empty path reads as `/`,
  `http://h?a=1` routes `/` in both), since Express reads them with `parseurl`, which
  leaves the fragment, scheme and host out as well. What differs, measured at `@nestjs/platform-express` 12.6.3 and
  12.7.2 in both modes (the redirect rows at 12.6.3, engine, and the redirect cases of
  the express-settings difftest app in both modes): `req.url` and `req.originalUrl` read
  by the application (`@Req()`); the message of Nest's 404 (`Cannot GET /nope#x` and
  `Cannot GET http://127.0.0.1/nope` in Node, `Cannot GET /nope` in the binary); the
  `Location` and body of a static directory redirect for a target with a fragment
  (`/static/docs#x` and `/static/docs?a=1#x`: Node `/static/docs/#x` and
  `/static/docs/?a=1#x`, the binary `/static/docs/` and `/static/docs/?a=1`); an
  absolute-form target with user info (`http://u:p@h/static/docs`: Node keeps `u:p@` in
  the redirect's `Location`, the binary sends `/static/docs/`), with a host holding `%`,
  `'` or `;` (Node's `url.parse()` moves the rest of such a host into the path and routes
  that path, a 404 here; the binary routes the path it got, a 301, and hyper refuses a
  `%` in the host with an empty 400), or with a backslash in the path (Node reads it as
  `/`, so `http://h/static\docs` redirects to `http://h/static/docs/`; the binary answers
  404); an absolute-form target whose port is not digits (`http://h:abc/...`: Node's
  `url.parse()` throws and Node answers 404 `Cannot GET resource`, where the binary routes
  the path), whose authority holds `[` or `]` outside an IPv6 literal or a second `:`
  (Node 404 `Cannot GET resource`, the binary an empty 400), a `#` (Node 400, the binary
  routes the path before it), or whose host is empty (`http:///path`: Node routes the
  path, the binary an empty 400); Swagger UI's page for `/docs#/` and `/docs/#x` (Nest
  picks the page whose links start with `./docs/` by whether the target, fragment
  included, ends with `/`, so the two get each other's page); and, from
  `@nestjs/platform-express` 12.7.0, a static file or swagger-ui-dist file whose fragment
  makes the target non-plain (`/static/hello.txt#/../x`, `/docs/swagger-ui.css#/..`,
  `#%2D`): `serveFiles()` checks the target up to `?` only and answers 404, where the
  binary serves the file (or, for a directory such as `/static/docs#/..`, redirects it; a
  plain fragment, `#x`, is served by both). Browsers, `curl` and
  `fetch()` never send a fragment, and absolute-form targets come only from proxies; a
  raw client (Node's `http.request()` with such a `path`) can send both.

- **A static directory's redirect behind helmet.** On Express, the `301` from a directory
  without its slash (`GET /s` to `/s/`) carries two `Content-Security-Policy` headers, the one
  `helmet()` set and serve-static's `default-src 'none'`; Node's has only the second, since
  serve-static replaces the header. The binary's redirect (`redirect_to_directory()` in
  `crates/nest-ultrafast-runtime/src/packages/serve_static/mod.rs`) adds its headers to those
  set before. Only this redirect is affected, not the files or the page behind it (0.17.2 too).

- **(M23) Applications on Fastify.** Besides the entries about the HTTP layer around this
  one, which hold on Fastify too (measured at `@nestjs/platform-fastify` 12.6.3, Node
  26.15.0): a request target in absolute-form (`GET http://host/path`), whose URL
  Fastify's request and messages show whole, answers 500 and logs why; Node routes it. A
  `#` in the target is part of the query string there (`?a=1#f=2` is `{ a: '1#f=2' }`,
  `/path#a=1` is `{ a: '1' }`), and the binary never sees what follows it: `{ a: '1' }` and
  `{}`. `app.listen()` with a string that is no number (`PORT=abc`) listens on a Unix
  socket of that name in Node; the binary's start fails and says so. A static file is read
  whole before it is sent, where Fastify streams it. A view that reads a property of a
  `Date` or another object of a built-in class answers 500 and logs why (Node renders it
  empty), as does one that changed, after the build, into a template that is not supported
  (Node logs Handlebars' own error for a syntax error). Errors of views are logged without
  V8's stack lines (Node 22 and 24 have them for a missing view too).

- **Request-target bytes Node accepts and hyper refuses.** Node's HTTP parser (llhttp)
  accepts some raw bytes in the request target that hyper, through the `http` crate's
  URI parser, refuses before any of the binary's code runs. The binary then answers
  `400 Bad Request` with an empty body and `Content-Length: 0` where Node routes the
  request: a raw `<` or `>` anywhere in the target, a backtick in the path, and a `"` in
  the query (`GET /whoami?x="` and `/api/cats?x="a"`: Node 200, the binary 400;
  `GET /docs/<x>`: Nest's 404, the binary 400). A raw `"` in the path, a backtick in the
  query and `{`, `}`, `|`, `\`, `^`, `[`, `]` anywhere in the path or query are accepted by
  both and answer the same. In the authority of an absolute-form target, `"`, `<`, `>`,
  `\`, `^`, a backtick, `{`, `|` and `}` get `400` from both, with `Content-Length: 0`
  from the binary only. A raw control byte (0x01, tab, 0x7F) or a non-ASCII byte (0x80 to
  0xFF) gets the same `400` from both, on Fastify with the body of its `clientErrorHandler`
  (since M23; until 0.17.2 the binary routed raw UTF-8, `/café` as typed).
  Measured at `@nestjs/platform-express` 12.6.3 (engine, Node 26.15.0) and at 12.5.0 and
  12.7.2 in both modes; every release differs so, since the binary has had its HTTP
  layer. Browsers percent-encode these bytes before they send a request; `curl` sends
  them raw as typed (`curl 'http://h/api/cats?x="a"'`). Accepting them means parsing
  the request line without hyper.

- **Heads hyper refuses and Node accepts, and other differences below the application**
  (M23, both adapters). The binary checks a request's head and the framing of its body as
  Node's parser does (`crates/nest-ultrafast-runtime/src/wire.rs`): methods, header names
  and values, line ends, `Host`, `Content-Length` and `Transfer-Encoding`, chunks, the
  limits of 16 KiB and 1,000 header lines, `Expect`; what Node refuses gets the same bytes
  (`400`, `431`, `413`, `417`) and the same close. `difftest/wire.mjs` compares these with
  Nest at Node 22.24.0, 24.24.0 and 26.15.0. What stays different:
  - a request line with more than one space between its parts, without a version, or with
    `HTTP/0.9` or `HTTP/2.0`, and `Transfer-Encoding` in an HTTP/1.0 request: Node answers
    the request, the binary `400 Bad Request` with `Content-Length: 0`;
  - a `Content-Length` of 18446744073709551614 or 18446744073709551615 (larger ones get
    `400` from both): Node waits for such a body, the binary answers `431`;
  - Node refuses a head at its first wrong byte, the binary once the line with it is
    complete (a wrong method and a wrong chunk size at once);
  - of requests pipelined in front of bytes Node refuses, in one piece, Node starts every
    handler before it closes the connection; the binary starts the first one;
  - on Fastify, a request with `Connection: Upgrade` and an `Upgrade` header gets no answer
    from Node on the first address of `localhost` (Fastify keeps the socket for a handler
    nobody registered); the binary answers it as any other request;
  - Node closes a connection that is idle after an answer (5 seconds on Express, 72 on
    Fastify), and answers 408 to a head that takes longer than 60 seconds; the binary
    waits. On Express a body has Node's 300 seconds in both; Fastify sets no limit;
  - once the server closes at shutdown, Node keeps a connection that was busy then for
    `keepAliveTimeout` after its answer (5 seconds, 1 from `@nestjs/core` 12.7.4 on) and
    answers requests on it; the binary closes it after the answer, or after those that had
    already come, and so ends sooner. From `@nestjs/platform-express` 12.7.0 on this is
    left only for event streams, as every other answer closes its connection in both;
  - while an application of `@nestjs/platform-express` 12.7.0 or later shuts down, a
    pipelined request whose handler waits (a timer, a database), behind an event stream:
    Node starts the handler at once, and its answer has `Connection: close` only when it is
    ready after the stream's end; the binary starts it then, and the answer always has it;
  - a pipelined request with `Expect: 100-continue` and no body, behind an answer that is
    still being sent: Node writes the `100 Continue` after that request's own answer, the
    binary before it;
  - an answer with `Connection: close` in front of a large body still on its way: Node
    closes at once, and the system may reset the connection before the client has read the
    answer; the binary takes the rest of the body for up to half a second, so the client
    gets the answer.

- **Swagger UI's files carry the build machine's dates.** The binary serves
  swagger-ui-dist's files as they were when it was built, with the size and modification
  time of the build machine's copy: their `ETag` and `Last-Modified` are those Node shows
  on that machine, and differ from a Node server that runs where swagger-ui-dist was
  installed at another time. The document, the UI page and the init script are frozen at
  build time too: a change of the application's environment does not change them (the
  forms whose document would depend on it are refused, [Swagger setup](#swagger-setup)).
  File names are found without ASCII case on macOS (as APFS does for Node) and exactly
  elsewhere.

- **A few malformed multipart bodies depend on how Node's reads split them.** busboy
  parses what each read of the socket gives it; the binary parses the body as one read,
  which is what busboy does when a body arrives in one piece. Well-formed bodies and the
  usual malformed ones answer alike however they are split; a body whose boundary line is
  followed by a lone `-` or `\r` and then another boundary, or with parts after the
  closing delimiter in a later read, can end differently in Node when the split falls
  there. A file part after the closing delimiter that never ends keeps Node's request
  open forever; the binary answers a 500 and logs `nest-ultrafast does not support ...`.
  When a handler's pipe rejects the upload, Nest's memory storage deletes
  `file.buffer` of the uploaded files; nothing the response shows.

- **`JwtService` refuses keys it does not reproduce.** A secret that is a PEM key (a
  string containing `-----BEGIN`, which Node would read as an RSA or EC key), a secret
  that is an object (a Buffer, a `KeyObject`), `secretOrKeyProvider` or the deprecated
  `secretOrPrivateKey` in options a factory returned, an `encoding` sign option other
  than `"utf8"`, a `header` sign option that is no plain object, an `algorithms` verify
  option that is neither an array nor a string (Node throws a `TypeError` there; the binary
  answers the same 500 with its own log line), a truthy `clockTolerance` verify option that is no number when the token has an `nbf` or
  `exp` to check (a falsy one counts as 0, as in Node), and an algorithm whose
  case differs from jwa's names (`hs256`: jwa 1.4 under jsonwebtoken 9.0.2 signs and
  verifies it as HS256, jwa 2 under 9.0.3 throws) answer a 500 and
  log `nest-ultrafast does not support ... yet` where Node would sign or verify (or
  throw). Everything else of jsonwebtoken 9 is reproduced, error messages included
  (`crates/nest-ultrafast-runtime/tests/jwt.rs` compares it with jsonwebtoken in Node).

- **passport's own `session` strategy is refused.** passport registers a strategy named
  `session` by itself; `AuthGuard('session')` without an application strategy of that
  name answers a 500 and logs `nest-ultrafast does not support passport's \`session\`
  strategy yet` (sessions are not supported). An unknown strategy name answers Node's
  500 (`Error: Unknown authentication strategy "x"`). A passport-local
  `usernameField`/`passwordField` that is not a string, and a strategy name or
  `jwtFromRequest` the build did not write, are refused the same way when the strategy is
  created (the build only writes literal ones).

- **A prototype method read as a property is refused.** `value.sub` (and other names
  of `String.prototype`, `Array.prototype`, `Number.prototype`, `Boolean.prototype` or
  `Promise.prototype` that `Object.prototype` lacks) is read exactly when `value` is a
  plain object (its own property, else `undefined`), but where V8 would answer the
  inherited function (a string's `sub`: a JWT whose payload is plain text; an array's
  `at`) or an instance of a class has no own property of that name, the request answers
  a 500 and logs `nest-ultrafast does not support reading `sub` of a string, whose
  prototype has a `sub` (V8 answers the inherited function) yet`. Node would go on with a
  function value (`JSON.stringify` drops it). `crates/nest-ultrafast-runtime/tests/js_semantics.rs`
  compares the reads with Node.

- **A built-in method nest-ultrafast does not run, reached through `any`** (M12). A
  standard-library method call whose receiver is typed `any` (or typed `string` but holding
  another value at run time) runs the method of what the value is, as V8 does. Where that
  value's prototype has the method but nest-ultrafast does not run it for that kind (an
  array's `keys`, a plain object's `toString`, a method of a class instance), the
  request answers a 500 and logs ``nest-ultrafast does not support `Array.prototype.keys()` yet``
  instead of the value Node computes. Values without the method get
  V8's `TypeError` (`x.trim is not a function`, a 500 in both).
  `crates/nest-ultrafast-runtime/tests/builtins.rs` compares the methods with Node on
  generated inputs and `difftest/apps/stdlib-strings` through real requests.

- **A `Map` or `Set` that `ClassSerializerInterceptor` transforms is refused** (M12).
  class-transformer's `classToPlain` turns a `Set` into an array of its transformed values
  and walks a `Map`'s keys as properties of a plain object; nest-ultrafast does not
  reproduce that, so a response that holds a `Map`, a `Set` or one of their iterators
  under `ClassSerializerInterceptor` answers a 500 and logs
  ``nest-ultrafast does not support a `Map`, `Set` or iterator in a response that `ClassSerializerInterceptor` transforms yet``.
  Without the interceptor they are `{}` in JSON, as in Node. Reading a method of a `Map`,
  `Set` or iterator as a value (`const get = map.get`, `if (map.has)`) answers a 500 and
  logs ``... reading `get` of a `Map` as a value (V8 answers the built-in function) ...``,
  since nest-ultrafast has no function values. `Array.from({ length: n })` with `n` above
  10,000,000 (where Node builds the array, slowly) answers a 500 and logs
  ``nest-ultrafast does not support `Array.from()` of an array-like with a `length` of ... yet``;
  above 2³²−1 it throws V8's `RangeError: Invalid array length`.
  `crates/nest-ultrafast-runtime/tests/collections.rs` compares 3,000 generated programs
  (operations with live `for...of` and `forEach` iteration) and the printed form of 1,508
  generated values with Node; `difftest/apps/stdlib-collections` checks them through real
  requests.

- **Arrays and JSON past what nest-ultrafast holds** (M12). nest-ultrafast's arrays have
  no holes, so `map()` whose callback shortens the array it maps (V8 leaves holes in the
  result) answers a 500 and logs
  ``nest-ultrafast does not support `map()` of an array its callback shortened (V8 leaves holes in the result) yet``.
  `flat()` and `JSON.stringify` with a replacer or an indentation throw V8's
  stack-overflow `RangeError` for deeply nested values, at a depth of their own (see
  "Values nested deeper than V8's stack").
  `Object.keys`/`values`/`entries`/`hasOwn` of an object nest-ultrafast holds by reference
  (an injected class instance, the `@Res()` object, a caught error) answer a 500.
  `sort` follows Node 26's V8 (14.6), which sorts fewer than 8 elements in place by binary
  insertion alone; Node 22 and 24 run TimSort's runs there, so a comparator is called with
  other pairs (the order is the same for a consistent comparator).
  `crates/nest-ultrafast-runtime/tests/arrays.rs` compares 3,000 generated `sort`/`toSorted`
  programs (consistent, inconsistent and non-numeric comparators, comparators that change
  the array; every comparator call), 1,500 default sorts of mixed values, 3,000 callback
  programs that change the array they iterate, 4,000 calls of the other array methods,
  3,000 `JSON.stringify` calls with indents and replacers and 2,000 `Object.fromEntries`/
  `keys` key orders with Node; `difftest/apps/stdlib-arrays` checks them through real
  requests.

- **Node's built-ins past what nest-ultrafast reproduces** (M12 slice 5). These answer a
  500 and log ``nest-ultrafast does not support ... yet`` where Node would go on:
  `createHash`/`createHmac` of an algorithm other than md5, sha1, sha224, sha256, sha384
  and sha512 (Node knows many more, and throws `Digest method not supported` for the
  rest); a `URL` whose host needs IDNA (non-ASCII, percent-encoded non-ASCII or `xn--`
  labels, which Node maps with ICU's UTS #46 data; also inside a `blob:` URL) and every
  `file:` URL; assigning a property of a `Buffer`, `URL` or `URLSearchParams` (`url.pathname
  = ...`, `buf[0] = 1`); reading a property of a `Hash`/`Hmac` or a method of these objects
  as a value; `console.log` of a `URL`, `URLSearchParams`, `Hash`, or of a caught error
  inside another value; `Buffer.from()` of an object other than a `Buffer`, an array or
  `{ type: 'Buffer', data }`, `Buffer.alloc()` with a fill that is no number or string,
  allocations above 2³⁰ bytes; `new URLSearchParams()` of an iterable other than an array
  of arrays; a `node:path` argument holding a lone surrogate; `Object.keys` of a `Buffer`
  or `Hash`; a `URL`, `URLSearchParams` or `Hash` under `ClassSerializerInterceptor`; a
  caught error in JSON (an `allSettled` reason returned as it is) and reading a property of
  one other than `message` and `name`. Node's own errors are thrown with Node's text but
  not marked exact, so reading `e.message` of one answers a 500. Random values
  (`randomBytes`, `randomUUID`) differ by nature; `difftest/apps/stdlib-node` compares
  their shape.
  `crates/nest-ultrafast-runtime/tests/node.rs` compares 4,000 generated `Buffer.from`/
  `toString`/`byteLength` calls (malformed base64 and hex, lone surrogates, strings past
  1,024 characters), 600 hash/HMAC programs, 600 `update(string, encoding)` calls with
  malformed base64 and hex, 3,000 `node:path` calls, 4,000 generated URLs
  (every getter; refused ones counted) and 1,500 `URLSearchParams` programs with Node 26;
  under Node 22 (ada 2.9, an older URL Standard) it skips the URLs whose path holds
  `{}|^`` ` `` or that resolve against an opaque base. `difftest/apps/stdlib-node` checks
  them through real requests.

- **Malformed base64 and hex decode as in the current Node releases.** `Buffer.from(string,
  'base64' | 'base64url' | 'hex')`, `Buffer.alloc(size, string, encoding)` and
  `hash.update(string, encoding)` decode a string that is not valid base64 with Node's lenient
  legacy decoder (nbytes). From nbytes 0.1.5, in Node 26.15.0, 24.24.0 and 22.24.0, a character
  above U+00FF is never a digit: base64 skips it like `%` or `.` (and `U+013D` no longer ends
  decoding as `=` does), hex stops there. nest-ultrafast does the same. Older releases (Node
  26.14.0, 24.23.0, 22.23.5 and before) read only the low byte of such a character (`Ł`,
  U+0141, as `A`), so `Buffer.from('qyY%3aO5eM%8Dul\u0141AU.F/', 'base64')` is `ab263768ee5e33c0ee940505`
  in nest-ultrafast and Node 26.15.0 but `ab263768ee5e33c0ee94001417` in Node 26.13.0.
  Strings made of base64 or hex characters (and whitespace) decode alike in every version.
  `crates/nest-ultrafast-runtime/tests/node.rs` checks the decoders against Node 26.15.0 and
  22.24.0.

- **`Date` local time outside UTC is refused** (M12). Node computes local time (the
  getters and setters without `UTC`, `getTimezoneOffset`, `toString`, `toDateString`,
  `toTimeString`, a `Date` in a template or string concatenation, `new Date(year, month,
  ...)`, and ISO date-times without an offset such as `2026-01-01T10:00`) in the zone ICU
  reads from `TZ`, else from `/etc/localtime`, with the tz data of Node's ICU. nest-ultrafast
  has no tz data: it reproduces local time exactly when that zone is UTC (`TZ` set to
  `UTC`, `Etc/UTC`, `Universal`, `Etc/Universal`, `Zulu`, `Etc/Zulu`, `UCT`, `:UTC`,
  `GMT`, `Etc/GMT` or `GMT0`, or `/etc/localtime` linking to `UTC`/`Etc/UTC`); in any
  other zone such a request answers a 500 and logs
  ``nest-ultrafast does not support local time of a `Date` in the time zone `Asia/Seoul` (TZ; only UTC is reproduced, e.g. TZ=UTC) yet``.
  An invalid date needs no zone (`NaN`, `Invalid Date`), and UTC methods, `getTime`,
  `toISOString`, JSON and ISO strings with `Z` or an offset stay exact in every zone. Run
  the binary with `TZ=UTC` (as most servers and containers do) to use local time.
  `crates/nest-ultrafast-runtime/tests/dates.rs` compares it with Node under eleven UTC
  names and refusals under six other zones.

- **`Date.parse` of a string outside ISO 8601 and IMF-fixdate is refused** (M12). V8 reads
  `Date.parse(s)` and `new Date(s)` first with its ES5 ISO parser, which nest-ultrafast
  reproduces exactly (date-only forms are UTC, date-times without an offset local,
  `T24:00`, `+hh:mm`/`+hhmm` offsets, fractions of any length, day overflow such as
  `2026-02-31` = March 3, `NaN` for a bad time part); a string that parser hands to V8's
  legacy parser (`2026-1-1`, `2026-01-01 10:00`, `Jan 1 2026`, `2026-13-01`) is read only in
  the IMF-fixdate form (`Thu, 01 Jan 1970 00:00:00 GMT`), and otherwise answers a 500 and
  logs ``nest-ultrafast does not support reading the date "2026-13-01": V8 reads it with its legacy date parser, ... yet``.
  A string without a digit is `NaN`, as in V8. `crates/nest-ultrafast-runtime/tests/dates.rs`
  compares 20,000 generated strings with Node; `difftest/apps/stdlib-date` checks the
  forms through real requests (`TZ=UTC`).

- **TypeORM options read when the application starts are refused there** (M13). What
  `TypeOrmModule.forRootAsync()`'s factory returns (or a `forRoot()` value the build cannot
  read) is checked when the `DataSource` is created: another `type` than `'postgres'`,
  `synchronize`, `logging` or `autoLoadEntities` other than `false`, `migrationsRun` other
  than a boolean, `migrations` entries that are no migration classes the build read,
  `entities` entries that are no entity classes the build read, an entity whose relation
  targets an entity `entities` does not list, a `forFeature()` entity `entities` does not
  list (TypeORM throws `EntityMetadataNotFoundError`), any option outside the supported list (TLS: `ssl`; `extra`, `poolSize`,
  `schema`, `applicationName`, ...), a URL with query parameters (`?sslmode=require`) or a
  socket, and the node-pg environment variables beyond the address and credentials
  (`PGSSLMODE` other than `disable`, `PGAPPNAME`, `PGOPTIONS`, `PGCLIENT_ENCODING`, ...)
  end the start: `nest-ultrafast: creating DataSource threw ...` naming the option, exit
  status 1. Node would run them.
- **A database that cannot be reached at startup is refused** (M13). @nestjs/typeorm
  logs `ERROR [TypeOrmModule] Unable to connect to the database. Retrying (1)...` with the
  driver error's V8 stack, retries `retryAttempts` (9) times every `retryDelay` (3000) ms,
  and then fails the start with an `ExceptionHandler` entry. The binary stops at the first
  failed connection with its own line (`nest-ultrafast: creating DataSource threw ...: a
  database that cannot be reached at startup (...)`) and exit status 1. A server that asks
  for a password when none is configured is refused the same way (node-pg would read
  `PGPASSWORD`, then `~/.pgpass`), as is an authentication method other than trust,
  cleartext, MD5 and SCRAM-SHA-256.
- **Database values nest-ultrafast has no kind for are refused** (M13). node-pg turns an
  `interval` into a `PostgresInterval`, a `point` or `circle` into an object of its own:
  a row with such a column answers 500 + log. `date` and `timestamp` (without time zone)
  values are read in the process's local zone, and a `Date` parameter is written with the
  local offset: both are refused outside UTC, as local time is
  ([`Date` local time](#known-differences)). A `bytea` in the escape format
  (`bytea_output = escape`) and a query parameter that is an object other than a plain
  object, an array, a `Date` or a `Buffer` (a class instance, a `Map`) are refused too.
- **A `QueryFailedError` is not printed** (M13). Its `message` (the server's), `name` and
  `String(e)` are exact. Node prints it with its own properties after the stack (`query`,
  `parameters`, `driverError` with the server's fields and its own frames, then those
  fields again); the binary does not reproduce them, so a `Logger` line or `console` call
  that prints a caught one is refused (500 + log), and when one reaches Nest unhandled the
  reply is Nest's 500 while the binary writes, instead of the `ExceptionsHandler` entry,
  its own line saying that the entry is not reproduced.
- **Query parameters are read one microtask after `query()`** (M13). node-pg serializes
  the parameters (`prepareValue`) when the query is sent, a few microtasks after
  `dataSource.query()` or a repository's find method (after TypeORM's own `await`s); the
  binary reads them one microtask after the call (the find options themselves are read
  during the call, as TypeORM builds its statement then). Code that changes a parameter (an array, an object) after the call and
  before its `await`, synchronously, is seen by both; a change made by another promise
  chain in between is seen by Node only.
- **TypeORM find options beyond the subset answer 500 + log** (M13 T2). The repository's
  find methods refuse, when they are called, what would make TypeORM join or do more
  than one plain statement: `relations` (other than none), a `select` of a relation or a
  `select` array, a where condition on a relation other than a find operator on its join
  column (TypeORM joins it, or counts it for `MoreThan`/`LessThan` and the like), an
  `order` on a relation, `cache`, `lock`, `comment`, `transaction`, `loadRelationIds`,
  `relationLoadStrategy`, `join`, `count()` with `select` (a `DISTINCT` count), and a
  column alias over postgres's 63 characters (TypeORM shortens it with a hash).
  `withDeleted` and `loadEagerRelations` change nothing (no delete date columns or eager
  relations are accepted) and other keys are ignored, as TypeORM ignores them.
- **An `EntityNotFoundError` is not printed** (M13 T2). Its `message` (`Could not find any
  entity of type "User" matching: ` and `JSON.stringify(criteria, null, 4)`), `name` and
  `String(e)` are exact; Node prints its `entityClass` and `criteria` after the stack,
  which the binary does not reproduce: printing a caught one is refused, and an unhandled
  one answers Nest's 500 with the binary's own line instead of the `ExceptionsHandler`
  entry. TypeORM's find operators and the entity classes in `entities` are not printed
  either (500 + log): Node prints their `"@instanceof"` Symbol and the class.
- **TypeORM writes beyond the subset answer 500 + log** (M13 T3). `create()`, `merge()`,
  `save()` and `insert()` refuse, when they are called, a relation property holding a
  value (TypeORM would cascade or update the relation), arrays of entities, `save()`
  options, entities whose primary key has several columns or is no string or number,
  `create()` of an entity class whose fields have initializers, and a string written to
  a timestamp column (TypeORM parses it with dayjs). `update()` and `delete()` refuse
  criteria with a `null` or `undefined` value (1.x and 0.3.x treat them differently), on
  a relation or a property that is no column, and arrays of objects; `update()` refuses
  a relation property in its values and an update without values (TypeORM throws
  `UpdateValuesMissingError`). A `save()` comparing json values that are no plain objects
  or arrays is refused too. `transaction()`, `manager` and `createQueryRunner()` are not
  reproduced (NU0010).
- **TypeORM query builders beyond the subset answer 500 + log** (M13 T4). A builder's
  methods refuse, when they are called, where conditions that are no string (objects,
  `Brackets`), joins of anything but a relation of the main alias (entity classes, tables,
  subqueries, a relation of a joined alias: TypeORM 1.x nests such joins, 0.3.x lists
  them flat), selections that are no strings, `update('table')`, a query runner passed to
  `createQueryBuilder()`, an alias over postgres's 63 characters (TypeORM shortens it with a
  hash), a builder used again after `insert()`, `update()` or `delete()` made another of it
  (TypeORM changed its expression map on the way), a `:...name` parameter whose value is
  no array, a property named like a member of `Object.prototype` in the SQL, and
  `getMany()`/`getOne()`/`getManyAndCount()` with a joined alias selected (the entities of
  joined relations are not built; `getRawMany()` reads their columns). A builder is not
  serialized or printed (Node would write the builder's own fields, a circular
  structure).
- **Prisma queries beyond the subset answer 500 + log** (M14). A model delegate's
  action refuses, when it is called, `select` beside `include` or `omit`, `include` of a
  scalar field, a selection value that is neither a boolean nor an object, `select`
  inside `aggregate()`/`groupBy()` arguments, `_count`/`_sum`/... inside `count()`
  arguments, a `$type` key, `undefined` inside a list, NaN or an infinite number, an
  invalid `Date`, class instances (other than `Date`; a `Decimal` or `Uint8Array` a query
  returned included) and values other than JSON values and `Date`s in its arguments,
  BigInt values in its result, a bytea column in the escape format, plans with in-memory
  operations on the records of a relation inside each record (which Prisma plans only
  with the `relationJoins` preview feature), a `lastInsertId` field initializer (never
  planned for Postgres) or a statement Prisma would split into chunks (more than 32766
  parameters): refused before any statement runs. Writes run every other plan node:
  nested writes, the internal transaction the client opens around them (`BEGIN`, its
  statements on one pooled connection, `COMMIT`, or `ROLLBACK` after a failure), and
  the client's value generators: `@default(now())`/`@updatedAt` (one instant per query),
  `uuid()` (v4, and v7), `cuid()` (@bugsnag/cuid's v1 with its per-process counter and
  pid/host fingerprint); `cuid(2)`, `ulid()` and `nanoid()` are refused when a write
  needs them. A database error of a statement becomes Prisma's
  `PrismaClientKnownRequestError` (next entry); one that adapter-pg maps to a
  connection error (authentication, a database that does not exist) is refused.
  A `Decimal` or `Uint8Array` a query returned may be serialized
  (`JSON.stringify`, the response), converted to a string or a number, and a
  `Uint8Array`'s `length` and indices read; its methods, other properties and printing
  (`console.log`, `Logger`) are refused the same way.
- **Prisma's BigInt values are refused when the query returns them** (M14). JavaScript's
  `bigint` is a primitive the runtime does not have, so a query whose result holds a
  `BigInt` field answers 500 + log when it settles. Returning such a row is what Node does
  with it most often, and there `res.json()` throws `TypeError: Do not know how to
  serialize a BigInt`: the same 500 (`{"statusCode":500,"message":"Internal server
  error"}`), with another log line. Code that would convert the value first (`Number()`,
  `String()`, `toString()`) or leave the field out of the response answers 200 with Node
  and 500 here; select or `omit` the field to avoid it.
  A query the query compiler rejects (an unknown field, a string that is no value of the
  enum, a wrong type) is Prisma's `PrismaClientValidationError`, whose text quotes the
  call site and the arguments: refused the same way (500 + log, no statement).
- **Prisma's errors keep their code and meta, not their text** (M14). A failed query
  throws Prisma's `PrismaClientKnownRequestError` as the client makes it: P2025 of
  `*OrThrow`, `update`, `delete` and nested `connect` (meta: the plan's context with
  `modelName`), P2002/P2003/P2000/P2011/... of a database error mapped by adapter-pg
  (meta: `driverAdapterError`, a `DriverAdapterError` whose `cause` holds
  `originalCode`, `originalMessage`, `kind` and the kind's fields, and `modelName`, for
  P2002 the model of the violated table), P2039 for other Postgres errors and P2010 for
  raw SQL (no `modelName`). `e instanceof Prisma.PrismaClientKnownRequestError` and
  `e.code`, `e.meta`, `e.clientVersion` and `e.name` where TypeScript narrowed a caught
  error to it are exact, as is `JSON.stringify` of the error or its `meta`. Its message
  names the call site (`Invalid \`prisma.user.update()\` invocation`), so reading
  `e.message`, `String(e)` or `e.stack` answers 500 + log, and an unhandled one answers
  Nest's 500 as with Node, while Nest's `ExceptionsHandler` line (which prints the
  message and stack) is not reproduced; the binary logs that it is not. The same holds
  for printing the error or its `driverAdapterError` with `console` or `Logger`. A
  caught error passed to a function or tested with `'code' in e` stays NU0004 (as any
  caught error), and Prisma's `PrismaClientValidationError` (a query the query compiler
  rejects) is refused when the query runs (500 + log).
- **Prisma raw SQL is reproduced up to BigInt and lists** (M14). `$queryRaw` and
  `$executeRaw` (tagged, or of a `Prisma.sql` value), `$queryRawUnsafe` and
  `$executeRawUnsafe`, `Prisma.sql`, `Prisma.join` and `Prisma.raw` behave as the client:
  parameters are sent as the client types them (a number as text, a `Date` as UTC
  `YYYY-MM-DD HH:MM:SS[.mmm]`, a plain object as its JSON), and columns come back by
  adapter-pg's column type (numeric as `Decimal`, timestamps, dates and times as `Date`,
  json parsed, bytea as `Uint8Array`). An `int8` column (`COUNT(*)`, `bigint`) is a
  `bigint` in Node and refused here when the query settles (500 + log; returning it is a
  500 with Node too, through `JSON.stringify`); so are array columns and parameters
  (use `Prisma.join`), `bigint`/`Decimal`/bytes parameters, `Prisma.empty`, a `Sql`'s
  `inspect()` and printing (its `text`, `sql`, `statement`, `values` and `strings` are
  exact), and `ALTER` with parameters in `$executeRaw` (Prisma throws an `Error` whose text is not
  reproduced).
- **Prisma interactive transactions run as the client runs them; their timers are wall
  time** (M14). `$transaction(async (tx) => ..., options)` starts at once (no
  PrismaPromise): `pool.connect()`, `BEGIN` and, with `isolationLevel`, `SET TRANSACTION
  ISOLATION LEVEL READ UNCOMMITTED|READ COMMITTED|REPEATABLE READ|SERIALIZABLE` on that
  connection; then the callback with `tx`, whose queries run on the connection in the
  order they are sent (a nested write's internal transaction opens no second `BEGIN`);
  then `COMMIT` and the callback's result, or `ROLLBACK` and the callback's error, the
  connection back in the pool either way. A Prisma error or an `HttpException` thrown
  inside therefore reaches the caller (and Nest) after the rollback, as with Node. The
  callback is an arrow function of the application that the runtime calls later: it
  runs on a copy of the enclosing function's variables taken when `$transaction()` is
  called, which is what JavaScript shows because the build allows it to read only
  variables the method never assigns again and to assign none of them (the result it
  returns carries values out). `maxWait` (default 2000 ms) races the start against a
  timer: when the pool has no connection for that long (all held by transactions), the
  call throws P2028 (`meta` `{}`), and the start, once it gets a connection, runs
  `BEGIN` and `ROLLBACK` and gives it back. `timeout` (default 5000 ms) starts when the
  transaction runs: when it passes first, `ROLLBACK` is sent after the statement in
  flight, and every later query on `tx` and the commit throw P2028; a query or commit on
  a committed or rolled-back `tx` throws P2028 as well (`meta` `{ modelName }` for a
  model's query, `{}` otherwise). Whether a timer passes depends on wall time in Node and
  here alike; difftest's orm-prisma-tx app proves both with margins of several hundred
  milliseconds. The P2028 of an expired transaction has a `meta` with `timeTaken` (a
  duration): reading its properties or serializing it answers 500 + log; its code,
  `clientVersion` and `name` are exact. While the timeout's `ROLLBACK` is on the way, a
  query on `tx` is refused at once where Node waits for the rollback first: the same
  error, earlier. Options other than numbers of milliseconds from 1 to 2147483647 for
  `maxWait`/`timeout` (Prisma rejects 0), isolation levels other than the four above
  (`Snapshot` included), and options that are no object are refused when the call runs
  (500 + log), as is a `tx` used for anything but a query's client (reading its properties, `JSON.stringify`).
  The array form `$transaction([...])`, a nested `tx.$transaction()` (savepoints), a
  query inside `Promise.all([...])` and a parameter default `= this.prisma` (passing a
  provider as a value) stay located diagnostics.
- **Migrations come from the build's files, and a failing one is refused** (M13 T3).
  TypeORM loads `join(__dirname, '<glob>')` from the directory it runs in, so Node also
  loads stale compiled files left there that the program no longer has; the binary runs
  the migration classes of the files the build compiled. A `migrations` entry the build
  could not read (a path, in options a helper returns) ends the start
  (`nest-ultrafast: creating DataSource threw ...`), as does a migration whose statement
  fails: it is rolled back, and the binary stops where @nestjs/typeorm would log the
  error and retry `retryAttempts` times.
- **Database I/O and the realm** (M13). A query releases the realm while it waits for the
  server, as Node's event loop runs other callbacks then; its reply is handled as one
  event-loop callback. Concurrent requests that query at once can therefore interleave in
  either, but the order in which two connections' replies arrive is the server's and the
  network's: difftests send cases one after another and compare the statement log per
  connection.
- **Pipelined requests interleave in Node.** When an HTTP/1.1 client pipelines several
  requests on one connection and they arrive in one TCP read, Node starts all their
  handlers in the same event-loop callback, so their `await`s interleave (ten pipelined
  read-await-write requests to Nest all read the same value). nest-ultrafast serves a
  connection's pipelined requests one after another. Requests on different connections
  never interleave in either. See
  [architecture.md](architecture.md#the-realm-lock-and-await).
- **Guards, interceptors and pipes run under the realm lock.** As everywhere else, a
  request's whole pipeline holds the lock across its `await`s, so two requests'
  interceptors never interleave (in Node they could, around real I/O; there is none in
  the supported subset).
- **`ValidationPipe` is reproduced, not run.** The runtime reimplements `ValidationPipe`
  (Nest 12) over class-transformer 0.5 and class-validator 0.15 for the rules NU0003
  lists, with the same messages in the same order (property order of the class,
  decorators bottom up, `forbidNonWhitelisted` first). `difftest/apps/pipeline` compares
  it with the real packages. Versions outside class-validator `>=0.15.1 <0.16.0` and
  class-transformer `>=0.5.1 <0.6.0` fail the build (NU0010 at the `ValidationPipe`);
  newer ones inside are difftested daily by the drift workflow.
- **Provider creation order.** Nest starts loading all providers of a module at once
  (`Promise.all`) and each one waits for its dependencies, so the order in which
  constructors and factories run depends on its microtask hops; nest-ultrafast creates
  them one after another, each after its dependencies. The order is observable only
  through side effects of factories, constructor bodies and field initializers (M10: one
  that mutates an injected object or a module-level value, or logs);
  `difftest/apps/module-scope` checks the order of one module's five providers and three
  controllers, which matches. Lifecycle hooks keep Nest's order.
- **Module-level code runs only where translated code needs it (M10).** Node runs every
  top-level statement of every file it loads; nest-ultrafast evaluates the module-level
  values that translated code reads (`const`s, `enum`s, static fields), in Node's order,
  before anything else, and runs the entry file's top level as code. Since
  0.15.0, the rest of another file's top-level code is refused (NU0004:
  [statements, unread values with an effect, `await`, static initializers and blocks with an
  effect, and, since `193ec39`, built-ins that change a value they did not make, the
  application's decorators, `extends` expressions, computed names and `enum` members with an
  effect, and, since `61d7f90`, the application's decorators whose result replaces what they
  decorate and the defaults of an unread value's binding
  pattern](#top-level-code-of-files-other-than-the-entry-file));
  before, it was not run and not refused. Since `31fb6a2` "an effect" is a best-effort
  default-deny over the application's own code ([above](#default-deny)), and its known limits
  are these. Not run and not refused, because the grammar takes them as pure on purpose: a package's code, that is an unread module-level value or static
  field computed by a package's call or `new` and nothing else that counts as an effect
  (`const x = dayjs.extend(utc)`, `static schema = SchemaFactory.createForClass(Cat)`), a
  package's decorator applied when a class is defined, a function whose type a package declares
  and a workspace library's `.d.ts` build, whose effect on the package, if it has one, is then
  missing, also through the application's callbacks such code runs; the application's code that
  JavaScript calls without a call in the source, when load-time code runs it (a getter or a
  setter, of a class or of an object literal, `toString()`/`valueOf()`/
  `Symbol.toPrimitive` through an operator, a template or a built-in's conversion, `toJSON()`
  through `JSON.stringify()`, `Symbol.hasInstance` through `instanceof`, an iterator through a
  spread, `for...of`, an array pattern, `Array.from()`, `new Map(iterable)` or a built-in that
  iterates its argument such as `Object.fromEntries()`, a thenable's `then()` through
  `Promise.resolve()`, `[util.inspect.custom]()` through `util.inspect()`, and
  `[Symbol.replace]()`/`[Symbol.split]()`/`[Symbol.match]()`/`[Symbol.search]()` of an object
  given to the `String` method of that name); and a `throw` that load-time code reaches and does not
  catch (Node fails
  the file's load and exits with status 1 before the application starts, the binary starts: an
  application Node cannot start is not one nest-ultrafast reproduces). Closed by the
  default-deny rule, both listed here before: a pure built-in calling a function it was given
  as a value that the binary resolves (`list.forEach(console.log)`, `forEach(set.add, set)`),
  and the decorators and statics of a class that a function defines when load-time code calls
  it. Closed since `51807df`, found by the candidate's third verification at `b8cee81`
  ([above](#default-deny)): `Object(x)` of an existing object taken as a new value, a write
  through a member of a local object, a reassigned `let`, a callback typed `any`, a built-in
  that calls a callback later (`randomBytes(4, cb)`), `readFileSync()` with a writing flag
  and a dotted `namespace A.B { }`. Closed since `61d7f90`, found by the fourth verification
  at `d16353f`: an application's decorator whose returned value replaces what it decorates,
  and the defaults of an unread value's binding pattern (both refused,
  [above](#top-level-code-of-files-other-than-the-entry-file)). Closed since `af8ffbf`, found
  by the fifth verification at `b16db56`: `applyDecorators` held in the application's own
  `const`, destructuring or conditional (the decorators it applies passed unchecked, for
  their effects and their results), and a false refusal of decorators that return `null` or
  a call of the application's function that returns nothing (`Reflect.decorate` ignores
  `undefined` and `null`). What the check is, then: a
  best-effort default-deny over the application's own code, a reading of the source and not
  a run of it, so besides the kinds above (a package's code, the implicit calls, a `throw`)
  any form its grammar takes as pure by mistake passes too, and so does a value it cannot
  follow: it resolves the application's values through `const`s, destructuring, object
  literals and conditionals, not through every path a value takes at run time, so
  `applyDecorators` reached through a function's result (`pick()(Wrap())` with `pick`
  returning it) or a computed property name read from a variable (`common[k](Wrap())`) is
  taken for another package call and the decorators it applies pass unchecked (probed at
  `af8ffbf`: Node `"wrapped"` and a printed line, the engine `"plain"` and none), while one
  reached through `Reflect.get()` or a `let` is refused. Four such forms are known, found
  by the fourth verification (each passed `check` there and differed in both modes) and
  open: a `reduce()` callback that returns another object than its accumulator (the check
  takes the accumulator for the fresh initial value at every step, so `[1, 2].reduce((acc,
  n) => { acc.a = n; return shared; }, {})` writes `shared.a` unseen), `unshift()` on a
  local array literal (the check still reads the literal's element at an index the call
  moved: `o.unshift(shared); o[0].a = 5`), a base class whose constructor returns another
  object (a derived constructor's writes to `this` then reach that object, which the check
  takes for the fresh instance), and a call the check reaches twice with other values bound
  to its arguments (it keeps the answer of the first visit by call site: in `function
  outer(o) { inner(o); }` called with `{}` and then with `shared` or `process.env`, the write
  `inner()` makes to the second is not seen). The kinds
  and forms listed here are the ones known. Measured at
  `cd47d1d`, when a built-in still
  counted as a package's call, with a scratch scan in the frontend (the 21 corpus apps that
  reach their modules, twenty aside, whose frontend runs out of memory under the scan, the 77
  difftest apps and the 36 samples with a `tsconfig.json`): 715 such values from 118 callees,
  mostly builders and constructors (`z.object()` 198, `new Set()` 109, `Symbol()` 99,
  `createParamDecorator()` 34, `registerAs()` 8, `new Logger()` 7); none returns `void`, and the
  calls that register something with a package (`dayjs.extend()`, `registerHelper()`) occur
  only as statements, which are refused. Refusing every such value would refuse samples that
  pass today (`Reflector.createDecorator()` of 01-cats-app and 34-hmr-esm, `dirname()` of
  24-serve-static) and 9 difftest apps, and running them exactly is running the package's
  code. The static field initializers and `static { }` blocks with an effect of the
  application's own are refused since `cd47d1d`. A module-level value whose evaluation throws
  stops the start with `nest-ultrafast: module-level code threw <error>` and status 1, where
  Node prints the error's stack and exits with status 1.
- **Nested dynamic modules.** A dynamic module's own `imports` are added to Nest's
  container concurrently (`Promise.allSettled`); nest-ultrafast adds them level by level,
  which is the same order for the shapes tested (one level). Arguments of a dynamic
  module inside a dynamic module must be constants.
- **`console.log` column widths.** When `util.inspect` lines up an array of more than
  six items in columns, Node measures non-ASCII text with ICU; nest-ultrafast uses Node's
  own non-ICU table plus the common wide emoji, so a rarer wide or zero-width character
  can pad a column differently. Output on stdout is never compared by the difftest.
- **Shutdown: signals on Unix, hook errors on stderr.** `app.enableShutdownHooks()`
  listens for the signals with `signal(2)` on Unix; on other systems the binary does not
  listen for them. A shutdown hook that throws or rejects is logged as Nest logs it,
  `Logger.error` of the error and its stack (since 0.16.0, M19; before, the binary's
  own line), the stack without V8's frames, and the shutdown goes on, as in Nest; an
  error whose text the binary does not reproduce keeps `nest-ultrafast:
  X.onModuleDestroy() threw ...`. With `NestFactory.create()`'s `forceCloseConnections:
  true` (since 0.16.0, M20) every open connection is destroyed before the server
  closes, as ExpressAdapter does; without it busy connections get to finish their
  response, as in Node.
  `difftest/shutdown.mjs` compares the hook output and the end of the process.
- **`app.close()` of a standalone application context runs its hooks when called** (M19,
  since 0.16.0). Nest's `close()` awaits its own promises first, so in Node the first hook
  runs a few microtasks later. The build accepts only `await app.close();` and `return
  app.close();`, where no code of the application runs in between, and refuses a
  `close()` whose promise is kept or read.
- **`ClassSerializerInterceptor` is reproduced, not run.** `serializer.rs` reimplements
  `classToPlain` of class-transformer 0.5 with Nest's default options for the decorators
  NU0001 lists: own enumerable properties in order, then `@Expose()` getters, `@Exclude()`
  dropped, `@Transform()` applied (several on one property in class-transformer's order,
  which `difftest/apps/bootstrap` checks), nested entities and arrays converted, plain objects copied
  without `__proto__` and `constructor`, and a cycle a `RangeError` (V8's stack overflow)
  answered as a 500.
- **`@nestjs/serve-static` is reproduced, not run.** `packages/serve_static` reimplements
  what `ExpressLoader` mounts (serve-static 2.2.1, send 1.2.1, `res.sendFile`, the
  missing-file handler) and `send`'s helpers (`range-parser`, `fresh`, `etag` of a
  file, mime-types' table, Node's `path` and `Date#toUTCString`), which
  `tests/serve_static.rs` compares with Node. A file is read whole and sent with a
  `Content-Length`, as `send` sends it, but not streamed: a file that changes while it
  is sent, or a read error after the first bytes, ends differently. A path computed from
  the compiled module's location is resolved from the binary's location; if the
  application's directory is reached through a symbolic link, Node may see another
  spelling of the same path (only visible in messages Nest does not expose).
- **Nest's logger lines are the binary's own.** The binary prints none of Nest's
  startup log (`[NestFactory]`, `[InstanceLoader]`, `[RoutesResolver]`, ...,
  including the `DiscoveryModule` and `ObserveModule` lines Observe adds). The lines it
  does write for Nest's logger go to stderr as `nest-ultrafast: <LEVEL> [<context>]
  <message>`, without Nest's `[Nest] <pid>  - <date>` prefix and without the stack
  under an exception; Nest writes `LOG` and `WARN` to stdout. So `@nestjs/observe`'s
  startup notice is on stderr. The texts, and Observe's `   Trace ID: <id>` at their
  end, are compared with Nest's by `difftest/observe.mjs`. Since 0.3.0, the application's
  own `Logger` lines in the bootstrap ([NU0006](#nu0006-unsupported-bootstrap)) are
  written the same way; which lines print (levels, `useLogger()`, the `bufferLogs`
  buffer) and their text are Nest's, compared by `difftest/startup.mjs` after both are
  reduced to `LEVEL [Context] message`. Since M10 so are the lines of the `Logger` fields
  of providers and controllers ([NU0004](#nu0004-unsupported-method-body)), at startup
  and per request, compared by `difftest/logs.mjs` the same way; a `timestamp: true`
  logger's ` +<ms>ms` is there exactly when Nest's is, its number is the binary's own
  timing. With the application's own logger set (M15, `app.useLogger(app.get(AppLogger))`),
  Nest's lines go to its methods instead, as in Nest, and what it prints is the
  application's own output, compared as written. One startup line that Nest writes only
  for some applications is missing in either case: the `WARN [LegacyRouteConverter]
  Unsupported route path: ...` for an `exclude` path of `app.setGlobalPrefix()` in the old
  wildcard syntax (`'legacy/*'`, `'legacy/(.*)'`), which the binary converts as Nest does
  without saying so, also to the application's own logger.
- **Application middleware past what nest-ultrafast runs** (M15 B4). These answer a 500
  and log `nest-ultrafast does not support ... yet` where Node would go on: a middleware
  that waits for I/O or a timer (`await fetch(...)`, `setTimeout`) before it calls `next()`
  or sends the response (the binary runs the stack before the router in one go); one that
  neither calls `next()` nor sends a response (Node leaves the request open); one that
  calls `next()` or throws after it sent the response; an error middleware of the
  application that receives an error of Express or of a body parser (an http-errors
  object or `SyntaxError`, whose properties are not modeled; errors of the application's
  middleware and of `throw` reach it); and a route answered by Nest's reply (no `@Res()`)
  after middleware set `Content-Type` (Nest's `ExpressAdapter.reply()` keeps it).
- **Nest's `ExceptionsHandler` entry with the application's own logger** (M15). For an
  error that is no HttpException, Nest calls the logger's `error(exception)` with the
  error object itself; the binary does not hand an error object to it. It answers Nest's
  500 as usual and writes ``nest-ultrafast: Nest's `ExceptionsHandler` entry for
  `<error>` is not reproduced with the application's own logger, which Nest gives the
  error object`` on stderr instead of calling the logger. Likewise, when the application's
  logger throws for a line Nest writes while a request runs or the application stops,
  the binary writes `nest-ultrafast: the application's logger threw ...: not reproduced`
  and goes on (Nest's handler would fail with that error).
- **The stack an application's logger gets** (M15): `logger.error(message, e.stack)` of
  a caught error passes the stack without V8's frames, as the binary prints it.
- **Nest's `ExceptionHandler` entry with the application's own logger** (M16). When
  `NestFactory.create()` or a method of the application throws (Nest's ExceptionsZone),
  Nest's `ExceptionHandler` logs the error object; with the application's own logger set
  (`app.useLogger(app.get(AppLogger))`), that logger's `error()` gets it. The binary does
  not hand an error object to it: it writes ``nest-ultrafast: Nest's `ExceptionHandler`
  entry is not reproduced with the application's own logger, which Nest gives the error
  object`` and its own line on stderr instead, then goes on as the zone does (status 1, or
  the rethrow). Until M16, a start that failed in `NestFactory.create()` or in a method of
  the application ran the `.catch()` handler and dropped the lines `bufferLogs` kept: it
  now ends as Nest's ExceptionsZone does (`difftest/apps/zone-*`).
- **What a failed start writes besides the application's lines** (since 0.3.0). The binary
  writes its own lines on stderr: `nest-ultrafast: listening on port <n>` when it listens,
  also with `NestFactory.create(AppModule, { logger: false })`, where Node writes nothing at
  all, and a line saying why a start failed (`nest-ultrafast: Address already in use (os error
  48)`). Node writes nothing of its own when a `.catch()`
  handler handles the rejection, and without a handler it prints the error with its
  stack. The `.catch()` handler's `console` and `Logger` lines are the same in both:
  `difftest/startup.mjs` compares stdout, stderr and the logger lines of every failed
  start, without the binary's own `nest-ultrafast:` lines and Node's report of the
  unhandled rejection.
- **A port from configuration that is no number.** `app.listen()` with a string from
  `ConfigService` that is not a number (`'abc'`) makes Node listen on a Unix socket or
  named pipe of that name; the binary refuses to start, with a message saying so. A port in the source is checked at build time (`<n> is not a TCP port`).
- **`Logger` arguments typed `any`.** An object or an error passed to a `Logger` line in
  the bootstrap is a build diagnostic when its type says so; one typed `any` that turns
  out to be an object at run time fails the start with the runtime's error that it is
  not supported, where Nest would print it. In method bodies an argument typed `any` or
  `unknown` is a build diagnostic ([NU0004](#nu0004-unsupported-method-body)).
- **`@nestjs/observe` is reproduced unconnected only.** Its instance proxies (the spans
  it records in process, the stand-ins it gives guards as `context.getHandler()`) are
  not reproduced, since nothing reads them unconnected. `difftest/apps/nest-new` runs
  real Nest with them, and the cases of `difftest/apps/observe` (guards, pipes, a
  timer, 500s) also matched 15/15 against real Nest with `instrument` added (checked
  by hand at M9). A request carrying a `traceparent` of
  Observe's browser SDK gets a random UUIDv7 as its trace id in the binary, where
  Observe would reuse the SDK's id (only in log lines). One key set in the environment
  and not the other stops the binary at startup, where Observe would warn that a key is
  missing and send nothing.
- **`@nestjs/config` reads its env files before the application's code runs.** Node
  reads them while the file that calls `ConfigModule.forRoot()` loads, after the files
  it imports: code that runs when an earlier file loads (a `new X()` guard's
  constructor in a decorator) would not see the files' variables in Node and sees them
  in the binary. Everything after that (factories, `app.listen(process.env.PORT)`,
  handlers) sees the same `process.env` in both. The binary's `process.env` is its own
  view: the environment it started with plus the files' variables; it is never
  written to the operating system's environment, which nothing it runs reads.
- **The text of a `TypeError` that V8 composes from the source** (M10). Destructuring
  `null` or `undefined`, or iterating a value that is not iterable, answers the same 500
  as Nest; the `ExceptionsHandler` line carries V8's message
  (``Cannot destructure property 'a' of 'body.user' as it is undefined.``,
  ``x is not iterable``, ``number 5 is not iterable (cannot read property
  Symbol(Symbol.iterator))``), which names the expression as V8's call printer prints
  it. nest-ultrafast prints names, `this`, property chains, calls and `await` as V8
  does; for other expressions (a conditional, a template, ...) its text can differ.
- **An error that is no HttpException: the 500 is Nest's, the log line has no stack**
  (M10). `throw new Error('boom')` (or a `TypeError` of JavaScript itself) that reaches
  Nest answers the same `500 {"statusCode":500,"message":"Internal server error"}`, and
  `BaseExceptionFilter` logs it with `Logger.error(error)`, which prints its stack:
  `ERROR [ExceptionsHandler] Error: boom` (and the further lines of a message over
  several lines), then V8's frames (`    at ExceptionsService.fail (dist/...js:53:23)`),
  paths and line numbers of the compiled JavaScript that a binary does not have. The
  binary writes the first part and no frames. `difftest/logs.mjs` compares these lines
  and masks exactly that: the `    at ` lines.
- **A failed start's `ExceptionHandler` entry has no frames either** (M11). When a
  constructor or factory throws while Nest creates the instances (passport-jwt's
  `TypeError: JwtStrategy requires a secret or key` for an empty `secretOrKey`), Nest logs
  `ERROR [ExceptionHandler]` with the error's stack and exits with status 1. The binary
  exits with status 1 as well and writes its own line instead (`nest-ultrafast: creating
  JwtStrategy threw TypeError: JwtStrategy requires a secret or key`). `difftest/startup.mjs`
  leaves Nest's `ExceptionHandler` lines out, as it does all of Nest's startup contexts,
  and since M11 also drops the `    at ` lines that follow such an entry on stderr; a
  scenario's `own` field checks the binary's line separately
  ([difftest.md](difftest.md#startup-maints)).
- **A caught error printed by the application has no stack frames either** (M11). A
  caught error that a `Logger` line or `console` prints (`this.logger.error('failed',
  e)`, `this.logger.error(e)`, `this.logger.error(message, e.stack)`, `console.error(e)`,
  `console.log('caught', e)`) is written as Node writes it up to V8's frames: the stack's
  first lines (`Error: boom`, `TokenExpiredError: jwt expired`), then, as `util.inspect`
  lists them, the error's own properties: an HttpException's `response`, `status`,
  `options`, `cause` and `errorCode`, jsonwebtoken's `expiredAt` and `date` (with the
  `Logger`'s inspect options, `depth: 5`, `compact: false`, `breakLength: Infinity`, as
  Nest uses them without colors; and `console`'s). Node writes V8's frames between the
  two, and `util.inspect` ends the last frame with the ` {` that opens the properties:
  the binary writes that ` {` at the end of the error's first part instead.
  `difftest/logs.mjs` masks only the frames (`    at ` lines) of every record and keeps
  their ` {` in place; `difftest/apps/caught-errors` compares the rest. A `console` call
  whose first argument is a format string with `%` and prints a caught error is refused
  (500 + log), since `%s`/`%o` inspect an error with other options.
- **Reading the text of an error the runtime does not reproduce is refused** (M11). A
  caught error's `message`, `name`, `String(e)`, `e.stack`, or printing it, answers
  Node's text for an HttpException, an error the application made and the errors of
  ported packages (see [NU0004](#nu0004-unsupported-method-body)). For another error,
  whose text V8 composes (a `TypeError` of a property read of `undefined`, `x is not a
  function`, the stack overflow `RangeError`, a `ReferenceError` of a module-level value
  read too early) or a package nest-ultrafast does not port, the request answers `500
  {"statusCode":500,"message":"Internal server error"}` and logs `nest-ultrafast:
  answered GET /x with a 500: nest-ultrafast does not support reading the text of a
  caught error whose text V8 (or a package nest-ultrafast does not port) composes; the
  runtime's own wording is ...`, where Node would go on with V8's text. Testing it with
  `instanceof` and throwing it again are unaffected (the `ExceptionsHandler` line of such
  an error is the M10 difference above). When a constructor or factory throws while the
  application starts, the binary's own line names the error as Nest's
  `ExceptionHandler` line does (`nest-ultrafast: creating JwtStrategy threw TypeError:
  JwtStrategy requires a secret or key`) and adds `(nest-ultrafast's wording: Node's
  text may differ)` for an error it does not reproduce.
- **A caught string is not printed** (M11). `emitAsync('error')` without an `'error'`
  listener rejects with a plain string (see [NU0004](#nu0004-unsupported-method-body)).
  Printing it with a `Logger` line or `console`, reading its `e.stack`, or calling
  `e.getStatus()`/`e.getResponse()` on it answers `500` and logs `nest-ultrafast:
  answered ... with a 500: nest-ultrafast does not support printing a caught string
  (...)` (or `reading a caught string (...) as an HttpException or by its stack`), where
  Node would print the string, pass `undefined` or throw V8's `is not a function`.
- **An `@OnEvent` listener error whose text is not reproduced is not logged as Nest's
  line** (M11). `@nestjs/event-emitter` catches what a listener throws and logs it with
  `logger.error(error.message, error.stack)` of `Logger('Event')`: `ERROR [Event] order
  #1 failed`, then the stack (`BadRequestException: order #1 failed` and V8's frames).
  The binary writes these lines the same way, without the frames (as above), for an
  HttpException, an error the application makes and the errors of ported packages. For
  an error whose text V8 composes (a `TypeError` of a property read of `undefined`) it
  does not guess the text: it writes no `ERROR [Event]` line and writes instead
  ``nest-ultrafast: the @OnEvent listener `price` threw an error whose text
  nest-ultrafast does not reproduce, so Nest's `ERROR [Event]` line of it is not
  written (the runtime's own wording: `TypeError: ...`)``. The listener's other
  effects are Node's (the error stops neither the other listeners nor the emitting
  code). `difftest/logs.mjs` compares that such a record is there, where, and at which
  level and context, and masks (and counts) only its text.
- **`@nestjs/config`'s configuration is merged as each `ConfigService` is created.**
  Nest makes `ConfigService` of `forFeature()` and of `ConfigModule` imported by itself
  wait until `forRoot()`'s `load` factories are merged; the binary merges each module's
  factories when that module's `ConfigService` is created, in its own creation order
  (see *Provider creation order* above). A constructor or factory that calls `get` for
  another module's configuration while the application starts can therefore see it
  missing; handlers and lifecycle hooks always see all of it. `cache: true` is accepted
  and changes nothing: it caches what `process.env` held, which nothing changes after
  startup here.
- **A handler with `@Res()` that does not send** (M10). When a handler that owns the
  response (`@Res()` without `passthrough`) returns without calling `json()`, `send()`,
  `end()`, `redirect()` or `sendStatus()`, Node leaves the request open until the
  client or a server timeout gives up; the binary answers a 500 and logs
  `nest-ultrafast: answered GET /path with a 500: nest-ultrafast does not support a
  handler with `@Res()` that returns without sending a response ...`.
- **The response of `@Res()` goes out when the handler settles** (M10). Node writes it
  at the `res.json()` call, the binary once the handler's promise settles (only the
  timing differs: a handler that keeps awaiting after sending delays the binary's
  response). A header set or a second response sent after the response was sent makes
  Node throw `ERR_HTTP_HEADERS_SENT`, which Nest's filter only logs; the client gets the
  first response in both, and the binary's log line is its own
  (`nest-ultrafast: ... does not support setting a header after the response was sent`).
- **Response header values and request targets outside printable ASCII** (M10). A
  header value a handler sets with other characters answers a 500 with the runtime's
  log line, where Node writes characters up to U+00FF as Latin-1 bytes and throws
  `ERR_INVALID_CHAR` for control characters. `req.path` of a request target that
  Express reads with Node's legacy `url.parse()` (one containing `#` or a space, or one
  not starting with `/`) answers a 500 the same way. A `redirect('')` writes no
  `express deprecated` warning to stderr.
- **@nestjs/throttler counts with expiry times, not timers** (M17). The package's
  in-memory `ThrottlerStorageService` drops a hit when its `ttl` ends: 6.6.0 and 6.7.0
  with one `setTimeout` per hit, 6.7.1 and later by its expiry time, checked on the next
  hit, with an unref'd sweep every 60 s that only frees memory. The binary keeps expiry
  times as 6.7.1 and later do, at every release: a hit counts for exactly `ttl`
  milliseconds, where under 6.6.0 and 6.7.0 a busy event loop runs the timer late and the
  hit counts a little longer. The answers (`X-RateLimit-*`, `Retry-After`, 429) are the same for requests
  that do not land within that delay of a window's end. Measured with the
  throttler, throttler-named and throttler-guard difftest apps at 6.6.0, 6.7.0, 6.7.1
  and 6.8.0 in both modes.
- **cron's missed-deadline warnings depend on the machine's load** (M17). cron 4.4.0
  writes `[Cron] Missed execution deadline by <n>ms for job ... Executing immediately.`
  (or `Skipping execution as it exceeds threshold`) with `console.warn` when a job's
  timer computes a negative delay. The binary ports that code and writes the same line
  under the same condition, but whether and by how many milliseconds a timer is late
  is the scheduling of each process, not behaviour: `difftest/schedule.mjs` leaves these
  lines out (and counts them).
- **A scheduled job's error whose text is not reproduced is not logged as Nest's line**
  (M17). @nestjs/schedule catches what a `@Cron()`, `@Interval()` or `@Timeout()` method
  throws and logs it with `logger.error(error)` of `Logger('Scheduler')`, which prints
  the error as `util.inspect` does: `ERROR [Scheduler] Error: boom`, V8's frames, and for
  an HttpException its `response`, `status`, `options`, `cause` and `errorCode`. The
  binary writes these lines the same way without the frames (as above) for an
  HttpException, an error the application makes and the errors of ported packages. For
  an error whose text V8 composes (a `TypeError` of a property read of `undefined`) it
  writes ``nest-ultrafast: the @Timeout job `v8` threw an error whose text
  nest-ultrafast does not reproduce, so Nest's `ERROR [Scheduler]` line of it is not
  written (the runtime's own wording: `TypeError: ...`)`` instead. The job keeps running
  on both sides. `difftest/schedule.mjs` compares that such a record is there, where,
  and at which level and context, and masks (and counts) only its text.
- **Scheduled jobs that cannot be created fail the start with the binary's own report**
  (M17). What the build sees (a literal expression, zone or UTC offset cron rejects, a
  date that never comes, two jobs of one kind with one name) is a located NU0010. What
  only the running process shows fails the start where Node's would end with an
  uncaught error: a second job under one name because the class is provided in two
  modules (`Error: Cron Job with the given name (x) already exists. Ignored.`, Nest's
  text). The binary prints the error as for other failed starts, without the source
  line and V8's frames of Node's report. A zone ICU knows that the bundled IANA
  database (jiff-tzdb, the oracle Node's `2026e`) lacks (`PST`, `+09:00`), or a process
  zone (`TZ`, `/etc/localtime`) that is not exactly a bundled name, is refused when the
  job is mounted: the start fails with `nest-ultrafast does not support the time zone of
  the cron job ...`, where Node would run the job (for an unknown process zone, at
  UTC).
- **A cron job with no next fire instant stops** (M17). cron throws an error whose text
  has the current date when it finds no fire instant within 8 years (from a timer
  callback: an uncaught exception that ends Node). The build refuses every literal
  expression that never fires; should one still meet it, the binary writes
  `nest-ultrafast: the cron job '...' has no next execution date that nest-ultrafast
  reproduces ...` and does not schedule the job again.

- **Values nested deeper than V8's stack** (M18, and the repairs before 0.17.0). No depth
  ends the process. Reading JSON, `JSON.stringify` without a replacer or an indentation and
  freeing a value take no stack, as in Node 26, so a deep body is answered at every depth;
  Node 22 and 24 answer a 500 (`RangeError: Maximum call stack size exceeded`) when
  `JSON.stringify` writes a value of some 4,000 levels or more on Linux x64, 6,000 on macOS
  arm64. What recurses in V8 throws
  that `RangeError` in the binary too, but later, because V8's limit moves with the Node
  version, the platform, the shape of the value and what the process ran before (measured on
  macOS arm64; `JSON.stringify`, `String()` and `flat` on Linux x64 too):

  | walk | Node 22, 24 and 26 throw from | the binary throws from |
  | --- | --- | --- |
  | `ValidationPipe` (class-transformer) | 1,500 to 3,750 levels | 10,000 levels |
  | `ClassSerializerInterceptor` | 1,100 to 2,900 levels, less for arrays of objects | 10,000 levels |
  | `String()` of an array | 2,600 to 4,600 levels | 10,000 levels |
  | `flat(Infinity)` | 6,100 to 9,000 levels | 10,000 levels |
  | `JSON.stringify` with a replacer or an indentation | 2,500 to 6,100 levels | 7,000 levels |
  | the arguments of a Prisma query | 1,000 to 4,900 levels | 10,000 levels |
  | the parameters and values of a TypeORM query | 1,000 to 6,000 levels | the end of its own stack, 49,000 levels and more |
  | a method that calls itself | a few thousand levels, up to 15,000 once compiled | the end of its own stack, deeper than Node in what was measured |

  Between the two the binary answers where Node answers a 500 (decision D3 of M18: refusing
  `ValidationPipe` would refuse most applications for a body no client sends). A value that
  contains itself, which application code can make (JSON cannot), is answered as in Nest: a
  500, with the `RangeError` in the log. The memory of a deep body is given back or used
  again: 2,000 requests of 50,000 levels, 16 at a time, stay under 180 MB in a Linux
  container limited to 256 MiB (10 CPUs, a `--native` build).
- **(M24) A list under `ValidationPipe` with `transform: true` before `@nestjs/common`
  12.5.0**, for a parameter typed with a class: Nest leaves an own `constructor` on the list
  (switch V1), which `Object.keys()` and `console.log()` show. JSON is the same.
- **A `json` column nested more than 64 levels in TypeORM's `save()` of a loaded row.**
  TypeORM compares the value with the stored one level by level; the binary compares 64
  levels and answers a 500 below that
  (``... does not support a json value nested too deeply for `save()` yet``). Inserting,
  reading and `update()` have no such limit.
- **A `Date` or a `Map` that application code puts into a body before `ValidationPipe`.**
  With `transform: true`, class-transformer keeps a `Date` a `Date` and a `Map` a `Map`; the
  binary's copy of it is an empty object (`{}`). JSON has neither, so a body as it was sent
  is not affected.

- **`e.stack` in a `Logger` line before `@nestjs/common` 12.2.0 is refused at run time**
  (M18). Below 12.2.0 `ConsoleLogger` prints a caught error's `e.stack` as the context or
  a message, V8's frames included, when it does not take it for a stack
  (`Logger.error('static', e.stack)` of an `Error: line one\nline two`), and whether it
  takes the one-line stack of a `TypeError` a built-in threw for one depends on V8's first
  frame. The binary has neither, so such a line answers a 500 and logs ``nest-ultrafast
  does not support `e.stack` of a caught error as the context of a `Logger` line: Nest's
  `ConsoleLogger` before @nestjs/common 12.2.0 ... yet`` (or `as a message`, or ``e.stack`
  of a `TypeError` in a `Logger` line``). The same call of an error the application made
  (`new TypeError('x')`) is read as Nest reads it. The `floor` job leaves `caught-errors`
  out by name below 12.2.0 for its `GET /log/lines`.

- **An application logger that throws in the `listen()` callback, before `@nestjs/core`
  12.1.1** (M18). There the server's `listen()` callback replays the lines `bufferLogs`
  kept; a throw of the application's logger is an uncaught exception, status 1 in both.
  Node prints the error with its stack; the binary writes ``nest-ultrafast: the
  application's logger threw ... while Nest flushed the lines `bufferLogs` kept in the
  server's `listen()` callback: an uncaught exception``.

- **A `//` inside a controller or route path** (every release; found in M18). Nest
  registers `@Controller('a//b')` with `@Get('c')` as `/a//b/c`: it serves `/a//b/c` and
  answers 404 for `/a/b/c`. The translator collapses the `//` (`nest.rs` `route_path`), so
  the binary answers the other way round. Measured at `@nestjs/core` 12.0.1 to 12.6.3 in both
  modes; no corpus app writes such a path.

- **NU0009's text is the newest release's** (M18). The wiring errors whose wording
  changed in `@nestjs/core` 12.1.0 (an invalid provider) and 12.3.0 (an undefined module
  entry) are reported in the newest wording at every release: the application fails to
  start under each, and only the message differs.

- **cron's `[Cron] error in callback` lines have no V8 frames** (M17b). What the `onTick` of a
  job made at run time throws, or the promise of an `async` one rejects with, cron 4.4 catches
  and prints itself, `console.error('[Cron] error in callback', error)`: the error as
  `util.inspect` prints it, V8's frames included, never through Nest's logger (@nestjs/schedule
  wraps only the decorator jobs; the registry's `fireOnTick` wrapper never fires, since cron's
  promise never rejects). The binary writes the same lines without the frames, for the
  application's errors, `HttpException`s and the errors of ported packages, and the job goes on
  in both. `difftest/schedule.mjs` masks only the frames (the `schedule-dynamic` errors
  scenario). cron's missed-deadline warnings depend on the load for these jobs too (above).

- **An error that escapes a timer callback: the same exit, a shorter report** (M17b,
  decision D3). A synchronous throw from a `setTimeout()`/`setInterval()` callback, or a
  rejection of an `async` one, is an uncaught exception: both processes end with status 1,
  the synchronous one at once (no microtask and no later timer runs), the async one once the
  microtask queue is empty (Node's `processPromiseRejections`). Node prints
  `<file>:<line>`, the source line and a caret above the error, V8's frames below it and
  `Node.js v<version>` last; the binary prints the error as `util.inspect` shows it
  (`Error: boom`, an `HttpException` with its property block) and nothing around it. An
  error whose text nest-ultrafast does not reproduce (a V8 `TypeError`) gets the binary's own
  line instead: `nest-ultrafast: a timer callback threw <report>: an uncaught exception, which
  ends the process with status 1`. `difftest/schedule.mjs`'s `ends` scenarios compare the exit
  and the rest of stderr with Node's source block, frame lines and `Node.js` line left out.
  Not probed: such an exception while the bootstrap still runs (a timer of an awaited
  `onModuleInit` delay) records the exit and stops the microtasks, but DI code already on the
  main thread is not unwound.

- **Timer warnings follow Node 26 and are written when the timer is made** (M17b). A delay
  outside 1 to 2³¹−1 or `NaN` becomes 1 as in Node, with Node 26's
  `(node:<pid>) TimeoutOverflowWarning: <n> does not fit into a 32-bit signed integer.` every
  time and `TimeoutNegativeWarning`/`TimeoutNaNWarning` once per process (the first warning
  adds Node's `--trace-warnings` hint); Node 22 prints only the overflow warning. Node writes
  them on the next tick, the binary when the timer is made: the order changes only when other
  stderr output comes in between. Timers start at the time they are made in whole
  milliseconds and wait their delay truncated to whole milliseconds, in a first-in first-out
  list per delay, as Node's `insert()` and `listOnTimeout` keep them (`1.9` waits 1 ms behind
  the 1 ms timers made before it; an interval goes back to the end of its list after its
  callback). The binary's millisecond clock is its own: only timers made within a millisecond
  of a tick of either clock can fire in another order, as between two runs of Node.

- **An environment value cron rejects when Nest mounts a job** (M17b). For an `@Cron()`
  expression or `timeZone` read from `process.env` ([above](#cron-luxon-and-jobs-made-at-run-time-m17b)),
  a value cron rejects (`61 * * * * *`, `Mars/Olympus`, `''`, `0 0 0 30 2 *`, probed by hand)
  ends the start with status 1 on both sides; Node prints the uncaught `CronError` with its
  source line, caret and frames, the binary `nest-ultrafast:
  SchedulerOrchestrator.onApplicationBootstrap() threw Error: <cron's message>` (in an
  `initialDelay` timer, the timer crash above). A zone only ICU knows (`PST`) read so is
  refused when the job is mounted (status 1, the M17 message) where Node runs the job. No
  `startup.mjs` scenario covers this yet.

- **The time zone's name in a `Date`'s text.** Node writes the name in parentheses in the
  host's language (`LC_ALL`, `LANG`): `GMT+0000 (협정 세계시)` for `String(date)` under
  `ko_KR`. The binary always writes English, `(Coordinated Universal Time)`, as Node does
  under `en_US`.
- **A legacy time zone name the machine's zoneinfo lacks** (found on CI in M17b, run
  50960792275). With `TZ` set to a legacy link name (`CET`, `EST`, `ROK`, `PRC`, `W-SU`, ...)
  on a host whose zoneinfo has no file for it (Ubuntu 24.04 without `tzdata-legacy`), Node
  computes local time in UTC while ICU still canonicalizes the name, so a job without
  `timeZone` fires at other instants and cron's eight-year error carries a UTC date; the binary
  always uses its bundled database, as Node does on a host that has the file.
  `tests/cron.rs` (`default_zone_is_icu_s`) compares only the names the host has a file for
  and prints how many it skipped (none on macOS).

- **Event streams: header names, chunk sizes, chunk boundaries, a client that stops reading, pipelining,
  HEAD before 12.2.0, data that stalls Nest** (M20, since 0.16.0). Node writes the headers
  set before an event stream's head under `getHeaders()`'s lower-case names
  (`x-powered-by`), hyper every name in title case (`X-Powered-By`, the binary's
  `title_case_headers`, as for every response); the chunked body's sizes are written in
  upper-case hexadecimal by hyper (`1F`), lower case by Node (`1f`). Clients read both
  alike; the difftest compares names case-insensitively and sizes as numbers. Where a chunk
  ends follows the Node releases that coalesce chunked writes (`sse.rs`; Node's
  [nodejs/node#64987](https://github.com/nodejs/node/pull/64987), in 26.9.0 and 24.22.0):
  what Nest writes before the next tick goes out as one chunk there (the first `\n` with an
  event written as the headers go out, an event with the `error` event right after it),
  while older releases (every 22.x and 25.x, 24 before 24.22.0, 26 before 26.9.0) send each
  write as a chunk of its own (measured on 22.24.0, 24.21.0, 25.9.0, 26.0.0 and 26.8.0,
  against 24.22.0, 24.23.0, 24.24.0, 26.9.0 and 26.15.0). The bytes and their order are the
  same, so a client that parses events (`EventSource`, a `fetch` reader splitting at blank
  lines) gets the same events; the binary runs without Node, so it cannot follow the one a
  user compares with. The difftest compares chunk boundaries only under a Node that
  coalesces; under an older one it joins the chunks that arrive within one time bucket and
  still compares the bytes and when they arrive (`difftest/lib.mjs`, `SSE_CHUNKS`). From `@nestjs/core` 12.2.0 Nest drops a
  client whose unread events pass `maxPendingDataLength` with a `WARN` line, from 12.5.0
  it yields every 1,024 writes and writes `: ` comments every 5 s to a socket Node has
  paused, and from 12.7.0 a pipelined response's producer waits for its socket: the
  binary keeps every event for a client that does not read and answers pipelined
  requests in order. Before 12.2.0 Nest keeps a HEAD of an event stream open until the
  Observable completes; the binary ends it once the head is out, as later releases do.
  Before 12.1.3 a number or boolean as an event's `data` throws inside Nest's `SseStream`
  and the response stays open, and at every release a `comment` that is no string throws
  there: the binary ends the stream at that event with a `nest-ultrafast:` line
  (`difftest/apps/sse-values` is left out below 12.1.3 by the drift job's floor run).

- **A file `readFileSync()` cannot read** (M20, since 0.16.0) is Nest's 500 in both; Nest's
  `ExceptionsHandler` line shows Node's error (`ENOENT: no such file or directory, open
  '...'` with `errno`, `code`, `syscall` and `path`), the binary's the operating system's
  message (`Error: No such file or directory (os error 2) (reading ...)`).

- **WebSocket gateways: requests in front of an upgrade, a body on it, a `Host` outside
  ASCII, a silent client at shutdown, a port that is taken** (M24).
  - A client may pipeline requests and an upgrade on one connection. Node gives the socket
    to `ws` at once, so the 101 (and messages) can come before answers Node still owes, or
    those answers never come. The binary answers in order. No WebSocket client pipelines.
  - A body on the upgrade request is taken out, as Node 26 does. Node 22 and 24 hand it to
    `ws`, which reads it as frames.
  - A `Host` with characters outside ASCII gets the adapter's 400; Node takes it as a name.
  - A client that connected to a gateway's own port and never sent a byte is cut off when
    the application shuts down, as under Node 26. Under Node 22 and 24 the process waits
    for that client, without a limit.
  - A client whose connection breaks after its close frame came and before that was handled
    leaves with the code of the frame, as under Node 26. Node 22 and 24 empty the socket
    first, and `handleDisconnect()` gets 1006.
  - Node 22 prints the key of `[Symbol(status-code)]: 1002`, a property of the errors about
    bad frames, in brackets; the binary prints it as Node 24 and 26 do.
  - When a gateway's own port is taken, the application runs on without it in both, and
    `WsAdapter` logs one error. Nest's shows Node's error (`listen EADDRINUSE: address
    already in use :::8080`, its stack, `code`, `syscall`, ...), the binary's the operating
    system's message (`Error: Address already in use (os error 48)`), before the startup
    line of the port rather than after it.
- **Socket.IO: compressed answers, `handshake.time`, objects of socket.io (M24).** An
  answer to a polling client over 1,024 bytes is compressed when the client asks for it, as
  in Node, but by other code: the content is the same, the compressed bytes are not (brotli,
  which only a client that prefers it to gzip gets for the browser's bundle, is stored
  uncompressed). `handshake.time` is `Date`'s local text, which the binary has in UTC only;
  elsewhere reading it is an error (`issued` is the same moment as a number). Where the build
  cannot see that a value is a `Socket` or a `Server`, printing it or putting it in JSON is an
  error when it runs, with a line that names it. When that, or another refusal, stops a
  middleware of `use()`, its client gets no answer, where Nest would answer.
- **Socket.IO: clients that only poll (M24).**
  - Node closes a keep-alive connection that is idle for 6 seconds, the binary never does.
    It counts here: a polling client that goes away without closing its connection (a
    machine that sleeps, a network that is gone) ends its session after `pingTimeout` as in
    Node, but its connection keeps a file handle until the operating system drops it.
  - The request that polls and the one that sends are two connections. A client that joins a
    namespace can read the answer to that (`40`) before the `ok` of the request that asked
    for it, in 1 to 2 of 100 joins on one machine; Node writes the `ok` first. A client that
    sends events on both connections at once can see their answers in another order then. The
    handlers run in the order in which the messages came.
