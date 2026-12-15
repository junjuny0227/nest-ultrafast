---
title: Controllers
description: Which NestJS controller features nest-ultrafast translates, and which ones fail the build.
---

# Controllers

A controller's routes are the part of a Nest application that is observable on the wire, so they are translated as Express 5 and Nest would register and answer them: the same paths, the same order, the same status codes, headers and bodies.

## Routing

`@Controller()` with an optional path prefix, and the route decorators `@Get`, `@Post`, `@Put`, `@Patch` and `@Delete`, with or without a path. Sync and `async` handlers both work.

```ts [difftest/apps/params/src/users.controller.ts]
@Delete(':id')
@HttpCode(204)
remove(@Param('id', new ParseIntPipe()) id: number) {
  if (id === 0) {
    throw new NotFoundException(`User ${id} not found`);
  }
  return { removed: id };
}
```

The translator applies Nest's rules, which need no JavaScript evaluation:

- **Path joining**, as Nest's route path factory does it: every part gets a leading slash, empty segments disappear, and the result is never empty (`'/items/' + '/one/'` is `/items/one`).
- **Matching**, as Express 5 does it: case-insensitive, one optional trailing slash, the raw path compared and parameters percent-decoded with `decodeURIComponent`. A parameter that does not decode is a 400, even for a route of another method, as in Express.
- **Registration order**: module by module, controller by controller (in `controllers` array order), method by method. Express uses the first route that matches, so this order is observable: in the hello-world app, a second `@Get('count')` is unreachable, as on Node.

::: tip
A route path is a single string literal. Each `/`-separated segment is literal text or a whole-segment parameter such as `:id`. That covers what the tested applications use; wildcards and optional groups are the next step (see below).
:::

## Request input

| Decorator | Reads | Notes |
| --- | --- | --- |
| `@Param()` / `@Param('id')` | route parameters | percent-decoded like Express |
| `@Query()` / `@Query('page')` | the query string | parsed like Express 5 (`querystring`): repeated keys become arrays, `+` is a space |
| `@Body()` / `@Body('name')` | the request body | Nest's default JSON and urlencoded parsers, including the 400 for malformed JSON and the 100kb limit |
| `@Headers()` / `@Headers('x-token')` | request headers | case-insensitive, with Node's rules for repeated headers |
| `@Req()` / `@Request()` (M10) | the request object | `method`, `url`, `originalUrl`, `path`, `headers`, `params`, `query`, `body`, `get(name)`, and what guards set (`req.user`) |
| `@Res()` / `@Response()` (M10) | the response object | with `{ passthrough: true }` for the status, headers and cookies; without it the handler sends (`json`, `send`, `end`, `redirect`, `sendStatus`) with Express 5's semantics |
| a decorator made with `createParamDecorator()` (M10) | what its factory returns | run per request after the guards and interceptors, with pipes |

`@Param`, `@Query` and `@Body` may take pipes: `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`, `ParseUUIDPipe` (M10), `ValidationPipe` or a pipe class of the application; a parameter may have a default value or a destructuring pattern (M10). The M10 forms are on `main`, not released yet. See [Pipes](./pipes).

## Status code and headers

- The status is the `@HttpCode()` argument (a number or an `HttpStatus` member), else 201 for `POST` and 200 for everything else.
- `@Header(name, value)` takes two string literals. Decorators apply bottom-up, so the topmost of two `@Header`s for the same name wins. Nest sets the status and these headers before the pipes run, so they stay on a 400 from a pipe.
- The response is sent with Express's `res.send` semantics: `X-Powered-By: Express`, `text/html; charset=utf-8` for text and `application/json; charset=utf-8` for JSON, `Content-Length`, the weak `ETag`, `304` for a fresh `If-None-Match`, `HEAD` from the `GET` route, and no body on `204`.

## Handler bodies

Handler bodies are compiled to Rust over a runtime value type that keeps JavaScript's semantics. The supported subset covers `const`/`let`, `if`/`else`, `return`, `throw new NotFoundException(...)` (and `HttpException` and its other built-in subclasses), literals and template literals, property reads and assignments, arithmetic and comparisons, `===`, `!==`, `&&`, `||`, `??`, `!`, `?:`, object spread, `this.field`, `this.method()`, `this.provider.method()`, `async`/`await`, `push`/`find`/`findIndex`/`filter`/`map` with arrow functions, `String()`, `Number()`, `JSON.stringify()`, `Promise.resolve()`, `Promise.all()` and `console.log()`; since M10 (on `main`) also optional chaining, destructuring, loops, `switch`, `typeof`/`instanceof`, `try`/`catch`/`finally`, `throw new Error()`, module-level `const`s, enums and functions, and `this.logger` lines. The full list is under [NU0004](../diagnostics#nu0004).

## What fails the build

| Construct | Code |
| --- | --- |
| `@Next()`, a handler parameter without a decorator, a rest parameter | [NU0003](../diagnostics#nu0003) |
| `@Redirect()` and any other decorator not listed above; more than one route decorator on a handler | [NU0001](../diagnostics#nu0001) |
| `@Header('Content-Type', ...)` and the other headers Express sets itself | [NU0001](../diagnostics#nu0001) |
| Wildcards (`*rest`), optional parts (`{/:id}`), parameters inside a segment (`:id.json`), an array of paths | [NU0002](../diagnostics#nu0002) |
| `.then()`, `new Promise()` (except a `setTimeout` delay), `for...in`, labels, regular expression literals, methods of strings, arrays (other than `push`/`find`/`findIndex`/`filter`/`map`), `Map`/`Set` and `Date`, `res.sendFile()`/`render()` and the response object as a value | [NU0004](../diagnostics#nu0004) |

::: warning Requests the build cannot see
A few kinds of *request* are not parsed yet: urlencoded bodies with bracket keys (`a[b]=c`), compressed request bodies (`Content-Encoding: gzip`, ...) and JSON in a UTF-16 or UTF-32 charset. The binary does not guess: it answers `500` and writes the reason to stderr, where real Nest would answer normally. See [Known differences](../compatibility).
:::
