---
title: Diagnostics
description: The NUxxxx diagnostic codes of nest-ultrafast, what each one means, and real examples of the compiler output.
---

# Diagnostics

When an application uses something nest-ultrafast cannot translate, `nest-ultrafast build` does not produce a binary. It prints one rustc-style diagnostic per problem and exits with status 1:

```txt
error[NU0003]: `@Next` is not supported yet
  --> src/cats.controller.ts:20:9
   = help: nest-ultrafast translates `@Param`, `@Query`, `@Body`, `@Headers`, `@Req`, `@Res`, `@UploadedFile`, `@UploadedFiles` and decorators made with `createParamDecorator()`, with ParseIntPipe, ParseFloatPipe, ParseBoolPipe, ParseUUIDPipe, ParseFilePipe, ValidationPipe or a pipe class of the application
error: could not translate /path/to/app (9 errors)
```

- The location is `file:line:column`, 1-based, relative to the application root (`--app`).
- The `= help:` line appears only when the diagnostic carries help text. Help that spans several lines (Nest's own messages, `NU0009`) is indented under its first line.
- The frontend keeps going after the first problem, so one run reports as many problems as it can find. TypeScript errors (`NU0000`) and project errors (`NU0008`) stop everything else, because nothing is translated from a program that does not type-check.
- After the summary line comes a `note:` with links that open a prefilled issue for what nest-ultrafast does not support yet ([Reporting a diagnostic](#reporting-a-diagnostic)).

::: tip Codes are never reused
Once a code has shipped with a meaning, it keeps that meaning. If a construct becomes supported, its code just stops firing; a new kind of problem gets the next unused number. Most messages end in "not supported yet": that marks a gap in the current milestone, not a rejection of the construct.
:::

## Codes at a glance

| Code | Meaning |
| --- | --- |
| [NU0000](#nu0000) | TypeScript error: the program does not type-check |
| [NU0001](#nu0001) | Unsupported decorator |
| [NU0002](#nu0002) | Unsupported route path |
| [NU0003](#nu0003) | Unsupported handler parameter |
| [NU0004](#nu0004) | Unsupported method body |
| [NU0005](#nu0005) | Unsupported module metadata or provider |
| [NU0006](#nu0006) | Unsupported bootstrap |
| [NU0007](#nu0007) | Unsupported class member |
| [NU0008](#nu0008) | Project setup |
| [NU0009](#nu0009) | Dependency injection that Nest rejects at startup |
| [NU0010](#nu0010) | Unsupported package API or version |
| [NU0011](#nu0011) | No lowering yet (both build modes) |

The codes are defined in `frontend/lib/diagnostics.mjs` and rendered by `crates/nest-ultrafast-cli/src/diagnostics.rs`; `NU0011` comes from the translator's lowering (`crates/nest-ultrafast-translate/src/lower.rs`). The examples on this page are real output, rendered in the CLI's format.

## NU0000: TypeScript error {#nu0000}

The program does not type-check. These are the errors `nest build` (`tsc`) would also report; the message is TypeScript's own, with its `TS` number.

```txt
error[NU0000]: TS2322: Type 'string' is not assignable to type 'number'.
  --> src/main.ts:1:7
```

The type check uses nest-ultrafast's own TypeScript (6.0.3), not the application's (TypeScript 7 has no compiler API to load). What differs between the majors is mostly how a tsconfig is read, so since 0.3.0 the tsconfig is read with the rules of the TypeScript the application installs:

- **TypeScript 5.x installed.** Options the tsconfig (with its `extends`) leaves unset get TypeScript 5's defaults where TypeScript 6 changed them: `strict` (and `alwaysStrict`) false, `esModuleInterop` and `allowSyntheticDefaultImports` as TypeScript 5 derived them, every `node_modules/@types` package, `target`/`module`/`moduleResolution` as TypeScript 5 derived them, `noUncheckedSideEffectImports` false, and the `rootDir` TypeScript 5 inferred; `ignoreDeprecations` is `"6.0"`, because TypeScript 5 reports none of TypeScript 6's deprecations (`baseUrl`, `moduleResolution: node`).
- **TypeScript 6 or 7 installed, or none**: read as TypeScript 6 reads it (with none, each error's help says so).
- **TypeScript 4 installed**: read as TypeScript 6 reads it. No real-app corpus app installs TypeScript 4, there is no TypeScript 4 compiler at hand to prove a table against, and its default target ES3 cannot be set in TypeScript 6.

`composite` is turned off to emit in memory, but what it implied stays (`declaration`, and `rootDir` at the tsconfig's directory), so a composite project with `declarationMap` no longer gets `TS5069` (a nest-ultrafast bug in 0.2.1).

What no compiler option turns off, a change in TypeScript's checker between 5 and 6, stays an error, and its help says where it may come from:

```txt
error[NU0000]: TS2339: Property 'toUpperCase' does not exist on type 'never'.
  --> src/app/deploy/deploy.mapper.ts:627:38
   = help: the application installs TypeScript 5.9.3: nest-ultrafast type-checks with TypeScript 6.0.3, reading the tsconfig with TypeScript 5's defaults and rules; if the application's own `tsc` does not report this error, it comes from a TypeScript 5 -> 6 difference no compiler option turns off
```

On the [real-app corpus](./verification#the-real-app-corpus), 12 of the 13 apps whose own `tsc` passes but which stopped here now get past `NU0000`; the 13th has the error above. `NU0000` stops the frontend before anything else, so an app that hits it may have more diagnostics behind it.

## NU0001: unsupported decorator {#nu0001}

A decorator that nest-ultrafast does not translate, a decorator that is used but not called, a controller listed in a module without `@Controller()`, or more than one route decorator on a handler. Translated: `@Module`, `@Injectable()` (without options), `@Controller`, the route decorators, `@HttpCode`, `@Header`, the parameter decorators of NU0003, `@UseGuards`/`@UseInterceptors`/`@UsePipes`, metadata decorators, `ClassSerializerInterceptor` and class-transformer's `@Exclude`/`@Expose`/`@Transform` on entities, and (M10, since 0.4.0) the decorators of [`@nestjs/swagger`](./packages#nestjs-swagger) on controllers, route handlers, DTOs and entities; on a provider or a module they stay `NU0001`.

```txt
error[NU0001]: `@UseFilters` is not supported yet
  --> src/cats.controller.ts:7:1
error[NU0001]: `transform` must be `true` or `false` here
  --> src/cats.controller.ts:17:45
   = help: guards, interceptors and pipes are classes of the application (`@UseGuards(RolesGuard)`, `new RolesGuard()` without arguments), Nest's `ValidationPipe` (`new ValidationPipe({ ... })` with boolean options) or its parse pipes
error[NU0001]: `@Redirect` is not supported yet
  --> src/cats.controller.ts:19:3
```

## NU0002: unsupported route path {#nu0002}

The path argument of `@Controller()` or a route decorator must be absent or a single string literal. Each segment is literal text or a whole-segment parameter `:name`. Wildcards (`*rest`), optional parts (`{/:id}`) and parameters inside a segment (`:id.json`) are rejected.

```txt
error[NU0002]: wildcards, optional parts and parameters inside a segment are not supported yet
  --> src/cats.controller.ts:13:8
   = help: M1 translates literal segments and whole-segment parameters such as `:id`
```

## NU0003: unsupported handler parameter {#nu0003}

Every handler parameter needs exactly one of `@Param()`, `@Query()`, `@Body()` or `@Headers()`, optionally with pipes (`ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`, `ValidationPipe`, a pipe class of the application, and since M10 `ParseUUIDPipe` and the options `errorHttpStatusCode` and `optional`). Since 0.4.0 (M10) also:

- **`@Req()` / `@Request()`**: the request object guards get from `getRequest()`, with `method`, `url`, `originalUrl`, `path`, `headers`, `params`, `query`, `body`, `get(name)`/`header(name)` with a literal and what the application set (`req.user`).
- **`@Res()` / `@Response()`**: with `{ passthrough: true }` the handler sets the status, headers and cookies and Nest sends what it returns; without it the handler sends the response itself with `json`, `send`, `end`, `redirect` or `sendStatus`, with Express 5's `ETag`, freshness, `HEAD` and content negotiation. What it may call is listed under [`NU0004`](#nu0004).
- **Decorators of the application made with `createParamDecorator()`**, with an optional string `data` and pipes; the factory is read like a guard's method and runs per request after the guards and interceptors.
- **Defaults and destructuring** of handler parameters (`@Query('page') page = '1'`, `@Body() { title }: Dto`).

A DTO that `ValidationPipe` applies to must use only the supported class-validator rules.

```txt
error[NU0003]: `ParseArrayPipe` is not supported yet
  --> src/cats.controller.ts:14:24
error[NU0003]: `@Next` is not supported yet
  --> src/cats.controller.ts:20:9
error[NU0003]: `ValidationPipe` cannot validate `CreateCatDto` yet: it has `@IsEmail`
  --> src/cats.dto.ts:7:3
   = help: a DTO class has only fields without initializers, decorated with IsString, IsInt, IsNumber, IsBoolean, IsNotEmpty, IsOptional, Min, Max or Length of class-validator (without validation options)
```

## NU0004: unsupported method body {#nu0004}

Route handlers, provider and controller methods, lifecycle hooks and field initializers may use a defined subset of JavaScript, compiled to Rust over the runtime's JavaScript value type:

- **statements:** `const` (with an initializer) and `let`, `if`/`else`, blocks, `return`, expression statements, and `throw new X(...)` where `X` is `HttpException` or one of its built-in subclasses;
- **expressions:** literals, `undefined`, `NaN`, `Infinity`, template literals, parameters and locals, `process.env.NAME` (since M9: the environment the binary started with plus what [`@nestjs/config`](./packages#nestjs-config) assigned; writes and computed names are reported), property reads with a constant key, assignment (`=`, `+=`, `-=`), `++`/`--`, arithmetic, comparisons, `===`, `!==`, `&&`, `||`, `??`, `!`, `?:`, array and object literals (with spread), `String()`, `Number()`, `JSON.stringify()`, `Promise.resolve()`, `Promise.all()`, `console.log`/`info`/`debug`/`error`/`warn`, `Object.assign()`, `randomUUID()` of `node:crypto`;
- **classes:** `this.field`, `this.method()`, `this.provider.method()`, and `new X(...)` of the application's own non-provider classes (entities, DTOs);
- **arrays:** `push`, and `find`, `findIndex`, `filter` and `map` with an arrow function;
- **async:** `async` methods and `await`. A promise may only be awaited, returned, or passed to `Promise.resolve()`/`Promise.all()`; anywhere else it could be dropped while rejected, which crashes Node and which nest-ultrafast does not reproduce;
- **guards, interceptors and pipes:** also `context.switchToHttp().getRequest()`, `Reflector` lookups, `next.handle()` with `map`/`tap`, `Date.now()`, `parseInt(s, 10)`, `isNaN(x)` and arrays' `some`.

Since 0.4.0 (M10), each with V8's semantics in both build modes:

- **everyday syntax:** optional chaining (`a?.b`, `a?.[k]`, `a?.m()`), destructuring in `const`/`let`, `for...of` and parameters (with defaults and rest), parameter defaults, array spreads, `for`, `while`, `do...while`, `for...of` over arrays and strings with `break`/`continue`, `switch`, `typeof`, `instanceof`, `== null`;
- **errors:** `try`/`catch`/`finally` with JavaScript's order across `await`, and `throw new Error(message)` (and `TypeError`, `RangeError`, ...), answered with Nest's 500. A caught error can be thrown again, tested with `instanceof`, and read (`getStatus()`, `getResponse()`, `message`, `name`) where TypeScript knows it is an `HttpException`;
- **the module scope:** module-level `const`s (evaluated once at startup in Node's load order), `enum`s, the enums of `@nestjs/common`, and top-level functions;
- **class shape:** constructor bodies of providers and controllers, getters, static fields and methods, and inheritance between the application's classes (`super(...)`, `super.method()`);
- **Nest's `Logger`:** a field `logger = new Logger(X.name)` of a provider or controller and its `log`/`error`/`warn`/`debug`/`verbose`/`fatal` lines, with arguments typed as strings, numbers, booleans, `null` or `undefined`;
- **the request and the response** of `@Req()` and `@Res()` (see [`NU0003`](#nu0003)): the response only as the receiver of its methods, called as a statement (`res.status(201).json(value);`).

Since 0.5.0 (M11):

- **caught errors, exact or refused:** on any `catch` binding, `e.message`, `e.name`, `String(e)`, `` `${e}` ``, `e.toString()`, `e?.message`, and the binding as an argument of a `Logger` line (`this.logger.error('failed', e)`, `this.logger.error(e)`, and `e.stack` as the second of two arguments of `error()`) or of `console`. At run time the text is Node's for an `HttpException`, an error the application made and the errors of ported packages (jsonwebtoken's, passport's, `ConfigService.getOrThrow()`'s); for an error whose text V8 composes, the request answers a 500 and the log line says so ([known differences](./compatibility#behavior-that-is-not-reproduced)). Other properties (`e.code`), passing the binding to a function, storing it and `typeof e` are still reported;
- **names of built-in prototypes** read on a value typed `any` (`payload.sub`, `.at`, `.includes`): the property of a plain object, as in V8, or a 500 with a log line where V8 would give the prototype's function; names of `Object.prototype` (`toString`, `constructor`) are still reported;
- **factory parameters holding class instances:** `useFactory: (config: ConfigService) => ...` calls the methods of what `inject` gives it ([`NU0005`](#nu0005)).

```txt
error[NU0004]: `e.code` of a caught error is not supported: it can be thrown again (`throw e`), tested with `instanceof`, read with `message`, `name`, `String(e)`, `` `${e}` `` and `toString()` (and `getStatus()`, `getResponse()` where it is an HttpException), and printed by `console` and `Logger`; other uses (other properties, passing it to a function or storing it) are not supported yet
  --> src/errors.controller.ts:17:14
```

(From the test fixture `unsupported-exceptions`, at `6ddc6c5`.)

```txt
error[NU0004]: the `**` operator is not supported yet
  --> src/cats.controller.ts:27:21
error[NU0004]: `work` is async: its promise must be awaited or returned here
  --> src/jobs.service.ts:13:5
   = help: a promise can be awaited, returned (from an async method, a method typed to return a promise, or a route handler), or passed to `Promise.all([...])`/`Promise.resolve()`; a promise left alone may reject unhandled, which crashes Node and which nest-ultrafast does not reproduce (cron's `job.stop()` and `job.fireOnTick()`, whose promises never reject, may stand alone as a statement)
```

(The help line as the frontend of `5216f6b` writes it; since M17b it names cron's `stop()` and `fireOnTick()`.)

Property names that a JavaScript prototype provides (`toString`, `constructor`, `map`, `then`, ...; `length` is allowed) are rejected, because the runtime models own properties only.

**Top-level code of files other than the entry file** (since 0.15.0). Node runs every top-level statement of every file it loads; the binary runs the entry file's top level as code and, of the other files, only the module-level values translated code reads. The rest was silently not run before; now it is an `NU0004` at the statement or the call: every top-level statement other than declarations, imports, exports, types and expressions without an effect (`console.log()`, `process.env.X = ...`, a call of the application's function, `Logger.log()`, an IIFE, `if`/`for`/`try`, a mutation such as `Object.assign()` or `list.push()`, a package's call such as `dayjs.extend()`, a top-level `await`, a `throw`); an unread `const`, `let` or `var` whose computation calls the application's code, `console`, Nest's `Logger` or `process` (other than reads such as `cwd()`), calls a function where it is written, or assigns (an `export default` value and CommonJS's `module.exports = ...` the same way, so `export default registerAs(...)` still works); and `await` in a module-level value, which before ended `check` with an unlocated lowering error. Classes follow the same rule, the entry file's too, since Node runs their static parts when the class is defined: a static field that translated code does not read whose initializer has such an effect (`` `Plain.noted` is not supported yet: Node computes this static field when the class is defined, which calls `note()` of the application, ... ``), and a `static { }` block with a statement that has one (`` the static block of `Plain` is not supported yet ``); pure static fields (`static readonly X = 'x'`, `Reflector.createDecorator()`) and those translated code reads (computed like module-level values) work. A class expression inside a class's static parts (`static Inner = class { static { ... } }`) is checked too. A built-in call counts as an effect unless it changes nothing outside the value it returns: `String()`, `Math.max()`, `JSON.parse()`, `Object.keys()`, `map()`/`filter()`/`slice()`, `new Map()`, `path.join()`, `fileURLToPath()` and the like pass, and `push()`, `sort()`, `Object.assign()` or `map.set()` pass on a value the same computation made (`Object.assign({}, defaults)`, `[3, 1, 2].sort()`); `list.push(4)`, `Object.assign(defaults, ...)`, `Object.assign(process.env, ...)`, `Reflect.set()`, `promise.then()` are refused, and the callbacks of `map()`/`forEach()`/`reduce()` count as load-time code. A tagged template of the application's function (`` tag`x` ``) is its call. The methods, getters and setters of an object literal run when they are called, so `export const helpers = { hello() { console.log('hello') } }` passes. What runs when a class or `enum` is defined is refused the same way when it has an effect: the application's decorators (`` `@Handler()` is not supported yet: Node calls this decorator when `OnCreated` is defined, which calls `registry.push()`, ... ``), an `extends` expression, a computed member name and an `enum` member; decorators of packages, and the application's decorators that only return or apply them (`SetMetadata()`, `applyDecorators()`), work. Since `31fb6a2` the rule is a best-effort default-deny over the application's own code: such code is meant to pass only when every part of it is in an explicit list of forms without an effect (literals, reads, operators other than assignment, functions and classes that are only defined, pure built-ins, a package's calls, and, where a class or `enum` is defined, the application's functions and constructors whose own code has none), with the function a call or a decorator reaches found through TypeScript's symbols (aliases, destructuring, object literals, a callback's elements); anything else is refused, named when there is a reason and otherwise `` (the binary cannot tell that this has no effect) ``. So every assignment operator (`*=`, `??=`), `console.log` or `Object.assign` reached through an alias, destructuring or a callback's parameter, the application's decorator reached through an alias or applied by `applyDecorators()`, a package decorator's argument with an effect and a top-level `using` are refused too, which passed before. Since `51807df` so are the seven forms the candidate's third verification found the grammar taking as pure: `Object(x)` of an existing object, a write through a member of a local object (`o.s.a = 7` with `o = { s: shared }`), a reassigned `let`, a callback typed `any`, a built-in that calls a function later (`randomBytes(4, cb)`), `readFileSync()` with a writing flag and a dotted `namespace A.B { }`; and a decorator whose origin the binary cannot resolve (`@(decorators.get('c')!)`) is reported as such (`` the binary cannot tell where this decorator comes from ``), no longer as a package's. Since `61d7f90` an application's decorator is refused too when it can return a value Node puts in place of what it decorates (`` `@Wrap()` is not supported yet: Node defines the method `greet` of `Util` with the property descriptor this decorator can return (`({ ...d, value: () => 'wrapped' })`), and the binary does not run the application's decorators ``, and a class decorator returning a subclass; `applyDecorators()` hands such a result on from @nestjs/common 12.6.1, also when the application holds `applyDecorators` in a `const`, a destructuring or a conditional, since `af8ffbf`), and so are the defaults and computed keys of an unread value's destructuring pattern with an effect (`` `{ z = make() }` is not supported yet: Node destructures it when its file loads, running the default `make()` of its pattern when that member is `undefined`, ... ``); a decorator that returns nothing, `undefined`, `null` (reflect-metadata's `Reflect.decorate` ignores both), a call such as `Reflect.defineMetadata()` declared `void`, or (since `af8ffbf`) a call of the application's function that returns nothing, and a parameter decorator, work. A statement already refused by another check (dotenv's `NU0006`, a package's `NU0010`) is reported once, and in an application with other diagnostics an unread value that its code names waits until that code compiles (the code that reads it may be what was refused). Running those statements exactly, in Node's order, is a later milestone; until then what this rule does not see (a package's code, the application's code that JavaScript calls implicitly, such as a getter, a conversion or an iterator, and the forms the best-effort check still takes as pure) is a [known difference](./compatibility#behavior-that-is-not-reproduced). From the test `module_statements.rs`, at `22a6fca` (the next two at `193ec39`, the last two at `31fb6a2`):

```txt
error[NU0004]: the assignment to `process.env.MODE` at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet
  --> src/startup.ts:7:1
error[NU0004]: `counter` is not supported yet: Node computes it when its file loads, which creates `Counter` of the application, and the binary computes only the module-level values that translated code reads, which `counter` is not
  --> src/values.ts:10:17
error[NU0004]: `n` is not supported yet: Node computes it when its file loads, which calls `list.push()`, and the binary computes only the module-level values that translated code reads, which `n` is not
  --> src/values.ts:6:11
error[NU0004]: `@Handler()` is not supported yet: Node calls this decorator when `OnCreated` is defined, which calls `registry.push()`, and the binary does not run the code of the application's decorators: it reads the metadata of Nest's decorators and of those made with `SetMetadata()`, `applyDecorators()`, `createParamDecorator()` or `Reflector.createDecorator()`
  --> src/decorators.ts:43:1
error[NU0004]: `e` is not supported yet: Node computes it when its file loads, which can assign `process.env.MODE` (`??=`), and the binary computes only the module-level values that translated code reads, which `e` is not
  --> src/side.ts:6:12
error[NU0004]: `@Combo()` is not supported yet: Node calls this decorator when `F` is defined, which calls `registry.push()`, and the binary does not run the code of the application's decorators: it reads the metadata of Nest's decorators and of those made with `SetMetadata()`, `applyDecorators()`, `createParamDecorator()` or `Reflector.createDecorator()`
  --> src/handlers.ts:18:1
```

**Server-sent events** (M20, since 0.16.0). An `@Sse()` handler returns an Observable of RxJS built from `interval(ms)`, `timer(ms)`, `of(...values)`, `from(value)` or `EMPTY`, piped through `map`, `filter`, `take` and `tap` ([features](./features#sse)). Each other form is a diagnostic where it is written: another RxJS function or operator, a scheduler or a second argument of `interval()`/`timer()`, `timer()` of a `Date`, `from()` of a stream or another async iterable, a spread argument, and an Observable kept in a variable or used anywhere but as the handler's return value (NU0004); the options of `@Sse()` (`maxPendingDataLength`, which acts only on a client that stops reading) and interceptors on an `@Sse()` route, of the method, the controller or the application (NU0001); `@Res()` on one (NU0003). From `crates/nest-ultrafast-cli/tests/sse.rs`. Each carries the same help, shown here once:

```txt
error[NU0001]: the options of `@Sse()` are not supported yet
  --> src/app.module.ts:14:13
   = help: an `@Sse()` handler returns an Observable of RxJS built from `interval(ms)`, `timer(ms)`, `of(...values)`, `from(value)` or `EMPTY`, optionally with `.pipe(...)` and the operators `map`, `filter`, `take` and `tap`
error[NU0004]: only the RxJS operators `map(callback)`, `filter(callback)`, `take(count)` and `tap(callback)` are supported in an `@Sse()` handler yet
  --> src/app.module.ts:17:60
error[NU0004]: `interval()` takes one number of milliseconds here
  --> src/app.module.ts:19:55
error[NU0004]: `from()` takes one value here
  --> src/app.module.ts:23:64
error[NU0004]: an Observable is supported here only as the value the `@Sse()` handler returns
  --> src/app.module.ts:27:50
error[NU0003]: `@Res()` on an `@Sse()` route is not supported yet
  --> src/app.module.ts:29:5
error[NU0001]: an `@Sse()` route with `@UseInterceptors()` is not supported yet
  --> src/app.module.ts:30:3
```


## NU0005: unsupported module metadata or provider {#nu0005}

Modules are `@Module()` classes with `imports`, `providers`, `controllers` and `exports`; providers are `@Injectable()` classes, `APP_*` enhancers or custom providers; imports are modules or dynamic modules of the application (see [Modules](./overview/modules)).

```txt
error[NU0005]: dynamic modules of packages are not supported yet (`ScheduleModule.forRoot()`)
  --> src/app.module.ts:108:5
error[NU0005]: `durable` in a custom provider is not supported yet
  --> src/app.module.ts:7:62
```

(The first from `check` of the real app idenplane, whose `@nestjs/schedule` nest-ultrafast does not support yet; the second from the `unsupported` fixture of `crates/nest-ultrafast-cli/tests`.)

After resolving the modules, the build also reports what only the resolution can say, for example a value injected where the code calls methods (`useValue: mockService` for a class type). Since M11 a factory may take class instances: a parameter typed with a class (`(config: ConfigService) => ...`) gets the instance `inject` names and may call its methods; an instance given to a parameter the factory reads as a value, or a value given to one whose methods it calls, is reported here.

## NU0006: unsupported bootstrap {#nu0006}

The entry file (found the way `nest start` finds it, see [`NU0008`](#nu0008)) must declare a bootstrap function and call it once. Inside: `const app = await NestFactory.create(RootModule);`, optionally `app.useGlobalPipes/Guards/Interceptors(new X())`, `app.setGlobalPrefix(prefix, { exclude })`, `app.enableShutdownHooks()`, then `[await] app.listen(port)`. Statements after `await app.listen()` run once the server listens.

Since 0.3.0, the forms real apps use are supported too, each compared with real Nest 12.6.3 in both build modes by the difftest and by `difftest/startup.mjs` ([Verification](./verification#current-result)):

- **The function and the call**: `async function bootstrap()` or a `const` async arrow function, exported or imported from another file of the app; `bootstrap();`, `void bootstrap();`, `await bootstrap();` in an ES module, or `bootstrap().catch(handler)`. The handler may write `console` lines (`console.error`, `console.log`, ...), as Node writes them, and `Logger` lines, but not of the error: its message and stack are Node's text, so `console.error(err)` or `err.message` is `NU0006`. It may set `process.exitCode`, and must end with `process.exit()` or `process.exit(n)`; a failed start (a hook throws, a bad or taken port, a host that does not resolve, a throw after `listen()`) then exits with that status, as on Node.
- **`const`s** of literals, of `process.env` reads, of expressions over them and arrays of them, in the entry file, the bootstrap's file and the function.
- **The port**: a number, `process.env.NAME` (alone, `??` or `||` a default), inside `Number(...)` or `parseInt(..., 10)`, a `const` holding one, or a value of `ConfigService` (below), with Node's `server.listen()` rules. **The host**, `app.listen(port, host)`: a string, a `const`, `process.env.NAME` (alone, `??` or `||`) or a `ConfigService` value; `await app.getUrl()` is Nest's (`0.0.0.0` becomes `127.0.0.1`, `::` becomes `[::1]`).
- **`app.get()`** before `listen()`: `app.get(ConfigService)` (also with type arguments) with `get` and `getOrThrow` (nested keys, defaults, `{ infer: true }`), and `app.get(SomeService)` of a class the app provides, whose synchronous methods run on the instance the controllers get.
- **Nest's `Logger`**: `new Logger()` and `new Logger(context)` in the entry file or the bootstrap, their `log`/`error`/`warn`/`debug`/`verbose`/`fatal` lines and the static `Logger.*` ones; the `logger` option (an array of levels, `true`, `false`), `bufferLogs`, `app.useLogger(false | levels | new Logger(ctx))`, `app.flushLogs()` and `NEST_LOG_LEVEL`. The lines go to stderr in the binary's own form ([known differences](./compatibility#behavior-that-is-not-reproduced)).
- **CORS**: `app.enableCors()`, `app.enableCors(options)` and the `cors` option of `NestFactory.create()`, with the `cors` middleware's own semantics (2.8.6): `origin` as `'*'`, a string, `true` or an array of strings, `methods`, `allowedHeaders`/`headers`, `exposedHeaders`, `credentials`, `maxAge`, `preflightContinue`, `optionsSuccessStatus`, each known at build time.
- **Create options**: `abortOnError` and `bufferLogs` with either value (since M16, released in 0.10.0, `abortOnError` behaves as Nest's ExceptionsZone: a throw in `create()` or in a synchronous method of the application ends the start with status 1 and the buffered lines flushed, without the `.catch()` handler, or, under `false`, reaches the application; a `try` around a call the binary would refuse at startup under `false` is an `NU0006`); a global prefix computed at build time from literals and `const`s.
- **Since 0.18.0 (M23), a `main.ts` without a bootstrap function**: `const app = await NestFactory.create(...)` at the top level of the entry file, read by that file's own statements only; and a method called in place on what `app.get(X)` returns, `app.listen(app.get(ConfigService).get('PORT'))`. Of an instance the container made only methods can be called there: reading a property, taking it apart or passing it on is an `NU0006` (`` `name` of what `app.get(Svc)` returns is not supported yet: of an instance the container made, only methods can be called (`app.get(Svc).method()`) ``).

**Since 0.9.0 (M15), the bootstrap is application code.** A bootstrap the forms above do not describe is translated like any other code of the application (the subset of [`NU0004`](#nu0004)), and `app` is a value: the entry file's statements become one async function, `bootstrap()` and the functions it calls are ordinary functions, and `NestFactory.create()` and the methods of the application run where the code calls them. So a helper that takes `app`, `createApp()` returning it, `let app` assigned in a `try`, `if`, loops, `bootstrap().then(() => ...)`, `app.listen(port, host, callback)` with any value and CORS options computed at startup work; `useGlobal*()`, `setGlobalPrefix()` and `enableShutdownHooks()` stay fixed at build, and each such call must run exactly once, in source order, or the start fails naming it. Express's settings, body parsers, `rawBody` and `useStaticAssets()`, the application's own logger, and `app.use()` middleware with helmet and cookie-parser are supported too: [the full list](./compatibility#bootstrap). Diagnostics of bootstrap code are reported statement by statement.

What is still not supported is a diagnostic with its reason. A probe app (a copy of `difftest/apps/bootstrap-config` with this `main.ts`, at `4582fe2`; help lines left out):

```ts [src/main.ts]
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

```txt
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
```

`rawBody: true` is accepted since M15. Also diagnosed, each with its reason: a `.catch()` handler that does not end with `process.exit()`, HTTP adapters other than Express's (since 0.18.0, M23, also Fastify's, below), a second `NestFactory.create()`, Sentry and OpenTelemetry setup, undici's `setGlobalDispatcher()`, worker threads and cluster, `app.get(Logger)` (real Nest throws there too), a logger of another package (`useLogger(app.get(PinoLogger))`), a logger object as the `logger` option and the application's logger with `bufferLogs` in several modules (Nest's `InstanceLoader` order), a `ConsoleLogger` subclass, `useGlobalFilters()`, other Express settings, middleware of other packages (compression, express-rate-limit, morgan, pino), `next()` that is not the last thing a middleware does, a middleware a call returns, `httpsOptions` (the binary serves HTTP only), and, since M16, the Swagger setup forms the build cannot compute (arguments computed at startup, the document read or changed, function options; [Swagger setup](./packages#swagger-setup) itself is supported since M16, released in 0.10.0).

**Applications on Fastify** (M23, since 0.18.0; 0.17.2 refuses the adapter itself). `NestFactory.create(AppModule, new FastifyAdapter())` of [`@nestjs/platform-fastify`](./packages#nestjs-platform-fastify) is supported from Nest 12.6.2 on; what is reproduced only as Express answers is refused there. A probe app with a throttled `@Res()` route and an `@Sse()` route, whose `main.ts` calls `app.enableCors()` and `app.enableShutdownHooks()` (at `f15279f`; help lines left out):

```txt
error[NU0010]: `@nestjs/throttler` is not supported in an application on Fastify: its guard is reproduced on Express's request and response
  --> src/app.module.ts:2:49
error[NU0006]: `app.enableCors()` is not supported on Fastify: CORS is reproduced as the `cors` package of Express answers, not as @fastify/cors does
  --> src/main.ts:6:1
error[NU0006]: `app.enableShutdownHooks()` is not supported on Fastify: how Fastify closes its connections is not reproduced
  --> src/main.ts:7:1
error[NU0003]: `@Res()` is not supported on Fastify yet: what a handler does with Fastify's reply is not reproduced
  --> src/app.module.ts:10:7
error[NU0001]: `@Sse()` is not supported on Fastify yet
  --> src/app.module.ts:14:3
```

Also refused on Fastify, each with its reason: options of the adapter (``the option `logger` of `new FastifyAdapter()` is not supported yet: Fastify's defaults are reproduced``) and an adapter chosen when the application starts; `app.use()`, `app.register()`, `app.inject()`, `app.useBodyParser()` and `app.getHttpAdapter()`; the `cors`, `rawBody: true`, `bodyParser: false`, `forceCloseConnections: true` and `instrument` options of `NestFactory.create()`; a host of `app.listen()` that is not written there; `SwaggerModule` and file uploads; and the other packages reproduced on Express, however they are imported or re-exported. The whole list with its messages: [Applications on Fastify](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#applications-on-fastify).

**Env files outside `ConfigModule.forRoot()`** (since 0.15.0). The binary's `process.env` takes env files only from `ConfigModule.forRoot()` of [`@nestjs/config`](./packages#nestjs-config), which loads them before any code of the application. Any other load in a file Node runs is an `NU0006` at the import or the call, in any file and wherever it sits (top level, the bootstrap, constructors, field initializers, methods): `import 'dotenv/config'` and its `require()` or `import()`, dotenv's `config()`, `configDotenv()` and `populate()` through any import form, alias or re-export, `require('dotenv')` (untyped, so what is done with it cannot be followed), and the same loads of dotenv-expand, dotenv-flow and @dotenvx/dotenvx. Before, only `dotenv.config()` in the bootstrap was refused, and the rest was silently not run. Left alone, because Node's `process.env` does not change there: `import 'dotenv'`, type imports, `parse()` of a string, and files `node dist/main.js` never loads (a TypeORM CLI data source, seeds, tests). A probe app (`main.ts` with `import 'dotenv/config'`, a config file calling `dotenv.config()`, a provider's constructor calling `config` imported as `loadEnv`; at `cd85c83`):

```txt
error[NU0006]: `loadEnv()` (`config()` of dotenv) is not supported yet: it loads env files into `process.env`, and the binary does not run dotenv; env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application
  --> src/app.module.ts:8:5
error[NU0006]: `dotenv.config()` is not supported yet: it loads env files into `process.env`, and the binary does not run dotenv; env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application
  --> src/database.config.ts:3:1
error[NU0006]: `import 'dotenv/config'` is not supported yet: it loads env files into `process.env` when its file loads, and the binary does not run dotenv; env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application
  --> src/main.ts:1:1
```

**Standalone application contexts** (M19, since 0.16.0). `NestFactory.createApplicationContext()` is supported with `get()`, `select()`, `resolve()`, `init()`, `close()`, `useLogger()` and `flushLogs()` ([features](./features#standalone-context)); what the binary does not reproduce is an `NU0006` at the call or the option, each with its reason. A token or a module class that no module provides is no build error on a context: Nest throws its `UnknownElementException` or `UnknownModuleException` when the call runs, and so does the binary (on the HTTP application, whose `get()` the build resolves, an unprovided class stays the located [`NU0009`](#nu0009)). A probe app (`ctx.module.ts` with `CtxModule` importing a dynamic module's `const`, `loose.module.ts` with a dynamic module nothing imports; the test `standalone_context.rs`, at `82e1cab`; help lines left out):

```ts [src/main.ts]
import { NestFactory } from '@nestjs/core';
import { CtxModule, CtxService } from './ctx.module';
import { LOOSE, LooseModule } from './loose.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule);
  app.get(CtxService, { each: true });
  app.get(CtxService, { strict: Boolean(process.env.STRICT) });
  app.get(CtxModule);
  app.select(CtxModule, { abortOnError: false });
  app.select(LooseModule.register());
  app.select(LOOSE);
  await app.select(CtxModule).init();
  app.enableShutdownHooks();
  await app.close();
}
bootstrap();
```

```txt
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

Also diagnosed: the HTTP options, `instrument` and `forceConsole` of `createApplicationContext()`, a second context, module metadata or a package's module as the root, options of `get()` not written in place, `{ strict: true }` where the build cannot tell which context it runs on, `get()` of a string token whose provider is a class or an alias, `useLogger()`, `flushLogs()` and `close()` on a selected context, a `close()` whose promise is kept or read, and `init()`/`close()` through a value typed `INestApplicationContext` that is the HTTP application.

`NestFactory.create(RootModule, options)` reads its options one by one: `instrument: ObserveInstrument` of [`@nestjs/observe`](./packages#nestjs-observe) (as `nest new` writes it), the ones above, since M15 `bodyParser` and `rawBody` and since M20 `forceCloseConnections` with either value, and Nest's options given with Nest's default value, which change nothing (`autoFlushLogs: true`, `preview: false`, `return503OnClosing: false`, `snapshot: false`). Every other option or value is a diagnostic at the option, with its reason; from the test fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported-create-options` (at `4582fe2`):

```txt
error[NU0006]: `ObserveModule` of @nestjs/observe is not an instrument
  --> src/main.ts:6:17
error[NU0006]: a logger object as the `logger` option of `NestFactory.create()` is not supported: Nest then writes its `InstanceLoader` lines through it, one per module in the order its injector settles each module's promises, which nest-ultrafast does not reproduce; the option takes an array of log levels, `true` or `false` written here, and the application's own logger is supported from `app.useLogger(app.get(AppLogger))` on, after `NestFactory.create()`
  --> src/main.ts:9:5
error[NU0006]: `snapshot` of `NestFactory.create()` must be `true` or `false` here
  --> src/main.ts:10:15
error[NU0006]: `unknownOption` is not an option of `NestFactory.create()` that nest-ultrafast supports
  --> src/main.ts:11:5
```

## NU0007: unsupported class member {#nu0007}

A provider or controller may contain fields, methods, `@Inject()` properties and a constructor whose parameters are injected; since 0.4.0 (M10) also a constructor body, getters, static fields and methods, and it may extend classes of the application. A module class may only have static methods (its dynamic modules).

```txt
error[NU0007]: setters are not supported yet
  --> src/cats.service.ts:12:3
```

Also: extending a class of a package or a mixin other than `PassportStrategy()` and `AuthGuard()` of [`@nestjs/passport`](./packages#nestjs-passport) (`only a class of this application can be extended here`), replacing `getRequest()`, `getResponse()`, `getAuthenticateOptions()`, `logIn()` or `options` of `AuthGuard()`, decorated methods of a base class, injection decorators of packages (`@InjectRepository`), and services of packages without support.

## NU0008: project setup {#nu0008}

The application root cannot be loaded as a Nest project. Since 0.3.0, the frontend reads the tsconfig and the entry file the way `nest build` and `nest start` do:

- **nest-cli.json**: `nest-cli.json` or `.nest-cli.json` in the application directory; without one, a [Nest monorepo](https://docs.nestjs.com/cli/monorepo) workspace above it whose `projects` has the directory as `root` (`--app apps/admin` reads the `admin` project, as `nest build admin` does).
- **tsconfig**: `compilerOptions.tsConfigPath`, else the tsc builder's `configPath`, else `tsconfig.build.json`, else `tsconfig.json`. A solution-style tsconfig (`files: []` and `references`, as Nx writes) is not a program: the program is the first referenced project that holds the entry file, and only it is type-checked.
- **entry file**: `entryFile` and `sourceRoot` name a file of the build output (`nest start` runs `<outDir>/<sourceRoot>/<entryFile>.js`, else `<outDir>/<entryFile>.js`); the entry is the source file TypeScript compiles to it. Without such an output (no outDir, another builder), it is `<sourceRoot>/<entryFile>.ts`.

```txt
error[NU0008]: entry file src/backend/src/server.ts is not part of the TypeScript program
  --> src/backend/src/server.ts:1:1
   = help: check `sourceRoot`/`entryFile` in nest-cli.json and `include` in tsconfig; `nest start` runs dist/src/backend/src/server.js, else dist/backend/src/server.js, and no source file compiles to either
```

Other messages: `no tsconfig.json in the application root`, an entry that is not part of the program of any project a solution tsconfig references, a `tsConfigPath` that does not exist, and `cannot parse nest-cli.json`. On the [real-app corpus](./verification#the-real-app-corpus), the 3 apps that stopped here get past it now.

## NU0009: dependency injection that Nest rejects at startup {#nu0009}

Wiring that makes `NestFactory.create()` throw. The build resolves the modules with the runtime's own container and reports Nest's exception message word for word, at the source of the problem:

```txt
error[NU0009]: Nest cannot create the BModule instance.
The module at index [0] of the BModule "imports" array is undefined.
  --> src/b.module.ts:5:13
   = help: Potential causes:
           - A circular dependency between modules. Use forwardRef() to avoid it. Read more: https://docs.nestjs.com/fundamentals/circular-dependency
           - The module at index [0] is of type "undefined". Check your import statements and the type of the module.

           Scope [AppModule -> AModule]
```

| Fixture | Wiring | Nest's exception |
| --- | --- | --- |
| `missing-provider` | a dependency no visible module provides | `UnknownDependenciesException` |
| `not-exported` | provided by an imported module that does not export it | `UnknownDependenciesException` |
| `interface-token` | a parameter typed with an interface (its token is `Object`) | `UnknownDependenciesException` |
| `provider-cycle` | two providers that inject each other from two files | `UndefinedDependencyException` |
| `module-cycle` | two modules that import each other | `UndefinedModuleException` |
| `unknown-export` | an export the module neither provides nor imports | `UnknownExportException` |
| `provider-in-imports` | an `@Injectable()` class in `imports` | `InvalidClassModuleException` |
| `declared-later` | a dependency declared further down the same file | Node's `ReferenceError` |
| `unknown-token` | `@Inject('CONFIG')` that nothing provides | `UnknownDependenciesException` |
| `token-not-exported` | a token a dynamic module provides but does not export | `UnknownDependenciesException` |
| `factory-unknown-symbol` | a `useFactory` whose `inject` names a symbol nothing provides | `UnknownDependenciesException` |
| `unknown-export-token` | an exported string token the module does not provide | `UnknownExportException` |
| `property-token` | an `@Inject('PREFIX')` property nothing provides | `UnknownDependenciesException` |
| `existing-missing` | `useExisting` of a token nothing provides | `UnknownDependenciesException` |

`node difftest/wiring.mjs` compares these with what real Nest prints for every fixture.

## NU0010: unsupported package API or version {#nu0010}

For a [supported package](./packages), the build checks the **installed version** and the **API and its options** where the package is used. Each unsupported option is a diagnostic of its own, naming it.

```txt
error[NU0010]: `renderPath` is not supported yet: the fallback serves every path (`{*any}`)
  --> src/app.module.ts:11:7
error[NU0010]: `ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet
  --> src/app.module.ts:15:5
   = help: nest-ultrafast supports `ServeStaticModule.forRoot()` of @nestjs/serve-static
error[NU0010]: `stores` is not supported yet: nest-ultrafast reproduces the in-memory store of `register()` without stores
  --> src/app.module.ts:35:48
```

For `@nestjs/swagger` (M10, since 0.4.0), whose decorators run their arguments when the class is defined, and for the compiler plugins in `nest-cli.json`; from the test fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported-swagger` (at `56d7118`, 3 of its 11, `help` lines left out; since M16 its `@nestjs/swagger` plugin entry is accepted):

```txt
error[NU0010]: the compiler plugin `@nestjs/graphql` is not supported: with the tsc builder it rewrites the JavaScript that `nest build` emits, which the build does not reproduce
  --> nest-cli.json:7:17
error[NU0010]: `@ApiProperty()`: `CONFIG.docs!` could be `null` or `undefined` when this decorator runs: nest-ultrafast reads properties of enums, classes, namespace imports and object literal `const`s here
  --> src/cat.dto.ts:18:31
error[NU0010]: `@ApiTags()` takes tag names (strings) here: for an object, @nestjs/swagger reads `name` and warns about `parent` and `kind` when the class is defined
  --> src/cats.controller.ts:13:10
```

Every compiler plugin but `@nestjs/swagger`'s is diagnosed with the tsc or webpack builder, which runs it into the emitted JavaScript; since M16 the build emits the application with `@nestjs/swagger`'s plugin under the tsc builder as `nest build` does (under webpack or with tsconfig `paths` it stays `NU0010`); with the swc builder the plugin only writes `metadata.ts`, and the build accepts it.

Since 0.5.0 (M11) the swagger arguments may also read literal values through shorthand properties, spreads of object literals, array elements at a literal index, a regular expression's `source` and `flags`, `+` of primitives and spreads of array-literal `const`s ([packages](./packages#nestjs-swagger)). Their neighbours stay located; from the fixture `crates/nest-ultrafast-cli/tests/fixtures/swagger-values` (at `6ddc6c5`, three of its ten, `help` lines left out):

```txt
error[NU0010]: `@ApiProperty()`: `OPTIONS` is not a string, number or boolean: `+` takes only those here (it converts other values by calling their methods, or throws)
  --> src/rejected.dto.ts:20:45
error[NU0010]: `@ApiProperty()`: `...ROLE_SET` iterates a value that is not known to be an array when this decorator runs: nest-ultrafast spreads array literal `const`s here
  --> src/rejected.dto.ts:23:25
error[NU0010]: `@ApiProperty()`: `REGEX.UK_POSTCODE.global`: nest-ultrafast reads only `source` and `flags` of a regular expression here
  --> src/rejected.dto.ts:32:27
```

For [`@nestjs/passport`](./packages#nestjs-passport) (M11), from the fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported-passport` (at `6ddc6c5`, four of its eight, `help` lines left out):

```txt
error[NU0010]: `AuthGuard()` without a strategy name is not supported yet: name the strategy (`AuthGuard('jwt')`); the default strategy of `PassportModule.register()` is read per module when the guard is created
  --> src/app.module.ts:54:14
error[NU0010]: `AuthGuard([...])` with several strategies is not supported yet
  --> src/app.module.ts:60:24
error[NU0010]: `BaseStrategy` is not a strategy nest-ultrafast supports: it reads `Strategy` of passport-jwt and passport-local (other strategies, such as OAuth ones, are not supported yet)
  --> src/app.module.ts:7:54
error[NU0010]: `secretOrKeyProvider` is not supported yet: nest-ultrafast verifies tokens with `secretOrKey` (HMAC: HS256, HS384, HS512)
  --> src/app.module.ts:18:7
```

For `@nestjs/config` and `@nestjs/observe` (M9), among others:

```txt
error[NU0010]: `expandVariables` is not supported yet: nest-ultrafast reads env files without dotenv-expand
  --> src/app.module.ts:14:7
error[NU0010]: injecting `KEY` of @nestjs/config is not supported yet
  --> src/cats/cats.controller.ts:7:63
   = help: nest-ultrafast injects `ConfigService` of @nestjs/config
error[NU0010]: `appKey` is not the placeholder 'YOUR_APP_KEY' of `nest new`: with a real key Observe sends telemetry, which nest-ultrafast does not reproduce
  --> src/app.module.ts:25:15
error[NU0010]: `endpoint` configures what Observe sends, and nest-ultrafast does not send telemetry: it reproduces Observe unconnected only
  --> src/app.module.ts:28:7
```

For `@nestjs/schedule` and `@nestjs/throttler` (M17): copies of the difftest apps `schedule` (a date that never comes, a zone cron does not know) and `throttler` (a storage and `skipIf`), at `8edcd0e`, help lines left out. What cron rejects is quoted with cron's own message, since Node's start would end with it:

```txt
error[NU0010]: `@Cron("0 0 30 2 *")` fails when Nest mounts the job, which ends its start: CronError: Something went wrong. No execution date was found in the next 8 years. ...
  --> src/jobs.service.ts:28:9
error[NU0010]: `@Cron("* * * * *")` fails when Nest mounts the job, which ends its start: CronError: Invalid timezone.
  --> src/jobs.service.ts:31:9
error[NU0010]: `storage` replaces ThrottlerModule's in-memory `ThrottlerStorageService`: nest-ultrafast reproduces the in-memory storage only (a Redis storage keeps its counts in a server it does not reach)
  --> src/app.module.ts:13:61
error[NU0010]: `skipIf` is not supported yet: it is a function the guard calls with the `ExecutionContext`; override `shouldSkip()` in a class that extends `ThrottlerGuard`
  --> src/app.module.ts:13:81
```

For jobs made at run time and Node's timers (M17b, since 0.14.0): a copy of the difftest app `schedule-dynamic` with a controller added (a function as `onComplete`, luxon's `toFormat()`, an argument after a timer's delay, an interval that clears itself through the variable it is being assigned to), at `5216f6b`, help lines left out; another cron release is refused as `cron 4.3.5 is installed; nest-ultrafast supports 4.4.0, 4.4.1, 4.4.2`:

```txt
error[NU0010]: `onComplete` of `new CronJob()` is not supported yet: write `null` or `undefined` there, or leave it out
  --> src/probe.controller.ts:11:54
error[NU0010]: `toFormat()` of `DateTime` (luxon) is not supported yet
  --> src/probe.controller.ts:17:53
error[NU0004]: arguments of `setTimeout()` after the delay (passed on to the callback) are not supported yet: read those values in the arrow function instead
  --> src/probe.controller.ts:22:31
error[NU0004]: `t` is read by a function made while its own declaration is computed: the function copies the variables it reads when it is made, and `t` has no value yet then (V8 reads it when the function runs); store it where the function reads it when it runs, such as a field (`this.timer = setTimeout(...)`)
  --> src/probe.controller.ts:28:47
```

For zod and valibot schemas of Nest's Standard Schema pipe and serializer (M21, since 0.17.0): from the test `crates/nest-ultrafast-cli/tests/standard_schema.rs` (four of its refusals, `help` lines left out). A schema is read at build time from the top-level `const` the `schema` option names, so a builder or a method outside the subset is refused at the call, and a schema that is not such a `const` at the option (`NU0003`); `StandardSchemaValidationPipe` options other than `transform`, `validateCustomDecorators`, `errorHttpStatusCode` and `maxErrorMessagesLength`, and `@SerializeOptions()` options other than `schema`, are `NU0001`:

```txt
error[NU0010]: `.email()` of a zod schema is not supported yet (supported: .int(), .min(n), .max(n) of z.number(); .min(n), .max(n) of z.string() and z.array(); .optional(), .nullable())
  --> src/app.module.ts:3:22
error[NU0010]: `z.config` of zod changes how every schema answers (its messages, its locale): it is not supported
  --> src/app.module.ts:3:1
error[NU0010]: `v.minLength(2)` in `v.pipe()` is not supported yet (supported: `v.transform(arrow function)`)
  --> src/app.module.ts:7:30
error[NU0003]: `L` must name a top-level `const` initialized with the schema (read at build time): a `let`, a destructured or a nested declaration is not supported
  --> src/app.module.ts:14:21
```

For server-side views (M22, since 0.17.0): from the test `crates/nest-ultrafast-cli/tests/views.rs` (four of its refusals, `help` lines left out). The build parses the views its `@Render()` routes name, and the default layout, with the application's own handlebars, and reports what is outside the subset in the template; the bootstrap's calls are `NU0006`, and `@Render()` with a name that is no string literal, with `@Res()` or without a view engine is `NU0001`:

```txt
error[NU0010]: not supported in a view yet: a partial (`{{> header}}`)
  --> views/partial.hbs:2:3
error[NU0010]: not supported in a view yet: a call of the helper `format` with arguments
  --> views/helper.hbs:1:3
error[NU0010]: not supported in a view yet: a block of `with` (only `if`, `unless` and `each` are supported)
  --> views/with.hbs:2:1
error[NU0006]: `app.setViewEngine()` takes 'hbs' here: the view engine `ejs` is not supported
  --> src/main.ts:7:21
```

**The installed version.** Each supported package, the packages it runs, and Nest core accept the version they were difftested against up to the next major (for a 0.x package, the next minor); a newer version inside that range is difftested daily by the [drift workflow](./verification#the-drift-workflow). Anything older, a next major or a prerelease fails where it is used: a package at its call, Nest core (`@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express`, `express`, `rxjs`) at `NestFactory.create()`, class-validator and class-transformer at `new ValidationPipe()` (class-transformer also at `ClassSerializerInterceptor`). The ranges: [packages](./packages#version-policy), [Nest core](./compatibility#what-the-behavior-is-compared-against). From test apps with one installed `package.json` changed, each the only error of its app (the `help` lines left out; the `@nestjs/core` and express lines with the ranges of `5a21bc4`, M18):

```txt
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0
  --> src/app.module.ts:4:21
error[NU0010]: @nestjs/core 13.0.0 is installed; nest-ultrafast supports >=12.0.0 <13.0.0
  --> src/main.ts:5:21
error[NU0010]: @nestjs/core runs express 6.0.0, which nest-ultrafast does not reproduce: it supports express >=5.2.1 <6.0.0
  --> src/main.ts:5:21
error[NU0010]: @nestjs/common runs class-validator 0.14.1, which nest-ultrafast does not reproduce: it supports class-validator >=0.15.1 <0.16.0
  --> src/main.ts:7:22
```

**A release before a fix.** Inside a range, a form that an older installed release answers differently, and that the binary does not reproduce for it, is refused naming both releases and the fix (since M16; for Nest core below 12.5.0 since M18, released in 0.13.0): `@nestjs/platform-express 12.4.2, before 12.5.0,` and the like. From the test `crates/nest-ultrafast-cli/tests/floor_refusals.rs` (the packages' versions faked as 12.4.2):

```txt
error[NU0010]: `FileInterceptor()` of @nestjs/platform-express 12.4.2, before 12.5.0, answers file uploads with other error messages and limits (Nest's multer interceptors changed up to 12.5.0, and it runs multer 2.2.0 to 2.4.0 before 12.3.0), which nest-ultrafast does not reproduce: update @nestjs/platform-express to 12.5.0 or later
```

Every such release, with what it changed: [the table](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix).

What would connect `@nestjs/observe` can also come from the environment, which the build cannot see: unless `enabled: false`, the binary stops before it listens, with exit status 1, when `OBSERVE_APP_KEY` or `OBSERVE_APP_SECRET` holds a key or `OBSERVE_ENDPOINT` is set (`nest-ultrafast: the environment configures @nestjs/observe to connect and send telemetry (appKey is taken from OBSERVE_APP_KEY, which is a key), ...`). The values are never printed.

## NU0011: no lowering yet {#nu0011}

Both backends build from one lowered program (LIR, see [How it works](./how-it-works#engine-mode)): the engine (`nest-ultrafast build`, the default) runs it, and the native build (`nest-ultrafast build --native`) prints Rust from it. What the lowering cannot express fails the build, at the construct, whichever backend was asked for: a build never leaves code out, and never falls back to the other backend on its own. The construct still has to pass every other check first, so a program with other diagnostics reports those.

The lowering covers everything the translator supports: guards, interceptors and pipes (with `ExecutionContext`, `Reflector`, `request.query`, `next.handle()` and RxJS `pipe()`), `APP_*` providers, classes created with `new`, and the supported packages. What is left are constructs LIR has no instruction for, reported at the method: an arrow function used as a value, a callback that is not an arrow function, a call of a method that takes an `ExecutionContext` or a `CallHandler`, and a package module whose middleware the lowering cannot describe (at the module call).

```txt
error[NU0011]: an arrow function used as a value is not supported yet
  --> src/cats.controller.ts:15:3
   = help: nest-ultrafast lowers an application once for both backends (the native build and `--engine`), and this has no lowering yet
```

::: info Not reached by any app today
The frontend already rejects the first three constructs in applications (`NU0004`), and every supported package describes its middleware, so no difftest app reaches `NU0011`; the translator's tests cover it on hand-written IR. It guards against a gap between the layers.
:::

The help line still calls engine mode `--engine`, the flag it had before M7, which is still accepted.

Problems with the engine binary itself (missing, another LIR version, not an engine) are build errors without a code, since they are not about the application's source. They come after the application's own diagnostics, and a missing engine names the ways out:

```txt
error: cannot find the nest-ultrafast engine at <checkout>/target/release/nest-ultrafast-engine: build it with `cargo build --release -p nest-ultrafast-engine`, or set NEST_ULTRAFAST_ENGINE to an engine binary (or build with `--native`, which compiles the application with cargo instead)
```

A `--native` build on a machine without cargo stops with ``cannot run `cargo`: Rust (cargo) is needed only for `--native` builds; install it (https://rustup.rs) or build without `--native` (engine mode needs no Rust)``.

## Reporting a diagnostic {#reporting-a-diagnostic}

A diagnostic marks a gap in nest-ultrafast, and a report tells us which gaps real applications hit first. Since 0.11.1, a failing `check` or `build` prints, after its summary line, a link to the [Unsupported API or construct](https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml) issue form with the fields already filled in. Real output, from a copy of the test fixture `unsupported-packages` with one module line (the application path shortened):

```txt
error[NU0010]: `ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet
  --> src/app.module.ts:7:5
   = help: nest-ultrafast supports `ServeStaticModule.forRoot()` of @nestjs/serve-static
error: could not translate /path/to/app (1 error)
note: report what nest-ultrafast does not support yet in one click: each link opens a prefilled issue form with the diagnostic and its source line (review it before you submit)
  NU0010 src/app.module.ts:7:5: https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml&code=NU0010&location=src%2Fapp.module.ts%3A7%3A5&package=%40nestjs%2Fserve-static%2012.1.1&environment=nest-ultrafast%3A%200.17.0%0A%40nestjs%2Fcore%3A%2012.6.3%0ANode.js%3A%20v26.13.0%0AOS%3A%20macos%20aarch64&message=%60ServeStaticModule.forRootAsync%28%29%60%20of%20%40nestjs%2Fserve-static%20is%20not%20supported%20yet&title=NU0010%3A%20%60ServeStaticModule.forRootAsync%28%29%60%20of%20%40nestjs%2Fserve-static%20is%20not%20supported%20yet&snippet=ServeStaticModule.forRootAsync%28%7B%20useFactory%3A%20%28%29%20%3D%3E%20%5B%5D%20%7D%29%2C
```

| Field | Filled in from |
| --- | --- |
| Diagnostic code, location, message | the diagnostic (the issue title is the code and the message) |
| Package and version | the package the message names, with its installed version; left empty when the message names none |
| Sample code | the line the location points at, read from the application's file and trimmed; cut with `…` if the link would pass about 8 KB |
| Environment | the versions of nest-ultrafast, the application's `@nestjs/core` and `node`, and the operating system |

- **Which diagnostics.** Every code but `NU0000` and `NU0009`: a TypeScript error is reported by `tsc` too, and the wiring errors are the ones real Nest stops with at startup, so both are for the application to fix. If the application's own `tsc` passes and nest-ultrafast still reports `NU0000`, open the form yourself.
- **How many.** One link per distinct code and message, at most three, in the order printed; a line counts the rest. For an application with many diagnostics, attach the output of `npx nest-ultrafast check --json` (every diagnostic, without source lines) to the issue.
- **What leaves your machine.** Nothing, until you submit the form. The link carries one line of your source and the message: review the form and remove secrets and private code first. `check --json` prints no links.

A binary that builds and then answers a request differently from Nest is a different, more serious bug: report it with the [Different from NestJS](https://github.com/junjuny0227/nest-ultrafast/issues/new?template=difference.yml) form. Questions go to [Discussions](https://github.com/junjuny0227/nest-ultrafast/discussions/categories/q-a). See also [Contributing: reporting a problem](./contributing#reporting-a-problem).

## Machine-readable output: `check --json` {#machine-readable-output}

Since 0.3.0, `nest-ultrafast check --json` prints the outcome as one JSON document on stdout instead of text on stderr, with the same exit status and nothing on stderr. A supported app gives `"status":"supported"` with its counts and the supported packages it uses; an unsupported one gives `"status":"unsupported"`, the `stage` that reported it (`frontend`, `wiring` or `lowering`) and every diagnostic with `code`, `message`, `file`, `line`, `column`, and `help` when there is one; a usage or environment problem gives `"status":"error"` and the message. Real output of a CLI built from `main` at `4582fe2` (M15, macOS arm64, 2026-12-17); the unsupported line holds all 9 diagnostics of the test fixture, two shown here, with the help text cut:

```bash
$ nest-ultrafast check --json --app difftest/apps/bootstrap          # exit 0
{"status":"supported","modules":3,"controllers":8,"providers":3,"routes":26,"packages":[]}
$ nest-ultrafast check --json --app crates/nest-ultrafast-cli/tests/fixtures/unsupported   # exit 1
{"status":"unsupported","stage":"frontend","diagnostics":[{"code":"NU0006","message":"`app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet","file":"src/main.ts","line":6,"column":3,"help":"the application `NestFactory.create()` returns is a value: ..."},{"code":"NU0004","message":"`this.cats` is an injected provider: only its methods can be called (`this.cats.method()`)","file":"src/cats.controller.ts","line":10,"column":12,"help":"..."}, ...]}
$ nest-ultrafast check --json --app /nonexistent-dir                  # exit 2
{"status":"error","error":"no application at /nonexistent-dir: No such file or directory (os error 2)"}
```

The [real-app corpus](./verification#the-real-app-corpus) reads this output for every app.

## Installation and command-line errors {#installation-and-command-line-errors}

Errors about the installation or the command line have no code either; they are one `error:` line, and nothing is written. `check` exits 0 when the application is supported, 1 with the same diagnostics a build prints, and 2 when it cannot look at the application. The most common ones:

```txt
error: `--native` compiles the application against the Rust sources of the runtime crate, which the npm package does not ship: build without `--native` (no Rust needed), or from a checkout of https://github.com/junjuny0227/nest-ultrafast (`cargo run --release -p nest-ultrafast-cli -- build --native --app <dir>`), or set NEST_ULTRAFAST_RUNTIME to that checkout's crates/nest-ultrafast-runtime
error: `--target linux-x64-musl` needs the linux-x64-musl engine, which is in the @nest-ultrafast/linux-x64-musl package, and that is not installed (npm installs only this machine's): install it with `npm i --no-save --force @nest-ultrafast/linux-x64-musl@0.1.0` (npm refuses a package for another platform without `--force`; `--no-save` keeps it out of package.json, where every later `npm install` would need `--force` too), or set NEST_ULTRAFAST_ENGINE to a linux-x64-musl engine
```

The npm launcher's own errors (Windows, a platform without a package, the platform package not installed) start with `nest-ultrafast:` and exit 2; see [Platforms](./deployment#platforms). Every message is listed in [docs/diagnostics.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#installation-check-and---target-errors).

## Requests the build cannot see {#requests-the-build-cannot-see}

Diagnostics cover the source code. A few kinds of *request* need parsing that nest-ultrafast does not implement yet. The binary answers them with `500 {"statusCode":500,"message":"Internal server error"}` and writes the reason to stderr instead of guessing. They are listed under [Known differences](./compatibility#requests-the-binary-answers-with-a-500).

The complete reference, with every message of every code, is [docs/diagnostics.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md) in the repository.
