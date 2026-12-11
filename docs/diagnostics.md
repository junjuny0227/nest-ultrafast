# Diagnostics

When an application uses something nest-ultrafast cannot translate, `nest-ultrafast build` does
not produce a binary. It prints one rustc-style diagnostic per problem and exits with
status 1:

```
error[NU0003]: route handler parameters are not supported yet
  --> src/cats.controller.ts:14:11
   = help: M0 translates handlers without parameters; `@Param`/`@Query`/`@Body` come later
error: could not translate /path/to/app (8 errors)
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

A decorator that M0 does not translate, a decorator that is used but not called, a
controller listed in a module without `@Controller()`, or more than one route
decorator on a handler.

```
error[NU0001]: `@HttpCode` is not supported yet
  --> src/cats.controller.ts:19:3
```

Other messages: ``a handler may have only one route decorator``,
``` `X` has no @Controller() decorator ```, ``` `@Controller` must be called: `@Controller()` ```.

## NU0002: unsupported route path

The path argument of `@Controller()` or `@Get()` (and the other route decorators) must be
absent or a single string literal without route parameters or wildcards
(`: * ? ( ) + { } [ ] \`).

```
error[NU0002]: route parameters and wildcards are not supported yet
  --> src/cats.controller.ts:13:8
   = help: M0 translates literal paths only
```

Other message: `only a single string literal path is supported yet` (for example
`@Get(['a', 'b'])`).

## NU0003: handler parameters

Route handlers cannot take parameters yet.

```
error[NU0003]: route handler parameters are not supported yet
  --> src/cats.controller.ts:14:11
   = help: M0 translates handlers without parameters; `@Param`/`@Query`/`@Body` come later
```

## NU0004: unsupported handler body

A handler body must be exactly one `return <literal>;`. The literal is a string,
number, boolean, or an array or object of those (`null` is allowed inside them). The
handler may be `async`.

```
error[NU0004]: only literal return values (strings, numbers, booleans, arrays and objects of them) are supported yet
  --> src/cats.controller.ts:10:12
```

Other messages:

- ``the handler body must be a single `return <literal>;` ``
- ``template literals with `${}` are not supported yet``
- ``returning null/undefined is not supported yet``
- ``` `y` is not a literal; only literal return values are supported yet ```
- `BigInt values cannot be serialized by Nest`
- `generator handlers are not supported`
- `spread elements and holes in arrays are not supported yet`
- ``only `key: literal` properties are supported in returned objects``
- `computed and private property names are not supported yet`
- ``` `__proto__` keys are not supported ```

## NU0005: unsupported module metadata

The root module must be a `@Module()` class with one object literal of `key: [ ... ]`
entries. Only `controllers` may be non-empty, and it must list classes declared in the
application.

```
error[NU0005]: `providers` is not supported yet
  --> src/app.module.ts:7:3
   = help: M0 translates controllers whose handlers return literals; dependency injection comes next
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
   = help: M0 translates controllers whose handlers return literals; dependency injection comes next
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
