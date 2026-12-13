---
title: 인터셉터
description: nest-ultrafast가 번역하는 NestJS 인터셉터 기능과 빌드를 실패시키는 기능.
---

# 인터셉터

인터셉터는 `NestInterceptor`를 구현한 클래스로, `intercept(context, next)`는 동기와 `async` 모두 가능하며 모든 레벨에서 동작합니다. `app.useGlobalInterceptors()`, `APP_INTERCEPTOR`, 컨트롤러와 핸들러의 `@UseInterceptors`입니다.

순서는 Nest와 같습니다. 가드, `next.handle()` 이전의 인터셉터(전역, 클래스, 메서드), 파이프, 핸들러, 그리고 `next.handle()` 이후의 인터셉터(가장 안쪽부터) 순입니다.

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

## Observable {#the-observable}

`intercept()`는 `next.handle()`을 그대로 반환하거나, RxJS 연산자 `map`과 `tap`(`rxjs` 또는 `rxjs/operators`에서 가져온 것)을 쓴 `next.handle().pipe(...)`를 반환합니다. Nest에서 이 스트림은 항상 cold이고 값이 하나뿐이므로, 런타임은 이를 구독하고 그 한 값의 promise를 돌려주는 함수로 모델링합니다. `map`과 `tap`은 RxJS가 호출하는 것과 같은 마이크로태스크에서 실행되고, 에러는 RxJS의 `next` 콜백을 건너뛰듯 이들을 건너뜁니다. 시간 측정을 위한 `Date.now()`도 쓸 수 있습니다.

## 내장 인터셉터와 패키지 인터셉터 {#built-in-and-package-interceptors}

- `@nestjs/common`의 `ClassSerializerInterceptor`(기본 옵션). 애플리케이션 엔티티의 class-transformer `@Exclude()`, `@Expose()`(필드와 getter), `@Transform()`을 처리합니다.
- `@nestjs/cache-manager`의 `CacheInterceptor`(클래스로 지정). [패키지](../packages#nestjs-cache-manager)를 참고하세요.

## 빌드를 실패시키는 것 {#what-fails-the-build}

| 구문 | 코드 |
| --- | --- |
| 다른 RxJS 연산자(`catchError`, `timeout`, `switchMap` 등), `of()`/`from()`, 직접 구독, Observable 저장 | [NU0004](../diagnostics#nu0004) |
| 위에 없는 `ExecutionContext`나 `CallHandler` 메서드 | [NU0004](../diagnostics#nu0004) |
| `ClassSerializerInterceptor`의 옵션, `@nestjs/common`의 다른 인터셉터(`StandardSchemaSerializerInterceptor` 등) | [NU0001](../diagnostics#nu0001) |
| `new CacheInterceptor()`(클래스로만 지원) | [NU0010](../diagnostics#nu0010) |

::: info 참고
다른 연산자에는 실제 스케줄러(타이머)나 여러 값을 내는 스트림이 필요한데, 이 모델에는 그런 것이 없습니다. 그래서 근사하지 않고 빌드를 실패시킵니다.
:::
