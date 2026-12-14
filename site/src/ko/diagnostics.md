---
title: 진단 코드
description: nest-ultrafast의 NUxxxx 진단 코드, 각 코드의 의미, 그리고 실제 컴파일러 출력 예시.
---

# 진단 코드

애플리케이션이 nest-ultrafast가 번역할 수 없는 것을 사용하면 `nest-ultrafast build`는 바이너리를 만들지 않습니다. 문제마다 rustc 형식의 진단을 하나씩 출력하고 상태 코드 1로 종료합니다.

```txt
error[NU0003]: `@Req` is not supported yet
  --> src/cats.controller.ts:20:9
   = help: nest-ultrafast translates `@Param`, `@Query`, `@Body` and `@Headers`, with ParseIntPipe, ParseFloatPipe, ParseBoolPipe, ValidationPipe or a pipe class of the application
error: could not translate /path/to/app (10 errors)
```

- 위치는 애플리케이션 루트(`--app`) 기준의 상대 경로이며, 1부터 세는 `file:line:column`입니다.
- `= help:` 줄은 진단에 도움말이 있을 때만 나옵니다. 여러 줄짜리 도움말(Nest 자신의 메시지, `NU0009`)은 첫 줄 아래에 들여 씁니다.
- 프론트엔드는 첫 문제에서 멈추지 않으므로 한 번의 실행으로 최대한 많은 문제를 보고합니다. 다만 TypeScript 오류(`NU0000`)와 프로젝트 오류(`NU0008`)는 나머지를 모두 멈춥니다. 타입 검사를 통과하지 않는 프로그램에서는 아무것도 번역하지 않기 때문입니다.

::: tip 코드는 재사용하지 않습니다
한 번 어떤 의미로 배포된 코드는 그 의미를 유지합니다. 구문이 지원되면 그 코드가 더 이상 나오지 않을 뿐이고, 새로운 종류의 문제는 다음 미사용 번호를 받습니다. 대부분의 메시지는 "not supported yet"으로 끝나는데, 이는 현재 마일스톤의 빈 곳이라는 뜻이지 그 구문을 거부한다는 뜻이 아닙니다.
:::

## 코드 한눈에 보기 {#codes-at-a-glance}

