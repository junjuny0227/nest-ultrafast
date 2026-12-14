---
title: 패키지
description: nest-ultrafast가 지원하는 공식 NestJS 패키지, 고정된 버전, 번역되는 범위, 그리고 패키지를 추가하는 방법.
---

# 패키지

M5부터 공식 패키지를 하나씩, 각자의 모듈로 지원합니다. 현재 다섯 개를 지원하며, 그중 두 개는 M9에서 추가됐습니다(`main`에 있고 아직 릴리스 전).

| 패키지 | 버전 | 함께 실행되는 것(고정) |
| --- | --- | --- |
| `@nestjs/serve-static` | 12.1.1 | `express`(코어처럼 5.x 아무 버전), `serve-static` 2.2.1, `send` 1.2.1, `mime-types` 3.0.2, `mime-db` 1.54.0 |
| `@nestjs/cache-manager` | 12.0.5 | `cache-manager` 7.2.9, `keyv` 5.6.0 |
| `@nestjs/event-emitter` | 12.0.3 | `eventemitter2` 6.4.9 |
| `@nestjs/config` | 12.1.1 | `dotenv` 18.0.3, `es-toolkit` 1.53.1 |
| `@nestjs/observe` | `>=0.3.30 <0.4.0` | 보내는 것 없음: 연결되지 않은 상태로 재현 |

