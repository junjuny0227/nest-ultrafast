---
title: 패키지
description: nest-ultrafast가 지원하는 공식 NestJS 패키지, 고정된 버전, 번역되는 범위, 그리고 패키지를 추가하는 방법.
---

# 패키지

M5부터 공식 패키지를 하나씩, 각자의 모듈로 지원합니다. 현재 세 개를 지원합니다.

| 패키지 | 버전 | 함께 실행되는 것(고정) |
| --- | --- | --- |
| `@nestjs/serve-static` | 12.1.1 | `express`(코어처럼 5.x 아무 버전), `serve-static` 2.2.1, `send` 1.2.1, `mime-types` 3.0.2, `mime-db` 1.54.0 |
| `@nestjs/cache-manager` | 12.0.5 | `cache-manager` 7.2.9, `keyv` 5.6.0 |
| `@nestjs/event-emitter` | 12.0.3 | `eventemitter2` 6.4.9 |

그 밖의 패키지는 사용하는 곳에서 [`NU0005`](./diagnostics#nu0005)로 빌드를 실패시킵니다.

## 버전 정책 {#version-policy}

패키지 지원은 **정확한 버전**을 기준으로 작성하고 차등 테스트합니다. 프론트엔드는 해석한 선언 옆에 설치된 `package.json`을 읽고, 지원이 재현하는 패키지들도 Node가 로드하는 방식대로 찾아 확인합니다. 다른 버전이면 다르게 응답할 수도 있는 바이너리를 만드는 대신, 호출 위치에서 [`NU0010`](./diagnostics#nu0010)으로 빌드를 실패시킵니다.

```txt
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports 12.1.1
  --> src/app.module.ts:4:21
   = help: nest-ultrafast supports @nestjs/serve-static 12.1.1
```

::: warning lockfile 없는 설치
lockfile 없이 설치한 샘플은 의존성의 버전 범위를 다시 해석합니다. 지원 목록에 없는 버전(예: `cache-manager`의 `^5.6.0` 아래 `keyv` 5.6.1)이 잡히면 그 앱의 빌드는 `NU0010`으로 실패합니다. 새 버전을 지원하려면 그 버전으로 차등 테스트를 다시 돌리고 목록에 추가합니다.
:::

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