| 코드 | 의미 |
| --- | --- |
| [NU0000](#nu0000) | TypeScript 오류: 프로그램이 타입 검사를 통과하지 않음 |
| [NU0001](#nu0001) | 지원하지 않는 데코레이터 |
| [NU0002](#nu0002) | 지원하지 않는 라우트 경로 |
| [NU0003](#nu0003) | 지원하지 않는 핸들러 파라미터 |
| [NU0004](#nu0004) | 지원하지 않는 메서드 본문 |
| [NU0005](#nu0005) | 지원하지 않는 모듈 메타데이터나 프로바이더 |
| [NU0006](#nu0006) | 지원하지 않는 부트스트랩 |
| [NU0007](#nu0007) | 지원하지 않는 클래스 멤버 |
| [NU0008](#nu0008) | 프로젝트 설정 |
| [NU0009](#nu0009) | Nest가 시작 시 거부하는 의존성 주입 |
| [NU0010](#nu0010) | 지원하지 않는 패키지 API나 버전 |
| [NU0011](#nu0011) | 아직 lowering이 없음(두 빌드 방식 모두) |

코드는 `frontend/lib/diagnostics.mjs`에 정의되어 있고 `crates/nest-ultrafast-cli/src/diagnostics.rs`가 출력합니다. `NU0011`은 번역기의 lowering(`crates/nest-ultrafast-translate/src/lower.rs`)에서 나옵니다. 이 페이지의 예시는 CLI 형식으로 출력한 실제 출력입니다.

## NU0000: TypeScript 오류 {#nu0000}

프로그램이 타입 검사를 통과하지 않습니다. `nest build`(`tsc`)도 보고할 오류이며, 메시지는 `TS` 번호를 포함한 TypeScript 자신의 것입니다.

```txt
error[NU0000]: TS2322: Type 'string' is not assignable to type 'number'.
  --> src/main.ts:1:7
```

타입 검사는 애플리케이션의 TypeScript가 아니라 nest-ultrafast 자체의 TypeScript(6.0.3)로 합니다. `NU0000`은 다른 무엇보다 먼저 프론트엔드를 멈추므로, 이 오류가 난 앱에는 그 뒤에 진단이 더 있을 수 있습니다.

::: warning 알려진 문제
[실제 앱 코퍼스](./verification#the-real-app-corpus)가 찾았고, 아직 고치지 않았으며, [로드맵](./roadmap#next)에서 가장 먼저 다룹니다.

- **TypeScript 5용으로 쓴 tsconfig.** TypeScript 6은 tsconfig가 `strict`를 정하지 않으면 켜고, `types`에 없는 `@types` 패키지는 포함하지 않으며, CommonJS를 항상 interop하고(`esModuleInterop`), 추론할 수 없는 곳에서는 `rootDir`을 요구하며, `baseUrl`과 `moduleResolution: node`를 폐기 예정으로 보고합니다. 그래서 자체 TypeScript 5로는 타입 검사를 통과하는 앱도 여기서 멈출 수 있습니다. 실제 앱 42개 중 24개가 그랬고, 그중 13개는 앱 자체의 `tsc`가 통과했습니다(그중 하나는 다음 문제). tsconfig에 이 옵션들을 정해 주면 24개 중 9개가 `NU0000`을 넘었습니다.
- **`declarationMap`에서 나는 `TS5069`, nest-ultrafast의 버그.** 프론트엔드는 메모리 안에서 출력하려고 `composite: false`를 설정하지만 tsconfig의 `declarationMap`은 켜 둡니다. 그래서 자체 `tsc`가 통과하는 앱도 `TS5069`(`declaration`이나 `composite` 없는 `declarationMap`)를 받을 수 있습니다. 실제 앱 2개가 그랬습니다.
:::

## NU0001: 지원하지 않는 데코레이터 {#nu0001}

nest-ultrafast가 번역하지 않는 데코레이터, 사용했지만 호출하지 않은 데코레이터, `@Controller()` 없이 모듈에 등록한 컨트롤러, 또는 한 핸들러에 붙은 둘 이상의 라우트 데코레이터입니다. 번역하는 것은 `@Module`, 옵션 없는 `@Injectable()`, `@Controller`, 라우트 데코레이터, `@HttpCode`, `@Header`, NU0003의 파라미터 데코레이터, `@UseGuards`/`@UseInterceptors`/`@UsePipes`, 메타데이터 데코레이터, `ClassSerializerInterceptor`, 엔티티의 class-transformer `@Exclude`/`@Expose`/`@Transform`입니다.

```txt
error[NU0001]: `@UseFilters` is not supported yet
  --> src/cats.controller.ts:7:1
error[NU0001]: `transform` must be `true` or `false` here
  --> src/cats.controller.ts:17:45
   = help: guards, interceptors and pipes are classes of the application (`@UseGuards(RolesGuard)`, `new RolesGuard()` without arguments), Nest's `ValidationPipe` (`new ValidationPipe({ ... })` with boolean options) or its parse pipes
error[NU0001]: `@Redirect` is not supported yet
  --> src/cats.controller.ts:19:3
```

## NU0002: 지원하지 않는 라우트 경로 {#nu0002}

`@Controller()`나 라우트 데코레이터의 경로 인자는 없거나 문자열 리터럴 하나여야 합니다. 각 세그먼트는 리터럴 텍스트이거나 세그먼트 전체 파라미터 `:name`입니다. 와일드카드(`*rest`), 선택적 부분(`{/:id}`), 세그먼트 안의 파라미터(`:id.json`)는 거부합니다.

```txt
error[NU0002]: wildcards, optional parts and parameters inside a segment are not supported yet
  --> src/cats.controller.ts:13:8
   = help: M1 translates literal segments and whole-segment parameters such as `:id`
```

## NU0003: 지원하지 않는 핸들러 파라미터 {#nu0003}

모든 핸들러 파라미터에는 `@Param()`, `@Query()`, `@Body()`, `@Headers()` 중 정확히 하나가 필요하며 파이프를 붙일 수 있습니다. `ValidationPipe`가 적용되는 DTO는 지원하는 class-validator 규칙만 사용해야 합니다.

```txt
error[NU0003]: `ParseUUIDPipe` is not supported yet
  --> src/cats.controller.ts:14:24
error[NU0003]: `ValidationPipe` cannot validate `CreateCatDto` yet: it has `@IsEmail`
  --> src/cats.dto.ts:7:3
   = help: a DTO class has only fields without initializers, decorated with IsString, IsInt, IsNumber, IsBoolean, IsNotEmpty, IsOptional, Min, Max or Length of class-validator (without validation options)
```

## NU0004: 지원하지 않는 메서드 본문 {#nu0004}

라우트 핸들러, 프로바이더와 컨트롤러의 메서드, 라이프사이클 훅, 필드 초기화식은 정해진 JavaScript 부분집합을 쓸 수 있으며, 런타임의 JavaScript 값 타입 위의 Rust 코드로 컴파일됩니다.

- **문장:** 초기화식이 있는 `const`와 구조 분해 없는 `let`, `if`/`else`, 블록, `return`, 표현식 문장, `X`가 `HttpException`이나 그 내장 하위 클래스인 `throw new X(...)`
- **표현식:** 리터럴, `undefined`, `NaN`, `Infinity`, 템플릿 리터럴, 파라미터와 지역 변수, `process.env.NAME`(M9부터: 바이너리가 시작할 때의 환경과 [`@nestjs/config`](./packages#nestjs-config)가 할당한 값. 쓰기와 계산된 이름은 보고됨), 상수 키로 읽는 프로퍼티, 대입(`=`, `+=`, `-=`), `++`/`--`, 산술, 비교, `===`, `!==`, `&&`, `||`, `??`, `!`, `?:`, 배열·객체 리터럴(스프레드 포함), `String()`, `Number()`, `JSON.stringify()`, `Promise.resolve()`, `Promise.all()`, `console.log`/`info`/`debug`/`error`/`warn`, `Object.assign()`, `node:crypto`의 `randomUUID()`
- **클래스:** `this.field`, `this.method()`, `this.provider.method()`, 그리고 애플리케이션 자신의 프로바이더가 아닌 클래스(엔티티, DTO)의 `new X(...)`
- **배열:** `push`, 그리고 화살표 함수를 받는 `find`, `findIndex`, `filter`, `map`
- **비동기:** `async` 메서드와 `await`. promise는 await하거나, 반환하거나, `Promise.resolve()`/`Promise.all()`에 넘기는 것만 가능합니다. 다른 곳에서는 reject된 채 버려질 수 있는데, 이는 Node를 크래시시키고 nest-ultrafast는 이를 재현하지 않습니다.
- **가드, 인터셉터, 파이프:** 추가로 `context.switchToHttp().getRequest()`, `Reflector` 조회, `map`/`tap`을 쓰는 `next.handle()`, `Date.now()`, `parseInt(s, 10)`, `isNaN(x)`, 배열의 `some`

```txt
error[NU0004]: the `**` operator is not supported yet
  --> src/cats.controller.ts:27:21
error[NU0004]: `work` is async: its promise must be awaited or returned here
  --> src/jobs.service.ts:13:5
   = help: a promise can be awaited, returned (from an async method, a method typed to return a promise, or a route handler), or passed to `Promise.all([...])`/`Promise.resolve()`; a promise left alone may reject unhandled, which crashes Node and which nest-ultrafast does not reproduce
```

JavaScript 프로토타입이 제공하는 프로퍼티 이름(`toString`, `constructor`, `map`, `then` 등, `length`는 허용)은 거부합니다. 런타임은 자기 자신의 프로퍼티만 모델링하기 때문입니다.

## NU0005: 지원하지 않는 모듈 메타데이터나 프로바이더 {#nu0005}

모듈은 `imports`, `providers`, `controllers`, `exports`를 가진 `@Module()` 클래스이고, 프로바이더는 `@Injectable()` 클래스, `APP_*` enhancer, 커스텀 프로바이더이며, imports는 모듈이나 애플리케이션의 동적 모듈입니다([모듈](./overview/modules) 참고).

```txt
error[NU0005]: dynamic modules of packages are not supported yet (`TypeOrmModule.forRoot()`)
  --> src/app.module.ts:7:5
error[NU0005]: `durable` in a custom provider is not supported yet
  --> src/app.module.ts:7:62
```

모듈을 해석한 뒤에는 해석 결과만 알 수 있는 것도 보고합니다. 예를 들어 메서드를 호출하는 곳에 주입된 값(클래스 타입에 `useValue: mockService`)입니다.

## NU0006: 지원하지 않는 부트스트랩 {#nu0006}

엔트리 파일(`nest-cli.json`에 다른 설정이 없으면 `src/main.ts`)은 부트스트랩 함수를 선언하고 호출해야 합니다. 그 안에는 `const app = await NestFactory.create(RootModule);`, 선택적으로 `app.useGlobalPipes/Guards/Interceptors(new X())`, `app.setGlobalPrefix(prefix, { exclude })`, `app.enableShutdownHooks()`, 그리고 `[await] app.listen(port)`가 옵니다. `await app.listen()` 뒤의 문장은 서버가 listen을 시작한 뒤 실행됩니다. 포트는 숫자 리터럴이거나 `process.env.NAME ?? <number>`(또는 `||`)입니다.

```txt
error[NU0006]: `app.enableCors();` is not supported yet
  --> src/main.ts:6:3
```

M9부터 `NestFactory.create(RootModule, options)`는 옵션 객체를 받아 옵션 하나하나를 읽습니다. [`@nestjs/observe`](./packages#nestjs-observe)의 `instrument: ObserveInstrument`(`nest new`가 쓰는 형태), 그리고 Nest 기본값으로 준 Nest 옵션은 아무것도 바꾸지 않으므로 받아들입니다: `abortOnError: true`, `autoFlushLogs: true`, `bodyParser: true`, `bufferLogs: false`, `cors: false`, `forceCloseConnections: false`, `preview: false`, `rawBody: false`, `return503OnClosing: false`, `snapshot: false`. 그 밖의 옵션이나 값은 이유와 함께 그 옵션 위치의 진단이 됩니다. 테스트 픽스처 `crates/nest-ultrafast-cli/tests/fixtures/unsupported-create-options`의 결과입니다.

```txt
error[NU0006]: `ObserveModule` of @nestjs/observe is not an instrument
  --> src/main.ts:6:17
error[NU0006]: `rawBody: true` is not supported yet: the raw request body (`req.rawBody`) is not kept
  --> src/main.ts:8:5
error[NU0006]: the `logger` option of `NestFactory.create()` is not supported yet: the binary writes Nest's logger lines in its own form (docs/diagnostics.md#known-differences), so a logger or log levels cannot be set yet
  --> src/main.ts:9:5
error[NU0006]: `unknownOption` is not an option of `NestFactory.create()` that nest-ultrafast supports
  --> src/main.ts:11:5
```

`cors: true`(CORS는 아직 재현하지 않음), `httpsOptions`(바이너리는 HTTP만 제공), 두 번째 인자로 준 HTTP 어댑터(`new FastifyAdapter()`), `app.listen()`의 host 인자도 여기서 보고합니다.

## NU0007: 지원하지 않는 클래스 멤버 {#nu0007}

프로바이더나 컨트롤러에는 필드, 메서드, `@Inject()` 프로퍼티, 그리고 파라미터를 주입받고 본문이 비어 있는 생성자가 올 수 있습니다. 모듈 클래스에는 static 메서드(동적 모듈)만 올 수 있습니다.

```txt
error[NU0007]: `static` fields are not supported yet
  --> src/cats.controller.ts:29:3
```

그 밖에 클래스 상속(`implements`는 가능), 생성자 본문, 패키지의 주입 데코레이터(`@InjectRepository`), 지원하지 않는 패키지의 서비스(`JwtService`)도 해당합니다.

## NU0008: 프로젝트 설정 {#nu0008}

애플리케이션 루트를 Nest 프로젝트로 읽을 수 없습니다.

```txt
error[NU0008]: entry file src/main.ts is not part of the TypeScript program
  --> src/main.ts:1:1
   = help: check `sourceRoot`/`entryFile` in nest-cli.json and `include` in tsconfig
```

## NU0009: Nest가 시작 시 거부하는 의존성 주입 {#nu0009}

`NestFactory.create()`가 예외를 던지게 만드는 연결입니다. 빌드는 런타임과 같은 컨테이너로 모듈을 해석하고, Nest의 예외 메시지를 한 글자도 바꾸지 않고 문제의 위치에 보고합니다.

```txt
error[NU0009]: Nest cannot create the BModule instance.
The module at index [0] of the BModule "imports" array is undefined.
  --> src/b.module.ts:5:13
   = help: Potential causes:
           - A circular dependency between modules. Use forwardRef() to avoid it. Read more: https://docs.nestjs.com/fundamentals/circular-dependency
           - The module at index [0] is of type "undefined". Check your import statements and the type of the module.

           Scope [AppModule -> AModule]
```

| 픽스처 | 연결 | Nest의 예외 |
| --- | --- | --- |
| `missing-provider` | 보이는 모듈 어디에서도 제공하지 않는 의존성 | `UnknownDependenciesException` |
| `not-exported` | import한 모듈이 제공하지만 export하지 않음 | `UnknownDependenciesException` |
| `interface-token` | 인터페이스 타입 파라미터(토큰이 `Object`) | `UnknownDependenciesException` |
| `provider-cycle` | 두 파일에서 서로를 주입하는 두 프로바이더 | `UndefinedDependencyException` |
| `module-cycle` | 서로를 import하는 두 모듈 | `UndefinedModuleException` |
| `unknown-export` | 제공하지도 import하지도 않은 export | `UnknownExportException` |
| `provider-in-imports` | `imports`에 넣은 `@Injectable()` 클래스 | `InvalidClassModuleException` |
| `declared-later` | 같은 파일 더 아래에서 선언한 의존성 | Node의 `ReferenceError` |
| `unknown-token` | 아무도 제공하지 않는 `@Inject('CONFIG')` | `UnknownDependenciesException` |
| `token-not-exported` | 동적 모듈이 제공하지만 export하지 않는 토큰 | `UnknownDependenciesException` |
| `factory-unknown-symbol` | `inject`가 아무도 제공하지 않는 심볼을 가리키는 `useFactory` | `UnknownDependenciesException` |
| `unknown-export-token` | 모듈이 제공하지 않는 문자열 토큰을 export | `UnknownExportException` |
| `property-token` | 아무도 제공하지 않는 `@Inject('PREFIX')` 프로퍼티 | `UnknownDependenciesException` |
| `existing-missing` | 아무도 제공하지 않는 토큰에 대한 `useExisting` | `UnknownDependenciesException` |

`node difftest/wiring.mjs`는 모든 픽스처에 대해 실제 Nest가 출력하는 것과 이 진단을 비교합니다.

## NU0010: 지원하지 않는 패키지 API나 버전 {#nu0010}

[지원하는 패키지](./packages)에 대해 빌드는 패키지를 사용하는 곳에서 **설치된 버전**과 **API 및 옵션**을 확인합니다. 지원하지 않는 옵션은 각각 이름을 밝힌 별도의 진단이 됩니다.

```txt
error[NU0010]: `renderPath` is not supported yet: the fallback serves every path (`{*any}`)
  --> src/app.module.ts:11:7
error[NU0010]: `ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet
  --> src/app.module.ts:15:5
   = help: nest-ultrafast supports `ServeStaticModule.forRoot()` of @nestjs/serve-static
error[NU0010]: `stores` is not supported yet: nest-ultrafast reproduces the in-memory store of `register()` without stores
  --> src/app.module.ts:35:48
```

`@nestjs/config`와 `@nestjs/observe`(M9)의 예입니다.

```txt
error[NU0010]: `expandVariables` is not supported yet: nest-ultrafast reads env files without dotenv-expand
  --> src/app.module.ts:14:7
error[NU0010]: injecting `KEY` of @nestjs/config is not supported yet
  --> src/cats/cats.controller.ts:7:63
   = help: nest-ultrafast injects `ConfigService` of @nestjs/config
error[NU0010]: `appKey` is not the placeholder 'YOUR_APP_KEY' of `nest new`: with a real key Observe sends telemetry, which nest-ultrafast does not reproduce
  --> src/app.module.ts:25:15
error[NU0010]: `endpoint` configures what Observe sends, and nest-ultrafast does not send telemetry: it reproduces Observe unconnected only
  --> src/app.module.ts:28:7
```

**설치된 버전.** 지원하는 각 패키지, 그 패키지가 실행하는 패키지, 그리고 Nest 코어는 차등 테스트한 버전부터 다음 메이저 전까지(0.x 패키지는 다음 마이너 전까지) 받아들입니다. 그 범위 안의 새 버전은 [drift 워크플로](./verification#the-drift-workflow)가 매일 차등 테스트합니다. 더 낮은 버전, 다음 메이저, 프리릴리스는 사용하는 곳에서 실패합니다. 패키지는 그 호출에서, Nest 코어(`@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express`, `express`, `rxjs`)는 `NestFactory.create()`에서, class-validator와 class-transformer는 `new ValidationPipe()`에서(class-transformer는 `ClassSerializerInterceptor`에서도) 실패합니다. 범위는 [패키지](./packages#version-policy)와 [Nest 코어](./compatibility#what-the-behavior-is-compared-against)에 있습니다. 설치된 `package.json` 하나를 바꾼 테스트 앱들에서 나온 진단이며, 각각 그 앱의 유일한 오류입니다(`help` 줄은 생략).

```txt
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0
  --> src/app.module.ts:4:21
error[NU0010]: @nestjs/core 13.0.0 is installed; nest-ultrafast supports >=12.6.2 <13.0.0
  --> src/main.ts:5:21
error[NU0010]: @nestjs/core runs express 6.0.0, which nest-ultrafast does not reproduce: it supports express >=5.3.0 <6.0.0
  --> src/main.ts:5:21
error[NU0010]: @nestjs/common runs class-validator 0.14.1, which nest-ultrafast does not reproduce: it supports class-validator >=0.15.1 <0.16.0
  --> src/main.ts:7:22
```

`@nestjs/observe`를 연결시킬 값은 빌드가 볼 수 없는 환경에서도 올 수 있습니다. `enabled: false`가 아니면, `OBSERVE_APP_KEY`나 `OBSERVE_APP_SECRET`에 키가 있거나 `OBSERVE_ENDPOINT`가 설정되어 있을 때 바이너리는 listen 전에 종료 상태 1로 멈춥니다(`nest-ultrafast: the environment configures @nestjs/observe to connect and send telemetry (appKey is taken from OBSERVE_APP_KEY, which is a key), ...`). 값은 출력하지 않습니다.

## NU0011: 아직 lowering이 없음 {#nu0011}

두 백엔드는 lowering된 프로그램 하나(LIR, [동작 원리](./how-it-works#engine-mode) 참고)에서 빌드합니다. 엔진(기본값인 `nest-ultrafast build`)은 그 프로그램을 실행하고, 네이티브 빌드(`nest-ultrafast build --native`)는 그 프로그램에서 Rust를 출력합니다. lowering이 표현할 수 없는 것은 어느 백엔드를 요청했든 그 구문 위치에서 빌드를 실패시킵니다. 빌드는 코드를 빼먹지 않으며, 스스로 다른 백엔드로 바꿔 빌드하지도 않습니다. 그 구문도 다른 모든 검사를 먼저 통과해야 하므로, 다른 진단이 있는 프로그램은 그 진단을 보고합니다.

lowering은 번역기가 지원하는 모든 것을 다룹니다. 가드, 인터셉터, 파이프(`ExecutionContext`, `Reflector`, `request.query`, `next.handle()`, RxJS `pipe()` 포함), `APP_*` 프로바이더, `new`로 만드는 클래스, 지원하는 패키지입니다. 남은 것은 LIR에 해당 명령이 없는 구문이며, 메서드 위치에서 보고됩니다. 값으로 쓰인 화살표 함수, 화살표 함수가 아닌 콜백, `ExecutionContext`나 `CallHandler`를 받는 메서드의 호출, 그리고 lowering이 미들웨어를 기술할 수 없는 패키지 모듈(모듈 호출 위치)입니다.

```txt
error[NU0011]: an arrow function used as a value is not supported yet
  --> src/cats.controller.ts:15:3
   = help: nest-ultrafast lowers an application once for both backends (the native build and `--engine`), and this has no lowering yet
```

::: info 지금은 어떤 앱도 도달하지 않음
프론트엔드가 앞의 세 구문을 애플리케이션에서 이미 거부하고(`NU0004`), 지원하는 모든 패키지가 자기 미들웨어를 기술하므로, `NU0011`에 도달하는 차등 테스트 앱은 없습니다. 번역기 테스트가 손으로 쓴 IR로 이 진단을 확인합니다. 계층 사이의 빈틈을 막는 안전장치입니다.
:::

help 줄은 엔진 모드를 M7 이전의 플래그인 `--engine`으로 부르며, 이 플래그는 지금도 받아들입니다.

엔진 바이너리 자체의 문제(없음, 다른 LIR 버전, 엔진이 아닌 파일)는 애플리케이션 소스에 관한 것이 아니므로 코드 없는 빌드 오류입니다. 애플리케이션 자체의 진단 다음에 나오며, 엔진이 없으면 해결 방법을 알려 줍니다.

```txt
error: cannot find the nest-ultrafast engine at <checkout>/target/release/nest-ultrafast-engine: build it with `cargo build --release -p nest-ultrafast-engine`, or set NEST_ULTRAFAST_ENGINE to an engine binary (or build with `--native`, which compiles the application with cargo instead)
```

cargo가 없는 머신에서 `--native`로 빌드하면 ``cannot run `cargo`: Rust (cargo) is needed only for `--native` builds; install it (https://rustup.rs) or build without `--native` (engine mode needs no Rust)``로 멈춥니다.

## 기계가 읽는 출력: `check --json` {#machine-readable-output}

`main`에 있으며 아직 배포하지 않았습니다(0.2.1에는 없음). `nest-ultrafast check --json`은 결과를 stderr의 텍스트 대신 stdout에 JSON 문서 하나로 출력하며, 종료 상태는 같고 stderr에는 아무것도 쓰지 않습니다. 지원하는 앱은 `"status":"supported"`와 개수, 그리고 쓰는 지원 패키지를 줍니다. 지원하지 않는 앱은 `"status":"unsupported"`, 문제를 보고한 `stage`(`frontend`, `wiring`, `lowering`), 그리고 모든 진단을 `code`, `message`, `file`, `line`, `column`, 도움말이 있으면 `help`와 함께 줍니다. 사용법이나 환경 문제는 `"status":"error"`와 메시지를 줍니다. 다음은 `main`에서 빌드한 CLI의 실제 출력입니다(macOS arm64, 2026-12-15). 지원하지 않는 앱의 줄에는 테스트 픽스처의 진단 10개가 모두 들어 있지만 여기서는 두 개만 보이고 도움말은 잘랐습니다.

```bash
$ nest-ultrafast check --json --app difftest/apps/bootstrap          # exit 0
{"controllers":8,"modules":3,"packages":[],"providers":3,"routes":26,"status":"supported"}
$ nest-ultrafast check --json --app crates/nest-ultrafast-cli/tests/fixtures/unsupported   # exit 1
{"diagnostics":[{"code":"NU0006","column":3,"file":"src/main.ts","help":"bootstrap supports `NestFactory.create(AppModule)`, ...","line":6,"message":"`app.enableCors();` is not supported yet"},{"code":"NU0007","column":3,"file":"src/cats.controller.ts","line":29,"message":"`static` fields are not supported yet"}, ...],"stage":"frontend","status":"unsupported"}
$ nest-ultrafast check --json --app /nonexistent-dir                  # exit 2
{"error":"no application at /nonexistent-dir: No such file or directory (os error 2)","status":"error"}
```

[실제 앱 코퍼스](./verification#the-real-app-corpus)가 모든 앱에서 이 출력을 읽습니다.

## 설치와 명령줄 오류 {#installation-and-command-line-errors}

설치나 명령줄에 관한 오류에도 코드가 없습니다. `error:` 한 줄이며, 아무것도 쓰지 않습니다. `check`는 애플리케이션을 지원하면 0, 빌드와 같은 진단을 출력하면 1, 애플리케이션을 살펴볼 수 없으면 2로 종료합니다. 가장 흔한 것들은 다음과 같습니다.

```txt
error: `--native` compiles the application against the Rust sources of the runtime crate, which the npm package does not ship: build without `--native` (no Rust needed), or from a checkout of https://github.com/junjuny0227/nest-ultrafast (`cargo run --release -p nest-ultrafast-cli -- build --native --app <dir>`), or set NEST_ULTRAFAST_RUNTIME to that checkout's crates/nest-ultrafast-runtime
error: `--target linux-x64-musl` needs the linux-x64-musl engine, which is in the @nest-ultrafast/linux-x64-musl package, and that is not installed (npm installs only this machine's): install it with `npm i --no-save --force @nest-ultrafast/linux-x64-musl@0.1.0` (npm refuses a package for another platform without `--force`; `--no-save` keeps it out of package.json, where every later `npm install` would need `--force` too), or set NEST_ULTRAFAST_ENGINE to a linux-x64-musl engine
```

npm 런처 자체의 오류(Windows, 패키지가 없는 플랫폼, 설치되지 않은 플랫폼 패키지)는 `nest-ultrafast:`로 시작하고 상태 코드 2로 종료합니다. [플랫폼](./deployment#platforms)을 참고하세요. 모든 메시지는 [docs/diagnostics.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#installation-check-and---target-errors)에 있습니다.

## 빌드가 볼 수 없는 요청 {#requests-the-build-cannot-see}

진단은 소스 코드를 다룹니다. 몇 가지 *요청*은 nest-ultrafast가 아직 구현하지 않은 파싱이 필요합니다. 바이너리는 추측하지 않고 `500 {"statusCode":500,"message":"Internal server error"}`로 응답하며 이유를 stderr에 씁니다. 목록은 [알려진 차이](./compatibility#requests-the-binary-answers-with-a-500)에 있습니다.

모든 코드의 모든 메시지를 담은 전체 레퍼런스는 저장소의 [docs/diagnostics.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md)입니다.