그 밖의 패키지는 사용하는 곳에서 [`NU0005`](./diagnostics#nu0005)로 빌드를 실패시킵니다.

## 버전 정책 {#version-policy}

패키지 지원은 **정확한 버전**을 기준으로 작성하고 차등 테스트합니다. 예외는 아래 하나입니다. 프론트엔드는 해석한 선언 옆에 설치된 `package.json`을 읽고, 지원이 재현하는 패키지들도 Node가 로드하는 방식대로 찾아 확인합니다. 다른 버전이면 다르게 응답할 수도 있는 바이너리를 만드는 대신, 호출 위치에서 [`NU0010`](./diagnostics#nu0010)으로 빌드를 실패시킵니다.

```txt
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports 12.1.1
  --> src/app.module.ts:4:21
   = help: nest-ultrafast supports @nestjs/serve-static 12.1.1
```

::: warning lockfile 없는 설치
lockfile 없이 설치한 샘플은 의존성의 버전 범위를 다시 해석합니다. 지원 목록에 없는 버전(예: `cache-manager`의 `^5.6.0` 아래 `keyv` 5.6.1)이 잡히면 그 앱의 빌드는 `NU0010`으로 실패합니다. 새 버전을 지원하려면 그 버전으로 차등 테스트를 다시 돌리고 목록에 추가합니다.
:::

**예외: `@nestjs/observe`는 테스트한 범위**(오너 결정)입니다. `nest new`는 `^0.3.0`을 쓰고 Observe는 90일 동안 35번 릴리스됐으므로, 정확한 버전에 고정하면 새로 만든 앱이 릴리스 며칠 뒤마다 모두 실패합니다. 범위는 측정하고 차등 테스트한 0.3.30에서 시작해, 0.x 패키지의 다음 마이너인 0.4.0 전에서 끝납니다. 재현하는 것은 작고, 달라질 수 있는 곳에서 비교합니다. 매번 실행하는 `difftest/observe.mjs`, 그리고 push마다·매일 최신 `@nestjs/cli` 12.x로 새 앱을 만드는 CI 워크플로입니다. 다른 버전은 `NU0010`으로 실패합니다: `@nestjs/observe 0.3.29 is installed; nest-ultrafast supports >=0.3.30 <0.4.0`.

## @nestjs/serve-static {#nestjs-serve-static}

`ServeStaticModule.forRoot(...options)`의 `rootPath`(`__dirname`이나 `import.meta.url`로 계산한 경로 포함), `serveRoot`, `useGlobalPrefix`, `exclude`, 그리고 `express.static`의 `serveStaticOptions`(`fallthrough`, `redirect`, `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge`, `immutable`, `acceptRanges`)를 지원합니다.

런타임은 serve-static 2.2.1과 `send` 1.2.1을 바이트 단위로 재현합니다. content type, `ETag`, `Last-Modified`, `Cache-Control`, 조건부 요청, range, `HEAD`, 인덱스 파일, 확장자, dotfile, 디렉터리 리다이렉트, 경로 탐색, `exclude`가 있는 `index.html` 폴백, 그리고 오류가 Nest의 예외 필터나 Express의 404에 도달하는 방식까지 같습니다. 미들웨어는 Nest가 마운트하는 위치, 즉 라우트 뒤 `ServeStaticModule`의 `onModuleInit`에서 마운트됩니다.

**아직 지원하지 않음:** `forRootAsync()`, `renderPath`, `setHeaders`, `transformIndexHtml`, `exclude`의 정규식.

## @nestjs/cache-manager {#nestjs-cache-manager}

```ts [difftest/apps/cache-manager/src/app.module.ts]
@Module({
  // A global cache whose entries live a minute unless a handler says otherwise.
  imports: [CacheModule.register({ isGlobal: true, ttl: 60_000 }), ItemsModule, StoreModule, LocalModule],
})
export class AppModule {}
```

- `ttl`(밀리초)과 `isGlobal`을 받는 `CacheModule.register()`. `register()` 호출마다 별도의 캐시입니다.
- `@Inject(CACHE_MANAGER)` 또는 `Cache` 클래스로 주입하는 인메모리 캐시의 `get`, `set`, `del`, `clear`. TTL과 만료는 Keyv와 같은 방식으로 계산합니다.
- 컨트롤러, 핸들러, `APP_INTERCEPTOR`(클래스로 지정)의 `CacheInterceptor`와 `@CacheTTL()`, `@CacheKey()`. 키는 `GET` 요청의 `request.originalUrl`이며, 인터셉터는 `X-Cache: HIT` 또는 `MISS`를 설정합니다.

**아직 지원하지 않음:** `registerAsync()`, 캐시 스토어(`stores`), 다른 `register()` 옵션(`max`, `namespace`, `refreshThreshold` 등), `@CacheKey()` 팩토리.

## @nestjs/event-emitter {#nestjs-event-emitter}

- `global` 옵션을 받는 `EventEmitterModule.forRoot()`(기본값은 전역).
- 주입한 `EventEmitter2`의 `emit`과 `emitAsync`.
- 프로바이더와 컨트롤러의 `@OnEvent()` 리스너. 문자열 이벤트, `priority`, `prependListener`를 지원하고, 부트스트랩 때 실제 로더와 같은 순서로 구독합니다. 각 리스너는 오류를 로그로 남기고 아무것도 멈추지 않도록 감싸집니다.

**아직 지원하지 않음:** 와일드카드와 다른 emitter 옵션, `async`/`nextTick`/`promisify` 리스너, `suppressErrors: false`, 배열이나 심볼 이벤트.

## @nestjs/config {#nestjs-config}

```ts [difftest/apps/config/src/app.module.ts]
ConfigModule.forRoot({
  isGlobal: true,
  cache: true,
  envFilePath: ['.env.local', '.env'],
  load: [configuration, databaseConfig],
}),
```

- **env 파일은 바이너리가 시작할 때 읽습니다.** `envFilePath`(경로 하나 또는 목록, 작업 디렉터리 기준), 없으면 작업 디렉터리의 `.env`이며, 없는 파일은 건너뜁니다. 각 파일은 dotenv 18.0.3의 `parse`처럼 파싱합니다(그 정규식을 백트래킹까지 그대로 매칭하므로 특이한 경우도 같게 나옵니다. `tests/config.rs`가 생성한 파일 1,861개로 dotenv와 비교합니다). 변수를 처음 정의한 파일이 이기고, 프로세스에 이미 있는 변수는(빈 값이라도) `override: true`가 아니면 그대로 둡니다. `ignoreEnvFile`은 파일을 건너뜁니다. 파일은 빌드할 때가 아니라 바이너리가 실행되는 곳에서 읽으므로, 다른 `.env`와 함께 배포한 바이너리는 그 파일을 읽습니다.
- 애플리케이션 코드의 **`process.env.NAME`**은 바이너리가 시작할 때의 환경과 파일이 할당한 값을 읽습니다. 쓰기, `process.env` 전체, 계산된 이름은 [`NU0004`](./diagnostics#nu0004)입니다.
- **설정 팩토리**: `load`, `ConfigModule.forFeature()`, 문자열 이름의 `registerAs(name, factory)`. 팩토리는 애플리케이션 코드이므로 `useFactory`처럼 번역하고([NU0004 부분집합](./diagnostics#nu0004)), 그 값은 Nest처럼 프로세스의 설정 하나에 합칩니다.
- **`ConfigService`**: `get(path, default)`(설정, 그다음 `skipProcessEnv`가 아니면 `process.env`, 그다음 기본값. `database.port`, `a[0]` 같은 프로퍼티 경로, 자기 프로퍼티만, `{ infer: true }`)와 `getOrThrow()`(Nest의 `TypeError`, 핸들러에서는 500). `isGlobal`, `cache`(관찰 가능한 변화 없음), 단독으로 import한 `ConfigModule`도 지원합니다.

**아직 지원하지 않음**(쓴 곳에서 [`NU0010`](./diagnostics#nu0010)): `expandVariables`, `validate`, `validationSchema`, `validationOptions`, 사용자 `parser`, 두 번째 `forRoot()`, `set()`, `changes$`와 그 밖의 `ConfigService` 멤버, `KEY`로 네임스페이스 주입하기(`@Inject(databaseConfig.KEY)`: 대신 `ConfigService`를 주입하고 `get('database')`), 계산된 `envFilePath`. [알려진 차이](./compatibility#behavior-that-is-not-reproduced) 두 가지가 남아 있습니다. 파일을 애플리케이션 코드가 실행되기 전에 읽는다는 것, 그리고 시작 중에 만들어진 `ConfigService`가 다른 모듈의 설정을 아직 못 볼 수 있다는 것입니다.

## @nestjs/observe {#nestjs-observe}

```ts [src/app.module.ts (nest new가 쓴 그대로)]
export const { ObserveModule, ObserveInstrument } = createObserveModule();

@Module({
  imports: [
    ObserveModule.forRoot({
      appKey: process.env.OBSERVE_APP_KEY ?? 'YOUR_APP_KEY',
      appSecret: process.env.OBSERVE_APP_SECRET ?? 'YOUR_APP_SECRET',
      serviceId: 'my-app',
    }),
  ],
  // ...
})
export class AppModule {}
```

기본 `nest new` 앱은 Nest의 APM 에이전트를 연결하고, `main.ts`는 `NestFactory.create()`에 `instrument: ObserveInstrument`를 넘깁니다. 누군가 프로젝트를 연결하기 전까지 키는 이 자리표시자이고 에이전트는 아무것도 보내지 않습니다. 실제 Nest 12.6.3과 Observe 0.3.30으로 측정하면 모든 응답이 Observe 없는 같은 앱의 응답과 바이트 단위로 같습니다. 더해지는 것은 로그에 있고, 런타임이 같은 줄을 씁니다.

- 시작할 때 `ObserveAgentWorker`의 안내문: `Observe is installed but not connected yet: ...`(`LOG`), `NODE_ENV`가 `production`이면 배포용 문구(`WARN`), `enabled: false`면 비활성 문구.
- 요청 중에는 Nest 로거의 모든 줄 끝에 `   Trace ID: <id>`. 요청의 `x-request-id`가 `A-Z a-z 0-9 . _ : -` 1~128자면 그것을, 아니면 새 무작위 UUIDv7을 쓰며, 요청의 타이머에서도 유지됩니다.
- `instrument` 옵션이 없으면, 라우트가 처리한 요청마다 그 작업이 "produced no spans"라는 `OperationTraceRegistry` 오류.

**텔레메트리는 절대 보내지 않습니다.** Observe의 라이선스(0.3.21부터 source-available)는 텔레메트리가 가는 곳을 바꾸는 2차 저작물을 금지하므로, 전송 코드는 옮기지도 흉내 내지도 않고, 전송을 일으킬 것은 모두 실패시킵니다. 자리표시자가 아닌 키, 자리표시자 대체값 없는 `appKey: process.env.X`(`npx @nestjs/observe link`가 쓰는 형태), 내보내기 옵션(`endpoint`, `otlp`, `openTelemetry`, `forwardLogs`, `runtimeMetrics`, `serviceVersion` 등), 그 밖의 옵션, `forRootAsync()`, 옵션을 준 `createObserveModule()`, `TracerService`, `@Objective()`는 빌드에서 [`NU0010`](./diagnostics#nu0010)입니다. 시작할 때는 `enabled: false`가 아니면 바이너리가 에이전트처럼 키를 해석하고, `OBSERVE_APP_KEY`나 `OBSERVE_APP_SECRET`에 키가 있거나 `OBSERVE_ENDPOINT`가 설정되어 있으면 변수 이름만 밝히고(값은 출력하지 않음) 종료 상태 1로 멈춥니다.

## 세 절반마다 패키지 모듈 하나 {#one-module-per-package-in-each-half}

| 위치 | 파일 | 아는 것 |
| --- | --- | --- |
| frontend | `frontend/lib/packages/<name>.mjs` | 다루는 export, 지원하는 버전, 호출 옵션을 읽고 검사하는 방법 |
| translate | `crates/nest-ultrafast-translate/src/packages/<name>.rs` | 패키지가 프로그램에 갖는 의미: 프로그램 전체에 대한 검사, 모듈이 제공·export하는 것, 마운트·생성·구독하는 Rust 코드 |
| runtime | `crates/nest-ultrafast-runtime/src/packages/<name>/` | 앱이 실행되는 동안 패키지가 하는 일 |

각 절반에는 **레지스트리**가 있습니다(`frontend/lib/packages/index.mjs`와 `crates/nest-ultrafast-translate/src/packages/mod.rs`의 `PACKAGES`). 코어는 레지스트리에 묻기만 하고 패키지 이름을 직접 쓰지 않으며, 런타임 코어는 패키지가 아니라 확장 지점(`middleware::Layer`, 컨테이너 팩토리, 인터셉터)을 제공합니다.

옵션은 빌드가 읽을 수 있는 리터럴이어야 합니다. 문자열, 숫자, 불리언, `null`, `undefined`, 이들의 배열·객체 리터럴, 이를 담은 `const`, 경로라면 `__dirname`, `import.meta.url`, `process.cwd()` 위의 `join`/`resolve`/`dirname`입니다. 지원하지 않는 옵션은 각각 이름을 밝힌 별도의 진단이 됩니다.

## 패키지 추가하기 {#adding-a-package}

1. `frontend/lib/packages/<name>.mjs`: `{ specifier, versions, runtime, help, modules }`를 export하고, 각 옵션을 읽으며 지원하지 않는 옵션은 이름을 밝혀 모두 보고합니다. `PACKAGES`에 추가합니다.
2. `crates/nest-ultrafast-translate/src/packages/<name>.rs`: `Package`를 구현하고, 옵션을 `deny_unknown_fields`가 붙은 타입 구조체로 파싱하고, `PACKAGES`에 추가합니다.
3. `crates/nest-ultrafast-runtime/src/packages/<name>/`: 코어의 확장 지점 위에 동작을 구현합니다. npm 코드를 옮긴 헬퍼는 `tests/` 파일에서 Node와 비교합니다.
4. 지원하는 모든 옵션을 쓰는 차등 테스트 앱, 코퍼스 앱의 케이스, 그리고 진단 레퍼런스의 패키지 행.
