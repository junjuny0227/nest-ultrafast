---
title: Exception filters
description: How nest-ultrafast answers exceptions like Nest's built-in exception layer, and why custom exception filters fail the build today.
---

# Exception filters

Nest's **built-in exception layer** is reproduced: every exception that leaves a handler, a guard, an interceptor or a pipe is answered the way `BaseExceptionFilter` answers it. **Custom exception filters are not translated yet**; they are on the [Roadmap](../roadmap#next). The exception is a WebSocket gateway: on `main` (M24, not released) `@UseFilters()` works around its messages ([gateways](../compatibility#gateways)). Since 0.4.0 (M10), application code can catch errors itself with `try`/`catch`/`finally`.

## The built-in exception layer

`throw new NotFoundException(...)`, `HttpException` and its other built-in subclasses in `@nestjs/common` (`BadRequestException`, `ConflictException`, ...) carry their status and default description (`NotFoundException` is 404, `"Not Found"`). The body is `HttpException.createBody`, with Nest's key order:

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

```txt
DELETE /users/0  →  404
{"message":"User 0 not found","error":"Not Found","statusCode":404}
```

- An object passed as the response is sent as is.
- Anything else that is thrown, for example a `TypeError` from translated code (`Cannot read properties of undefined (reading 'x')`), is Nest's 500: `{"statusCode":500,"message":"Internal server error"}`.
- A rejected promise, before or after an `await`, becomes the same reply as a synchronous throw.
- `HttpException`'s status must be a number between 200 and 599 or an `HttpStatus` member.

The difftest covers every kind of exception body: no message, a message, a description, an object, an array, options, `HttpException`, an empty message, and a `TypeError` as a 500.

## What fails the build

| Construct | Code |
| --- | --- |
| `@UseFilters(...)` on a controller or handler | [NU0001](../diagnostics#nu0001) |
| `APP_FILTER` providers | [NU0005](../diagnostics#nu0005) |
| `app.useGlobalFilters(...)` and the other bootstrap calls not listed under NU0006 | [NU0006](../diagnostics#nu0006) |
| `throw` of anything but `new <HttpException class>(...)`, `new Error(message)` and its six standard subclasses, or a caught error (`throw 'text'`, an application class that `extends Error`); other properties of a caught error (`err.code`), passing it to a function or storing it (since 0.5.0, `err.message`, `err.name`, `String(err)` and printing it with a `Logger` or `console` are read exactly or refused at run time) | [NU0004](../diagnostics#nu0004) |

```txt
error[NU0001]: `@UseFilters` is not supported yet
  --> src/cats.controller.ts:7:1
```

::: tip
Express-level errors also follow Nest: a malformed JSON body is the body parser's 400 with V8's message, a parameter that does not percent-decode is a 400, and an unmatched route is Nest's `Cannot GET /x` 404 (or Express's HTML 404 page outside a global prefix, as on the real app).
:::
