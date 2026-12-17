---
title: 모듈
description: nest-ultrafast가 번역하는 NestJS 모듈 기능과 빌드를 실패시키는 기능.
---

# 모듈

모든 모듈은 `imports`, `providers`, `controllers`, `exports`를 담은 객체 리터럴 하나를 받는 `@Module()` 클래스입니다. 컨테이너는 Nest와 같은 방식으로 모듈을 스캔합니다. 루트 모듈에서 깊이 우선으로, imports는 배열 순서대로, 각 모듈은 한 번씩 방문합니다. 이 순서는 라우트 등록 순서와 라이프사이클 훅 순서를 정하므로 관찰되는 동작이고, 그래서 근사하지 않고 그대로 재현합니다.

## imports, exports, 가시성 {#imports-exports-and-visibility}

- `imports`와 `exports`를 가진 여러 모듈, 그리고 다시 export하는 모듈.
- Nest의 가시성 규칙: 모듈 자신의 프로바이더가 먼저이고, 그다음 imports를 순서대로 보되 첫 단계 아래로는 import한 모듈이 다시 export한 모듈을 통해서만 내려갑니다. 토큰을 export하고 제공하는 첫 모듈이 이깁니다.
- `exports` 항목은 클래스(프로바이더나 모듈)와 문자열·심볼 토큰입니다.
- `@Global()`과 `global: true`는 모듈을 import 없이 어디서나 보이게 합니다. 모듈 자신의 imports 뒤에 추가되며, 라이프사이클 훅은 가장 먼저 실행됩니다.

## 애플리케이션의 동적 모듈 {#dynamic-modules-of-the-application}

본문이 `return { module, imports, providers, controllers, exports, global }` 하나뿐인 `@Module()` 클래스의 static 메서드입니다.

```ts [difftest/apps/providers/src/counter/counter.module.ts]
@Module({})
export class CounterModule {
  static register(options: CounterOptions): DynamicModule {
    return {
      module: CounterModule,
      providers: [
        { provide: COUNTER_OPTIONS, useValue: options },
        CounterService,
        {
          provide: 'COUNTER_LABEL',
          useFactory: (counter: CounterOptions) => `${counter.name} from ${counter.start}`,
          inject: [COUNTER_OPTIONS],
        },
      ],
      exports: [CounterService, 'COUNTER_LABEL'],
    };
  }
}
```

Nest처럼 호출 하나하나가 자기 인자를 가진 별개의 모듈입니다(`X.register(a)`와 `X.register(b)`는 두 모듈이고, 같은 `const m = X.register()`를 두 번 쓰면 한 모듈입니다). 인자는 상수 표현식이어야 합니다. 리터럴, 객체, 배열, 그리고 리터럴을 담은 모듈 수준 `const`입니다.

**지원하는 패키지**의 동적 모듈(`ServeStaticModule.forRoot()`, `CacheModule.register()`, `EventEmitterModule.forRoot()`)은 해당 패키지 지원 모듈이 읽습니다. [패키지](../packages)를 참고하세요.

## 연결 오류는 빌드 오류입니다 {#wiring-errors-are-build-errors}

Nest는 잘못된 연결을 애플리케이션이 시작할 때에야 발견합니다. nest-ultrafast는 빌드 시점에 발견하고, Nest의 예외 메시지를 한 글자도 바꾸지 않고 해당 import, export, 생성자 파라미터 위치에 보고합니다.

```txt
error[NU0009]: Nest can't resolve dependencies of the CatsController (LoggerService, ?). Please make sure that the argument CatsService at index [1] is available in the AppModule module.
  --> src/cats.controller.ts:9:5
   = help: Potential solutions:
           - Is AppModule a valid NestJS module?
           - If CatsService is a provider, is it part of the current AppModule?
           - If CatsService is exported from a separate @Module, is that module imported within AppModule?
```

`node difftest/wiring.mjs`는 연결 픽스처마다 실제 Nest를 시작해 빌드가 같은 텍스트를 보고하는지 확인합니다. 16/16이 일치합니다. [검증](../verification)을 참고하세요.

## 빌드를 실패시키는 것 {#what-fails-the-build}

| 구문 | 코드 |
| --- | --- |
| 지원하지 않는 패키지의 동적 모듈(`ScheduleModule.forRoot()`, `ThrottlerModule.forRootAsync()` 등) | [NU0005](../diagnostics#nu0005) |
| 애플리케이션의 비동기 동적 모듈, `ConfigurableModuleBuilder` | [NU0005](../diagnostics#nu0005) |
| 지원하는 패키지의 `forRootAsync()` / `registerAsync()` | [NU0010](../diagnostics#nu0010) |
| `imports` 안의 스프레드 | [NU0005](../diagnostics#nu0005) |
| static 메서드 외의 멤버가 있는 모듈 클래스, 모듈 상속 | [NU0007](../diagnostics#nu0007) |

::: info 참고
모듈 클래스에는 static 메서드(동적 모듈)만 둘 수 있으므로, `NestModule.configure()`에서 설정하는 애플리케이션 자체의 미들웨어는 아직 번역되지 않습니다. Express 미들웨어는 M5부터 런타임의 확장 지점이며 `@nestjs/serve-static`이 사용합니다. [동작 원리](../how-it-works#packages)를 참고하세요. 0.9.0(M15)부터 `main.ts`에서 `app.use()`로 붙이는 미들웨어는 번역됩니다. [부트스트랩](../compatibility#bootstrap)을 참고하세요.
:::
