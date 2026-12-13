---
title: Interceptors
description: Which NestJS interceptor features nest-ultrafast translates, and which ones fail the build.
---

# Interceptors

Interceptors are classes implementing `NestInterceptor`, with `intercept(context, next)` sync or `async`, at every level: `app.useGlobalInterceptors()`, `APP_INTERCEPTOR`, and `@UseInterceptors` on controllers and handlers.

The order is Nest's: guards, then interceptors before `next.handle()` (global, class, method), then pipes, the handler, and the interceptors after it, innermost first.

```ts [difftest/apps/pipeline/src/common/envelope.interceptor.ts]
import { CallHandler, ExecutionContext, Injectable, NestInterceptor } from '@nestjs/common';
import { Observable } from 'rxjs';
import { map, tap } from 'rxjs/operators';

@Injectable()
export class EnvelopeInterceptor implements NestInterceptor {
  intercept(context: ExecutionContext, next: CallHandler): Observable<unknown> {
    const request = context.switchToHttp().getRequest();
    const started = Date.now();
    return next.handle().pipe(
      tap(() => console.log(`${context.getClass().name}.${context.getHandler().name} took ${Date.now() - started}ms`)),
      map((body) => (request.headers['x-envelope'] === 'on' ? { envelope: body } : body)),
    );
  }
}
```

## The Observable

`intercept()` returns `next.handle()` as is, or `next.handle().pipe(...)` with the RxJS operators `map` and `tap` (from `rxjs` or `rxjs/operators`). In Nest that stream is always cold and single-valued, so the runtime models it as a function that subscribes and returns a promise of the one value; `map` and `tap` run at the same microtask as RxJS calls them, and an error skips them as it skips RxJS's `next` callbacks. `Date.now()` is available for timing.

## Built-in and package interceptors

- `ClassSerializerInterceptor` of `@nestjs/common` with its default options, over the application's entities with class-transformer's `@Exclude()`, `@Expose()` (fields and getters) and `@Transform()`.
- `CacheInterceptor` of `@nestjs/cache-manager`, by class. See [Packages](../packages#nestjs-cache-manager).

## What fails the build

| Construct | Code |
| --- | --- |
| Other RxJS operators (`catchError`, `timeout`, `switchMap`, ...), `of()`/`from()`, subscribing by hand, storing an Observable | [NU0004](../diagnostics#nu0004) |
| `ExecutionContext` or `CallHandler` methods other than the ones above | [NU0004](../diagnostics#nu0004) |
| Options of `ClassSerializerInterceptor`, other interceptors of `@nestjs/common` (`StandardSchemaSerializerInterceptor`, ...) | [NU0001](../diagnostics#nu0001) |
| `new CacheInterceptor()` (it is supported by class only) | [NU0010](../diagnostics#nu0010) |

::: info
Other operators would need a real scheduler (timers) or multi-value streams, which this model does not have. That is why they fail the build instead of being approximated.
:::
