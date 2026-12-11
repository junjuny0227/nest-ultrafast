# Diagnostics

When an application uses something nest-ultrafast cannot translate, `nest-ultrafast build` does
not produce a binary. It prints one rustc-style diagnostic per problem and exits with
status 1:

```
error[NU0003]: `@Req` is not supported yet
  --> src/cats.controller.ts:20:9
   = help: M1 translates `@Param`, `@Query`, `@Body` and `@Headers`, optionally with ParseIntPipe, ParseFloatPipe or ParseBoolPipe
error: could not translate /path/to/app (10 errors)
```

- The location is `file:line:column`, 1-based, relative to the application root (`--app`).
- The `= help:` line appears only when the diagnostic carries help text.
- The frontend keeps going after the first problem, so one run reports as many problems
  as it can find. TypeScript errors (`NU0000`) and project errors (`NU0008`) stop
  everything else, because nothing is translated from a program that does not type-check.

The codes are defined in `frontend/lib/diagnostics.mjs` and rendered by
`crates/nest-ultrafast-cli/src/diagnostics.rs`.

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

## NU0001: unsupported decorator

A decorator that M1 does not translate, a decorator that is used but not called, a
controller listed in a module without `@Controller()`, or more than one route
decorator on a handler. M1 translates `@Controller`, `@Get`/`@Post`/`@Put`/`@Patch`/
`@Delete`, `@HttpCode` and `@Header` on handlers.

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
`Upgrade`.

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
`@Headers()` from `@nestjs/common`, with or without a property name (`@Param('id')`).
`@Param`, `@Query` and `@Body` may also take `ParseIntPipe`, `ParseFloatPipe` or
`ParseBoolPipe`, as a class or as `new ParseIntPipe()` without options.

```
error[NU0003]: only ParseIntPipe, ParseFloatPipe and ParseBoolPipe (without options) are supported yet
  --> src/cats.controller.ts:14:24
   = help: M1 translates `@Param`, `@Query`, `@Body` and `@Headers`, optionally with ParseIntPipe, ParseFloatPipe or ParseBoolPipe
error[NU0003]: `@Req` is not supported yet
  --> src/cats.controller.ts:20:9
   = help: M1 translates `@Param`, `@Query`, `@Body` and `@Headers`, optionally with ParseIntPipe, ParseFloatPipe or ParseBoolPipe
```

Other messages: `handler parameters without a decorator are not supported`,
`a parameter may have only one decorator`, ``` `@Query` must be called: `@Query()` ```,
`destructured and rest parameters are not supported yet`,
`default parameter values are not supported yet`, `non-ASCII parameter names are not supported yet`,
``` `toString` is inherited from a JavaScript prototype; reading it is not supported ```,
`header names must be ASCII here`, ``` `@Headers()` takes a header name as a string literal ```,
``` `@Headers()` takes no pipes ```.

## NU0004: unsupported handler body

A handler body may use this subset of JavaScript, compiled to Rust over the runtime's
JavaScript value type (`crates/nest-ultrafast-runtime/src/js`):

- statements: `const` (with an initializer, no destructuring), `if`/`else`, blocks,
  `return`, and `throw new X(...)` where `X` is `HttpException` or one of its built-in
  subclasses in `@nestjs/common` (`BadRequestException`, `NotFoundException`, ...).
  `HttpException`'s status must be a number between 200 and 599 or an `HttpStatus`
  member;
- expressions: string, number, boolean and `null` literals, `undefined`, `NaN`,
  `Infinity`, template literals, handler parameters and `const`s, property reads with a
  constant key (`a.b`, `a['b']`, `a[0]`), `+`, `===`, `!==`, `&&`, `||`, `??`, `!`, unary
  `-` and `+`, `c ? a : b`, array and object literals (with shorthand properties), and
  the calls `String(x)`, `Number(x)` and `JSON.stringify(x)` of the global objects.

The handler may be `async` (it may not `await`).

```
error[NU0004]: `this` is not supported yet
  --> src/cats.controller.ts:10:12
   = help: M1 translates handlers that use their parameters; providers come with dependency injection
error[NU0004]: the `*` operator is not supported yet
  --> src/cats.controller.ts:27:21
   = help: M1 translates `const`, `if`/`else`, `return`, `throw new <HttpException>()`, literals, templates, property reads, `+`, `===`, `!==`, `&&`, `||`, `??`, `!`, `?:`, `String()`, `Number()` and `JSON.stringify()`
```

Property names that a JavaScript prototype provides (`toString`, `constructor`,
`toUpperCase`, `map`, ...; `length` is allowed) are rejected, because the runtime models
own properties only.

Other messages:

- ``` `for` statements are not supported yet ``` (also `expression`, `while`, `switch`,
  `try`, ...)
