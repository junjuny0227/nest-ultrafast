---
title: 프로바이더
description: nest-ultrafast가 번역하는 NestJS 프로바이더와 의존성 주입 기능, 그리고 빌드를 실패시키는 기능.
---

# 프로바이더

프로바이더와 그 연결은 `NestFactory.create()`를 따르는 **런타임 컨테이너**(`crates/nest-ultrafast-runtime/src/di.rs`)가 해석합니다. 스캔 순서, 조회 규칙, 인스턴스, 라이프사이클 순서가 모두 같습니다. 빌드도 애플리케이션의 그래프에 같은 컨테이너를 돌리므로, Nest가 시작 시점에 거부할 연결은 대신 빌드를 실패시킵니다.

## 클래스 프로바이더 {#class-providers}

옵션 없는 `@Injectable()` 클래스와 **타입 기반** 생성자 주입을 지원합니다. 토큰은 TypeScript가 `design:paramtypes`에 쓰는 값입니다. 클래스 타입이면 그 클래스, 인터페이스나 `import type`이면 `Object`입니다. Nest는 정확히 이 값으로 해석하므로, 빌드는 추측하지 않고 이를 프로그램의 사실로 기록합니다.

```ts [difftest/apps/pipeline/src/common/roles.guard.ts]
@Injectable()
export class RolesGuard implements CanActivate {
  constructor(
    private readonly reflector: Reflector,
    private readonly trace: TraceService,
  ) {}
  // ...
}
```

프로바이더는 **선언한 모듈마다 싱글턴**입니다. Nest처럼, 두 모듈의 `providers`에 들어 있는 클래스는 인스턴스가 두 개입니다.

## 커스텀 프로바이더 {#custom-providers}

| 형태 | 컨테이너가 하는 일 |
| --- | --- |
| `{ provide, useValue }` | 시작할 때 값을 한 번 평가하고, 모든 주입이 같은 객체를 참조로 공유 |
| `{ provide, useFactory, inject }` | `inject` 토큰을 해석해 함수를 호출. 동기와 `async` 팩토리 모두 지원. `{ token, optional: true }`는 제공자가 없으면 `undefined` |
| `{ provide, useClass }` | 클래스의 의존성으로 만든 인스턴스를 프로바이더 토큰으로 등록 |
| `{ provide, useExisting }` | 별칭. 별칭이나 원본 어느 쪽을 주입해도 같은 인스턴스 |

토큰은 클래스, 문자열, 또는 문자열이나 `Symbol()`을 담은 `const`입니다. `@Inject(token)`은 생성자 파라미터와 프로퍼티 모두에 쓸 수 있고, `@Optional()`은 없는 의존성을 `undefined`로 만듭니다.

```ts [difftest/apps/providers/src/app.module.ts]
@Module({
  imports: [CoreModule, FlagsModule.forRoot({ beta: false, limit: 2 }), UsersModule, OrdersModule],
  controllers: [AppController],
  providers: [
    { provide: CONFIG, useValue: { env: 'test', retries: 3, tags: ['a', 'b'] } },
    { provide: PREFIX, useFactory: (config: AppConfig) => `${config.env}:`, inject: [CONFIG] },
    { provide: LoggerService, useClass: LoudLogger },
    { provide: 'LOGGER_ALIAS', useExisting: LoggerService },
    GreetingService,
  ],
})
export class AppModule {}
```

토큰이 파라미터 타입과 다른 클래스를 가리키면(`{ provide: LoggerService, useClass: LoudLogger }`), 빌드는 해석된 그래프에서 이를 알아내고, 컨테이너가 만든 인스턴스의 메서드를 이름으로 호출합니다. 클래스에 없는 메서드는 V8의 `TypeError: this.logger.log is not a function`이 되고, Node에서처럼 Nest는 500으로 응답합니다.

## 라이프사이클 훅 {#lifecycle-hooks}

`onModuleInit`과 `onApplicationBootstrap`은 Nest의 순서로 실행됩니다. 전역 모듈이 먼저, 그다음 루트로부터의 거리에 따라(가장 깊은 모듈부터), 모듈 안에서는 계층 레벨 순서이며 같은 레벨에서는 컨트롤러가 프로바이더보다 먼저입니다. 훅은 `async`여도 되고, 같은 레벨의 훅은 Nest의 `Promise.all`에서처럼 서로 교차 실행됩니다.

`app.enableShutdownHooks()`를 쓰면 시그널을 받았을 때 `onModuleDestroy`, `beforeApplicationShutdown(signal)`를 실행하고, 서버를 닫고, `onApplicationShutdown(signal)`을 실행한 뒤 그 시그널로 프로세스를 끝냅니다(Unix).

## 상태 {#state}

서비스는 필드에 상태를 둡니다. 배열과 객체는 JavaScript처럼 참조로 공유되므로 `this.cats.push(...)`와 `this.nextId++`는 Node에서와 똑같이 동작합니다. 잠금(*realm lock*)이 두 요청의 코드가 서로 끼어들지 않는다는 Node의 보장을 `await`을 넘어서까지 지킵니다. [동작 원리](../how-it-works#concurrency-promises-and-the-realm-lock)를 참고하세요.

## 빌드를 실패시키는 것 {#what-fails-the-build}

| 구문 | 코드 |
| --- | --- |
| Nest가 시작 시 거부하는 연결: 없는 프로바이더, export되지 않은 프로바이더, 인터페이스 타입 의존성, 프로바이더·모듈 순환, 알 수 없는 export, `imports`에 넣은 프로바이더 | [NU0009](../diagnostics#nu0009), Nest의 메시지 그대로 |
| `@Injectable()` 옵션(스코프) | [NU0001](../diagnostics#nu0001) |
| `forwardRef()` | [NU0005](../diagnostics#nu0005) |
| 메서드를 호출하는 곳에 주입된 값(클래스 타입에 `useValue: mockService`), 팩토리가 값으로 읽는 클래스 인스턴스(M11부터, `main`에서는 클래스로 타입을 붙인 팩토리 파라미터가 인스턴스의 메서드를 부를 수 있음: `(config: ConfigService) => config.get('X')`) | [NU0005](../diagnostics#nu0005) |
| setter, 패키지 클래스나 믹스인 상속(M11부터 [`@nestjs/passport`](../packages#nestjs-passport)의 `PassportStrategy()`와 `AuthGuard()`는 제외), 기반 클래스의 데코레이터가 붙은 메서드, 생성자 파라미터 기본값(생성자 본문, getter, static, 애플리케이션 클래스 사이의 상속은 0.4.0부터 번역) | [NU0007](../diagnostics#nu0007) |
| 지원하지 않는 패키지의 서비스 주입(`@InjectRepository` 등. [`@nestjs/jwt`](../packages#nestjs-jwt)의 `JwtService`는 M11부터 지원) | [NU0007](../diagnostics#nu0007) |

::: tip 힌트
`@nestjs/core`의 `Reflector`는 메타데이터를 읽는 가드와 인터셉터를 위해 다른 프로바이더처럼 주입됩니다. 지원하는 패키지의 서비스(`CACHE_MANAGER`, `EventEmitter2`)도 주입할 수 있습니다. [패키지](../packages)를 참고하세요.
:::
