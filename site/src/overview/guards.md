---
title: Guards
description: Which NestJS guard features nest-ultrafast translates, and which ones fail the build.
---

# Guards

Guards are classes implementing `CanActivate`, sync or `async`, run first in Nest's router execution context: global guards (`app.useGlobalGuards()`, then `APP_GUARD` providers), then the controller's `@UseGuards`, then the method's, one after another. A `false` result stops the loop; anything else is awaited before the next guard. A falsy result is Nest's 403:

```txt
{"message":"Forbidden resource","error":"Forbidden","statusCode":403}
```

A guard that throws answers with that exception, for example an `UnauthorizedException`.

## Reading the request and metadata

```ts [difftest/apps/pipeline/src/common/roles.guard.ts]
@Injectable()
export class RolesGuard implements CanActivate {
  constructor(
    private readonly reflector: Reflector,
    private readonly trace: TraceService,
  ) {}

  canActivate(context: ExecutionContext): boolean {
    const roles = this.reflector.getAllAndOverride(Roles, [context.getHandler(), context.getClass()]);
    this.trace.add(`guard:roles ${context.getClass().name}.${context.getHandler().name}`);
    if (!roles) {
      return true;
    }
    const request = context.switchToHttp().getRequest();
    const user = request.user;
    const hasRole = () => user.roles.some((role: string) => !!roles.find((item) => item === role));
    return user && user.roles && hasRole();
  }
}
```

- `context.switchToHttp().getRequest()`, whose properties are read and written like an object's (`request.user = ...`, `request.headers['x-role']`, `request.query`, `request.method`, `request.url`).
- `context.getHandler()` and `context.getClass()`, passed to an injected `Reflector` or read for `.name`.
- `Reflector`'s `get`, `getAllAndOverride` and `getAllAndMerge`, with a string key or a decorator made by `Reflector.createDecorator()`.
- Metadata from `@SetMetadata(key, value)` with a string-literal (or `const`) key, from `Reflector.createDecorator()` decorators (`@Roles(['admin'])`), and from functions of the application that return `SetMetadata(key, parameter)`:

```ts [difftest/apps/pipeline/src/common/metadata.ts]
export const Roles = Reflector.createDecorator<string[]>();
export const Public = () => SetMetadata('isPublic', true);
export const Tags = (...tags: string[]) => SetMetadata('tags', tags);
```

Guards named by class (`@UseGuards(RolesGuard)`, `APP_GUARD` with `useClass`) are created by the container with their dependencies; `new X()` instances are created once at startup.

## What fails the build

| Construct | Code |
| --- | --- |
| `ExecutionContext` methods other than the ones above (`context.getType()`, `switchToRpc()`, ...) | [NU0004](../diagnostics#nu0004) |
| A guard that is not a class of the application, or `new X(...)` with constructor arguments | [NU0001](../diagnostics#nu0001) |
| A metadata key that is not a string literal or a `const` string | [NU0001](../diagnostics#nu0001) |
| `APP_GUARD` with anything but one `useClass` or `useValue: new X()` | [NU0005](../diagnostics#nu0005) |

::: tip
The order guards, interceptors and pipes run in is checked against real Nest: `difftest/apps/pipeline` records what ran through a trace service and the cases read it back. See [Verification](../verification).
:::
