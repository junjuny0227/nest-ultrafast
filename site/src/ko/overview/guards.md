---
title: 가드
description: nest-ultrafast가 번역하는 NestJS 가드 기능과 빌드를 실패시키는 기능.
---

# 가드

가드는 `CanActivate`를 구현한 클래스로, 동기와 `async` 모두 가능하며 Nest의 router execution context에서 가장 먼저 실행됩니다. 전역 가드(`app.useGlobalGuards()`, 그다음 `APP_GUARD` 프로바이더), 컨트롤러의 `@UseGuards`, 메서드의 것 순서로 하나씩 실행합니다. `false`가 나오면 거기서 멈추고, 다른 값은 await한 뒤 다음 가드로 넘어갑니다. falsy 결과는 Nest의 403입니다.

```txt
{"message":"Forbidden resource","error":"Forbidden","statusCode":403}
```

예외를 던지는 가드는 그 예외로 응답합니다(예: `UnauthorizedException`).

## 요청과 메타데이터 읽기 {#reading-the-request-and-metadata}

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

- `context.switchToHttp().getRequest()`. 프로퍼티는 객체처럼 읽고 쓸 수 있습니다(`request.user = ...`, `request.headers['x-role']`, `request.query`, `request.method`, `request.url`).
- `context.getHandler()`와 `context.getClass()`. 주입된 `Reflector`에 넘기거나 `.name`을 읽을 수 있습니다.
- `Reflector`의 `get`, `getAllAndOverride`, `getAllAndMerge`. 키는 문자열이나 `Reflector.createDecorator()`로 만든 데코레이터입니다.
- 메타데이터: 문자열 리터럴(또는 `const`) 키를 쓰는 `@SetMetadata(key, value)`, `Reflector.createDecorator()` 데코레이터(`@Roles(['admin'])`), 그리고 `SetMetadata(key, parameter)`를 반환하는 애플리케이션의 함수.

```ts [difftest/apps/pipeline/src/common/metadata.ts]
export const Roles = Reflector.createDecorator<string[]>();
export const Public = () => SetMetadata('isPublic', true);
export const Tags = (...tags: string[]) => SetMetadata('tags', tags);
```

클래스로 지정한 가드(`@UseGuards(RolesGuard)`, `useClass`를 쓰는 `APP_GUARD`)는 컨테이너가 의존성과 함께 만들고, `new X()` 인스턴스는 시작할 때 한 번 만들어집니다.

## 빌드를 실패시키는 것 {#what-fails-the-build}

| 구문 | 코드 |
| --- | --- |
| 위에 없는 `ExecutionContext` 메서드(`context.getType()`, `switchToRpc()` 등) | [NU0004](../diagnostics#nu0004) |
| 애플리케이션의 클래스가 아닌 가드, 생성자 인자가 있는 `new X(...)` | [NU0001](../diagnostics#nu0001) |
| 문자열 리터럴이나 `const` 문자열이 아닌 메타데이터 키 | [NU0001](../diagnostics#nu0001) |
| `useClass` 하나나 `useValue: new X()`가 아닌 `APP_GUARD` | [NU0005](../diagnostics#nu0005) |

::: tip 힌트
가드, 인터셉터, 파이프의 실행 순서는 실제 Nest와 비교해 확인합니다. `difftest/apps/pipeline`은 trace 서비스로 실행된 것을 기록하고, 테스트 케이스가 이를 다시 읽습니다. [검증](../verification)을 참고하세요.
:::