- ``only `const` declarations are supported yet``, `destructuring is not supported yet`,
  ``a `const` needs an initializer``
- ``only `throw new <HttpException class>(...)` is supported yet``,
  ``` `Error` is not an HttpException of @nestjs/common ```,
  ``the status of `new HttpException()` must be a number between 200 and 599 or an `HttpStatus` member``,
  ``` `new HttpException()` takes a response, a status and optional options ```,
  ``` `new NotFoundException()` takes at most two arguments ```, `spread arguments are not supported`
- ``` `x` is not a handler parameter or a `const` of the handler ```
- ``calls are not supported yet, except `String(x)`, `Number(x)` and `JSON.stringify(x)` ``,
  ``only `String(value)` with one argument is supported``, `optional calls are not supported`
- ``` the `-=` operator is not supported yet ``` (any other operator),
  ``` `await` is not supported yet ```, `this expression is not supported yet`,
  `optional chaining is not supported yet`, ``only constant keys are supported in `object[key]` yet``,
  `private names are not supported`
- ``` `toString` is inherited from a JavaScript prototype; reading it is not supported ```
- `BigInt values cannot be serialized by Nest`, `strings with lone surrogates are not supported`,
  `invalid escape sequence in a template literal`, `non-ASCII identifiers are not supported yet`
- `generator handlers are not supported`
- `spread elements and holes in arrays are not supported yet`,
  ``only `key: value` and shorthand properties are supported in object literals yet``,
  `computed and private property names are not supported yet`,
  ``` `__proto__` keys are not supported ```, `this property is not supported`

## NU0005: unsupported module metadata

The root module must be a `@Module()` class with one object literal of `key: [ ... ]`
entries. Only `controllers` may be non-empty, and it must list classes declared in the
application.

```
error[NU0005]: `providers` is not supported yet
  --> src/app.module.ts:7:3
   = help: M1 translates controllers without providers; dependency injection comes next (M2)
```

Other messages: ``` `AppModule` is not a @Module() class ```,
`@Module() takes one object literal`, ``module metadata must be `key: [ ... ]` entries``,
``unknown module metadata `foo` ``, `controllers must be classes declared in this application`.

## NU0006: unsupported bootstrap

The entry file (`src/main.ts` unless `nest-cli.json` says otherwise) must declare a
bootstrap function and call it (`bootstrap();` or `void bootstrap();`). The function
must contain only `const app = await NestFactory.create(RootModule);` and
`[await] app.listen(port)`. The port is a number literal, or
`process.env.NAME ?? <number>` (or `||`).

```
error[NU0006]: `app.enableCors();` is not supported yet
  --> src/main.ts:6:3
   = help: M0 supports `NestFactory.create(AppModule)` and `app.listen(port)` only
```

Other messages: ``options to `NestFactory.create()` are not supported yet``,
``` `app.listen()` takes exactly a port here; a host argument is not supported yet ```,
`cannot find the invoked bootstrap function`, `unsupported statement in the entry file`,
``the port must be a number or `process.env.NAME ?? number` ``,
`the root module must be a class declared in this application`, `<n> is not a TCP port`.

## NU0007: unsupported class member

A controller may contain only route handler methods, plain helper methods without
decorators, and an empty constructor without parameters.

```
error[NU0007]: constructor injection is not supported yet
  --> src/cats.controller.ts:6:15
   = help: M1 translates controllers without providers; dependency injection comes next (M2)
```

Other messages: `controller inheritance is not supported yet`,
`only methods and an empty constructor are supported in controllers yet`,
`constructor bodies are not supported yet`, `static and abstract route handlers are not supported`,
`route handlers need a plain identifier name`.

## NU0008: project setup

The application root cannot be loaded as a Nest project.

```
error[NU0008]: entry file src/main.ts is not part of the TypeScript program
  --> src/main.ts:1:1
   = help: check `sourceRoot`/`entryFile` in nest-cli.json and `include` in tsconfig
```

Other message: `no tsconfig.json in the application root`.

## Requests the build cannot see

Diagnostics cover the source code. A few kinds of *request* need parsing that
nest-ultrafast does not implement yet. The translated app does not guess at them: it
answers `500 {"statusCode":500,"message":"Internal server error"}` and writes the reason
to stderr (`nest-ultrafast: answered POST /x with a 500: nest-ultrafast does not support
... yet`). These are:

- urlencoded bodies with bracket keys (`a[b]=c`, `a[]=1`), which `qs` turns into nested
  objects and arrays;
- request bodies with `Content-Encoding: gzip`, `deflate`, `br` or `zstd`;
- JSON bodies in a UTF-16 or UTF-32 (or UTF-7) charset.

Real Nest answers these normally, so for them the binary is knowingly different. They
are listed here so that the difference is never silent.
