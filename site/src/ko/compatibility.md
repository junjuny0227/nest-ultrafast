---
title: 알려진 차이
description: nest-ultrafast가 의도적으로 재현하지 않는 것, 500으로 응답하는 요청, 그리고 동작을 비교한 기준 버전.
---

# 알려진 차이

nest-ultrafast는 정확히 번역할 수 없는 소스 코드에 대해 빌드를 실패시킵니다. 하지만 소스에 드러나지 않는 차이도 있습니다. 어떤 차이도 조용히 숨지 않도록 여기에 정리합니다.

## 비교 기준 {#what-the-behavior-is-compared-against}

[차등 테스트](./verification)는 **Express 5.3.0** 위의 `@nestjs/platform-express`, **NestJS 12.6.3**, **Node 26**과 비교하며, 모든 코퍼스 샘플이 고정한 버전인 NestJS 12.6.2에서도 0.2.1의 차등 테스트 전체가 일치했습니다(두 빌드 모드 모두 656/656, macOS arm64, Apple M5, Node 26.13.0). `ValidationPipe`는 class-validator 0.15.1과 class-transformer 0.5.1 기준으로 재현합니다. 기본 `nest new` 앱은 `@nestjs/cli` 12.0.15가 만드는 그대로 확인했고, CI 워크플로가 push마다·매일 최신 12.x로 새 앱을 확인합니다.

M12부터(`main`) nest-ultrafast가 실행하는 [JavaScript 표준 라이브러리 호출](#standard-library)은 차등 테스트의 실제 Nest가 도는 **Node 26**(V8 14.6, Unicode 18.0)과 비교합니다. Rust 테스트의 생성 입력과 `stdlib-*` 차등 테스트 앱으로 비교합니다. V8이나 Node가 버전마다 다르게 동작하는 곳에서는 Node 26을 따릅니다. 원소가 8개보다 적은 `Array.prototype.sort`는 V8 14.6의 이진 삽입 정렬이 고르는 쌍으로 비교 함수를 부르는데, Node 22와 24(V8 12.4와 13.6)는 거기서 TimSort의 run을 돌려 다른 쌍으로 부릅니다(일관된 비교 함수라면 결과 순서는 같습니다). `toUpperCase`/`toLowerCase`는 Unicode 18.0의 매핑을 씁니다(Node 22는 Unicode 17.0). `new URLSearchParams(null)`은 `null=`입니다. CI는 Node 22로 돌기 때문에, 그 테스트와 케이스는 이런 입력을 피합니다.

0.2.1부터 빌드는 앱이 `NestFactory.create()`를 호출하는 곳에서 Nest 코어를 [지원하는 패키지](./packages#version-policy)와 같은 방식으로 확인합니다. 각각 테스트한 버전부터 다음 메이저 전까지(0.x 패키지는 다음 마이너 전까지) 받아들입니다.

| 확인하는 것 | 범위 |
| --- | --- |
| `@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express` | `>=12.6.2 <13.0.0` |
| `express`(`@nestjs/platform-express`가 로드) | `>=5.3.0 <6.0.0` |
| `rxjs`(핸들러와 인터셉터의 observable) | `>=7.8.2 <8.0.0` |
| `class-validator`, `class-transformer`(`new ValidationPipe()`가 있는 곳) | `>=0.15.1 <0.16.0`, `>=0.5.1 <0.6.0` |
| `class-transformer`(`ClassSerializerInterceptor`가 있는 곳) | `>=0.5.1 <0.6.0` |

그 밖의 설치된 버전과 모든 프리릴리스는 [`NU0010`](./diagnostics#nu0010)으로 빌드를 실패시킵니다. 0.2.0이 빌드하던 NestJS 12.0~12.6.1 앱은 이제 실패합니다. 그 버전들은 테스트한 적이 없기 때문입니다. Express 자신의 의존성(qs, body-parser, router, path-to-regexp 등)은 하나하나 확인하지 않습니다. [drift 워크플로](./verification#the-drift-workflow)가 매일 모든 범위의 최신 버전과 그에 따라 Express가 해석하는 버전을 설치하고 두 모드로 차등 테스트를 실행합니다.

두 빌드 방식을 모두 비교합니다. 기본값인 [엔진 모드](./how-it-works#engine-mode)와 네이티브 빌드(`--native`)는 같은 런타임에서 같은 lowering된 프로그램을 실행하고, 차등 테스트와 코퍼스의 같은 케이스에서 실제 Nest와 일치하며, 아래의 차이는 두 방식 모두에 해당합니다. lowering이 표현할 수 없는 것은 두 방식 모두에서 `NU0011`로 실패합니다.

## 바이너리가 500으로 응답하는 요청 {#requests-the-binary-answers-with-a-500}

몇 가지 요청은 nest-ultrafast가 아직 구현하지 않은 파싱이 필요합니다. 바이너리는 추측하지 않고 `500 {"statusCode":500,"message":"Internal server error"}`로 응답하며 이유를 stderr에 씁니다(`nest-ultrafast: answered POST /x with a 500: nest-ultrafast does not support ... yet`). 실제 Nest는 이런 요청에 정상적으로 응답합니다.

- 대괄호 키가 있는 urlencoded 본문(`a[b]=c`, `a[]=1`). `qs`는 이를 중첩 객체와 배열로 바꿉니다.
- `Content-Encoding: gzip`, `deflate`, `br`, `zstd`인 요청 본문.
- UTF-16이나 UTF-32(또는 UTF-7) charset의 JSON 본문.
- 앞선 `ValidationPipe`가 거부하지 않은 JSON 배열 본문이 `whitelist`가 켜진 `ValidationPipe`에 도달하는 경우, 그리고 JavaScript 내장 타입이 아닌 다른 패키지의 클래스로 타입이 지정된 파라미터의 `ValidationPipe`.
- HTTP 날짜도 UTC ISO 8601도 아니면서 숫자를 포함한 날짜를 담은 정적 파일 조건부 요청(`send`는 훨씬 많은 형식을 받아들이는 V8의 `Date.parse`로 읽습니다).

## 재현하지 않는 동작 {#behavior-that-is-not-reproduced}

- **Node에서는 파이프라인된 요청이 교차합니다.** HTTP/1.1 클라이언트가 한 연결에 여러 요청을 파이프라인으로 보내 한 번의 TCP read로 도착하면, Node는 같은 이벤트 루프 콜백에서 모든 핸들러를 시작하므로 `await`이 서로 교차합니다. nest-ultrafast는 한 연결의 파이프라인 요청을 하나씩 처리합니다. 서로 다른 연결의 요청은 양쪽 모두 교차하지 않습니다. 브라우저는 파이프라이닝을 쓰지 않습니다.
- **가드, 인터셉터, 파이프는 realm lock 아래에서 실행됩니다.** 두 요청의 인터셉터는 교차하지 않습니다(Node에서는 실제 I/O 주변에서 교차할 수 있지만, 지원하는 부분집합에는 실제 I/O가 없습니다).
- **`ValidationPipe`는 실행하는 것이 아니라 재현한 것입니다.** 다른 버전의 class-validator는 메시지 표현이 다를 수 있습니다.
- **프로바이더 생성 순서.** Nest는 모듈의 모든 프로바이더를 한꺼번에 로드하기 시작하고 각자 의존성을 기다립니다. nest-ultrafast는 의존성 다음에 하나씩 만듭니다. 이 순서는 팩토리의 부수 효과와, M10부터는 생성자 본문과 필드 초기화식의 부수 효과로만 관찰됩니다. `difftest/apps/module-scope`가 한 모듈의 프로바이더 다섯 개와 컨트롤러 세 개의 순서를 확인하며, 일치합니다. 라이프사이클 훅은 Nest의 순서를 지킵니다.
- **모듈 수준 코드는 번역된 코드가 읽는 곳에서만 실행합니다**(M10). Node는 로드하는 모든 파일의 최상위 문장을 모두 실행합니다. nest-ultrafast는 번역된 코드가 읽는 모듈 수준 값(`const`, `enum`, static 필드)만 Node의 순서대로, 다른 무엇보다 먼저 평가합니다. 부수 효과가 있는 최상위 문장이나 읽지 않는 `const`는 재현하지 않으며, throw하는 모듈 수준 값은 바이너리 자신의 줄과 상태 코드 1로 시작을 멈춥니다.
- **중첩 동적 모듈**은 동시에가 아니라 레벨별로 추가합니다. 테스트한 형태(한 레벨)에서는 순서가 같습니다.
- **`console.log`의 열 너비.** `util.inspect`가 항목이 여섯 개를 넘는 배열을 열로 맞출 때, 드문 전각·폭 없는 문자는 열 패딩이 다를 수 있습니다.
- **종료: 시그널은 Unix에서만.** `app.enableShutdownHooks()`는 Unix에서 `signal(2)`로 시그널을 받으며, 다른 시스템에서는 시그널을 받지 않습니다. 예외를 던지는 종료 훅은 Nest의 스택 포함 `Logger.error` 대신 `nest-ultrafast: X.onModuleDestroy() threw ...`로 로그를 남깁니다.
- **`ClassSerializerInterceptor`는 실행하는 것이 아니라 재현한 것입니다.** 빌드가 받아들이는 데코레이터에 대해서입니다.
- **`@nestjs/serve-static`은 실행하는 것이 아니라 재현한 것입니다.** 파일은 `send`처럼 통째로 읽어 `Content-Length`와 함께 보내지만 스트리밍하지는 않습니다. 보내는 도중 바뀌는 파일이나 첫 바이트 이후의 읽기 오류는 다르게 끝납니다.
- **Nest 로거 줄은 바이너리 고유의 형태입니다.** 바이너리는 Nest의 시작 로그(`[NestFactory]`, `[InstanceLoader]`, `[RoutesResolver]` 등, Observe가 더하는 모듈의 줄 포함)를 출력하지 않습니다. 바이너리가 Nest 로거로 쓰는 줄(예외의 오류, Observe의 안내문, 0.3.0부터는 `main.ts`에 있는 애플리케이션 자체의 `Logger` 줄, 그리고 M10부터는 프로바이더와 컨트롤러의 `Logger` 필드가 쓰는 줄)은 Nest의 `[Nest] <pid> - <date>` 접두사와 스택 없이 `nest-ultrafast: LEVEL [Context] message` 형태로 stderr에 갑니다. Nest는 `VERBOSE`, `DEBUG`, `LOG`, `WARN`을 stdout에 씁니다. 어떤 줄이 출력되는지와 그 문구는 Nest와 같으며, `difftest/observe.mjs`, `difftest/startup.mjs`, `difftest/logs.mjs`가 Nest와 비교합니다. `{ timestamp: true }` 로거의 ` +<ms>ms`는 Nest에 있을 때만 붙고, 그 숫자는 바이너리 자신의 시간입니다.
- **`NestFactory.create()`가 인스턴스를 만드는 중에 실패하는 시작, `.catch()` 핸들러가 있을 때**(0.3.0부터, 차등 테스트하지 않음). Nest의 기본값 `abortOnError: true`에서는 거기서 생성자나 팩토리가 throw하면 Nest가 오류를 로그로 남기고 핸들러를 실행하지 않은 채 상태 코드 1로 종료합니다. 바이너리는 핸들러를 실행하고 그 상태 코드로 종료합니다. 그 뒤에 실패하는 시작(라이프사이클 훅, 포트, 호스트, `listen()` 뒤의 문장)은 양쪽이 같고 차등 테스트합니다.
- **실패한 시작이 애플리케이션의 줄 말고 쓰는 것**(0.3.0부터). 바이너리는 자신의 줄을 stderr에 씁니다. listen하면 `nest-ultrafast: listening on port <n>`을, 시작이 실패하면 그 이유를 말하는 줄(`nest-ultrafast: Address already in use (os error 48)`)을 씁니다. Node는 `.catch()` 핸들러가 거부를 처리하면 자기 줄을 쓰지 않고, 핸들러가 없으면 오류를 스택과 함께 출력합니다. `.catch()` 핸들러의 `console` 줄과 `Logger` 줄은 양쪽이 같습니다. `difftest/startup.mjs`가 실패한 모든 시작의 stdout, stderr, 로거 줄을 비교하며, 바이너리 자신의 `nest-ultrafast:` 줄과 Node의 처리되지 않은 거부 보고는 빼고 비교합니다.
- **숫자가 아닌, 설정에서 읽은 포트.** `ConfigService`에서 읽은 숫자가 아닌 문자열을 `app.listen()`에 주면 Node는 그 이름의 Unix 소켓이나 named pipe에서 listen합니다. 바이너리는 그렇다고 알리는 메시지와 함께 시작을 거부합니다.
- **`any` 타입의 `Logger` 인자.** 부트스트랩의 `Logger` 줄에 넘긴 객체는 타입이 그렇다고 말하면 빌드 진단입니다. `any` 타입인데 실행해 보니 객체인 값은, 지원하지 않는다는 런타임 오류로 시작을 실패시킵니다. 메서드 본문에서는(M10) `any`나 `unknown` 타입의 인자가 빌드 진단입니다.
- **`@nestjs/observe`는 연결되지 않은 상태로만 재현합니다.** 프로세스 안에서 기록하는 span은 재현하지 않습니다. 연결되지 않은 상태에서는 아무도 읽지 않기 때문입니다. Observe 브라우저 SDK의 `traceparent`를 가진 요청은 무작위 UUIDv7을 trace id로 받는데, Observe라면 SDK의 id를 다시 씁니다(로그 줄에서만 보임). 환경에 키 하나만 설정하면 바이너리는 시작할 때 멈추지만, Observe라면 경고하고 아무것도 보내지 않습니다.
- **`@nestjs/config`는 애플리케이션 코드가 실행되기 전에 env 파일을 읽습니다.** Node는 `ConfigModule.forRoot()`를 호출하는 파일이 로드될 때, 그 파일이 import하는 파일들 다음에 읽습니다. 그래서 더 먼저 로드되는 파일에서 실행되는 코드는 Node에서는 파일의 변수를 못 보지만 바이너리에서는 봅니다. 팩토리, `app.listen(process.env.PORT)`, 핸들러는 양쪽에서 같은 `process.env`를 봅니다. 바이너리의 `process.env`는 자체 뷰이며 운영체제 환경에는 쓰지 않습니다.
- **`@nestjs/config`의 설정은 각 `ConfigService`가 만들어질 때 합칩니다.** Nest는 `forFeature()`의 `ConfigService`와 단독으로 import한 `ConfigModule`의 `ConfigService`가 `forRoot()`의 `load` 팩토리를 기다리게 하지만, 바이너리는 각 모듈의 `ConfigService`가 만들어질 때 그 모듈의 팩토리를 합칩니다. 시작 중에 다른 모듈의 설정을 읽는 생성자나 팩토리는 그 설정을 못 볼 수 있습니다. 핸들러와 라이프사이클 훅은 항상 전부 봅니다.

::: info 참고
Nest 자신의 로거 줄(`[Nest] ... LOG`)은 차등 테스트의 `run.mjs`가 비교하지 않습니다. stdout은 이를 요청한 케이스(`"stdout": true`)에서만 비교하고, stderr는 비교하지 않습니다. `@nestjs/observe`가 더하는 줄은 `difftest/observe.mjs`가 비교합니다.
:::

0.4.0(M10)부터:

- **V8이 소스에서 만드는 `TypeError` 텍스트.** `null`이나 `undefined`를 구조 분해하거나 iterable이 아닌 값을 순회하면 Nest와 같은 500으로 응답합니다. `ExceptionsHandler` 줄에는 V8의 메시지가 들어가며, V8이 출력하는 방식으로 식을 표기합니다. nest-ultrafast는 이름, `this`, 프로퍼티 체인, 호출, `await`를 V8처럼 출력하지만, 다른 식에서는 텍스트가 다를 수 있습니다.
- **`HttpException`이 아닌 오류: 500은 Nest와 같고 로그 줄에 스택이 없습니다.** Nest는 `ERROR [ExceptionsHandler] Error: boom` 다음에 V8 스택 프레임(컴파일된 JavaScript의 경로와 줄 번호, 바이너리에는 없는 것)을 씁니다. 바이너리는 앞부분만 쓰고 프레임은 쓰지 않습니다. `difftest/logs.mjs`는 정확히 그 프레임만 가립니다.
- **응답을 보내지 않는 `@Res()` 핸들러.** Node는 클라이언트나 타임아웃이 포기할 때까지 요청을 열어 둡니다. 바이너리는 500으로 응답하고 이유를 로그에 씁니다.
- **`@Res()`의 응답은 핸들러가 끝날 때 나갑니다.** Node는 `res.json()`을 부를 때 씁니다. 시간만 다릅니다. 보낸 뒤에 헤더를 설정하거나 두 번째 응답을 보내면 Node는 `ERR_HTTP_HEADERS_SENT`를 throw하고 Nest는 로그만 남깁니다. 클라이언트는 양쪽 모두 첫 응답을 받으며, 바이너리의 로그 줄은 고유한 형태입니다.
- **출력 가능한 ASCII가 아닌 헤더 값과 요청 대상.** 핸들러가 다른 문자로 설정한 헤더 값, 그리고 Express가 Node의 옛 `url.parse()`로 읽는 요청 대상의 `req.path`는 로그를 남기는 500으로 응답합니다. `redirect('')`는 `express deprecated` 경고를 쓰지 않습니다.

0.5.0(M11)부터:

- **애플리케이션이 출력하는 잡은 오류에도 스택 프레임이 없습니다.** `this.logger.error('failed', e)`, `this.logger.error(msg, e.stack)`, `console.error(e)`는 V8 프레임 앞까지 Node가 쓰는 것을 씁니다. 스택의 첫 줄들(`Error: boom`, `TokenExpiredError: jwt expired`), 그다음 `util.inspect`가 나열하는 오류 자신의 속성(`HttpException`의 `response`, `status`, `options`, jsonwebtoken의 `expiredAt`)입니다. Node는 그 둘 사이에 프레임을 쓰고 바이너리는 쓰지 않으며, 속성을 여는 ` {`를 첫 부분 끝에 씁니다. `difftest/logs.mjs`는 프레임만 가립니다. 잡은 오류를 출력하는 `%` 포맷 문자열의 `console` 호출은 거부합니다(500과 로그 한 줄).
- **시작 실패 때 `ExceptionHandler` 항목에도 프레임이 없습니다.** Nest가 인스턴스를 만드는 동안 생성자가 throw하면(passport-jwt의 `JwtStrategy requires a secret or key`) 둘 다 상태 코드 1로 끝납니다. Nest는 오류를 스택과 함께 기록하고, 바이너리는 자신의 줄(`nest-ultrafast: creating JwtStrategy threw TypeError: JwtStrategy requires a secret or key`)을 씁니다. `difftest/startup.mjs`는 그 프레임을 뺍니다.
- **런타임이 재현하지 않는 오류의 텍스트 읽기는 거부합니다.** 잡은 오류의 `message`, `String(e)`, `e.stack`과 그 출력은 `HttpException`, 애플리케이션이 만든 오류, 이식한 패키지의 오류에 대해 Node의 텍스트입니다. V8이 텍스트를 만드는 오류(`undefined`의 속성 읽기에서 나는 `TypeError`, 스택 오버플로)는 요청이 `500 {"statusCode":500,"message":"Internal server error"}`로 답하고 `nest-ultrafast: answered GET /x with a 500: nest-ultrafast does not support reading the text of a caught error whose text V8 (or a package nest-ultrafast does not port) composes; ...`를 기록합니다. Node라면 V8의 텍스트로 계속합니다. `instanceof`와 `throw e`는 영향이 없습니다. 잡은 문자열(eventemitter2의 `emitAsync('error')`가 문자열로 거부합니다)은 그 자신으로 읽히지만 출력하지는 않습니다.
- **내장 프로토타입의 메서드를 속성으로 읽는 것은 거부합니다.** 평범한 객체의 `payload.sub`(또는 `.at`, `.includes` 등)는 V8처럼 자신의 속성이나 `undefined`입니다. 문자열(평문 페이로드의 JWT), 배열, 그 속성이 없는 클래스 인스턴스에서는 V8이 프로토타입의 함수를 주지만, 바이너리는 로그를 남기는 500으로 답합니다.
- **`JwtService`는 재현하지 않는 키를 거부합니다.** 비밀 키로 쓴 PEM 키나 `KeyObject`, `secretOrKeyProvider`, 폐기 예정인 `secretOrPrivateKey`, UTF-8이 아닌 `encoding`, 토큰에 확인할 `nbf`나 `exp`가 있을 때 숫자가 아닌 truthy `clockTolerance`, 다른 대소문자로 쓴 알고리즘(`hs256`: jsonwebtoken 9.0.2와 9.0.3에서 jwa가 다르게 읽음)은 Node가 서명하거나 검증할 곳에서 로그를 남기는 500으로 답합니다. 배열도 문자열도 아닌 `algorithms` 검증 옵션은 양쪽 모두 500이지만, 바이너리는 Node의 `TypeError` 대신 자신의 로그 줄을 씁니다. HMAC 비밀 키의 jsonwebtoken 9는 그 밖에 모두 재현합니다.
- **텍스트가 V8의 것인 `@OnEvent` 리스너 오류는 바이너리 자신의 로그 줄을 씁니다.** `@nestjs/event-emitter`는 리스너가 throw한 것을 `ERROR [Event] <message>`와 스택으로 기록합니다. 바이너리는 `HttpException`, 애플리케이션의 오류, 이식한 패키지의 오류에 대해 그 줄을(프레임 없이) 쓰고, V8이 텍스트를 만드는 오류에 대해서는 대신 자신의 줄(`nest-ultrafast: the @OnEvent listener ... threw an error whose text nest-ultrafast does not reproduce ...`)을 씁니다. 다른 리스너와 이벤트를 보낸 코드는 Node처럼 계속합니다.
- **passport 자신의 `session` 전략은 거부합니다.** 그 이름의 애플리케이션 전략이 없는 `AuthGuard('session')`은 로그를 남기는 500으로 답합니다. 알 수 없는 이름은 Node와 같은 500(`Unknown authentication strategy`)입니다.

`main`에 있고 아직 배포 전(M12):

- **UTC 밖의 `Date` 로컬 시간은 거부합니다.** Node는 로컬 시간(`UTC`가 없는 getter와 setter, `getTimezoneOffset`, `toString`, 템플릿 안의 `Date`, `new Date(year, month, ...)`, 오프셋 없는 ISO 날짜·시간)을 ICU가 `TZ`에서, 없으면 `/etc/localtime`에서 읽는 시간대로 계산합니다. 바이너리에는 tz 데이터가 없어서, 그 시간대가 UTC일 때만(`TZ=UTC`, `Etc/UTC`, `GMT`와 그 밖의 이름 여덟 개) 로컬 시간을 정확히 재현하고, 그 밖에는 로그를 남기는 500으로 답합니다(`... does not support local time of a Date in the time zone Asia/Seoul ...`). UTC 메서드, `getTime`, `toISOString`, JSON, `Z`나 오프셋이 있는 ISO 문자열은 어느 시간대에서나 정확합니다. 대부분의 서버와 컨테이너처럼 `TZ=UTC`로 바이너리를 실행하세요.
- **V8이 레거시 파서로 읽는 문자열의 `Date.parse`는 거부합니다.** ISO 8601(V8의 ES5 파서, 이식)과 IMF-fixdate 문자열은 정확하고, `2026-1-1`, `2026-01-01 10:00`, `Jan 1 2026`은 로그를 남기는 500입니다.
- **`any`를 거쳐 닿은, nest-ultrafast가 그 종류의 값에는 실행하지 않는 내장 메서드**(배열의 `keys`, 클래스 인스턴스의 `toString`)는 로그를 남기는 500입니다. 그 메서드가 없는 값은 Node와 같이 V8의 `TypeError`를 받습니다.
- **`ClassSerializerInterceptor` 아래의 `Map`이나 `Set`**, 값으로 읽은 `Map`, `Set`, `Buffer`, `URL`의 메서드(`const get = map.get`)는 로그를 남기는 500입니다.
- **바이너리가 담지 못하는 배열과 JSON**: 콜백이 배열을 줄인 `map()`(V8은 구멍을 남김), 1,000단계보다 깊게 중첩된 `flat()`과 `JSON.stringify`, 주입된 인스턴스의 `Object.keys`는 로그를 남기는 500입니다.
- **nest-ultrafast가 재현하는 범위 밖의 Node 내장 기능**: md5, sha1, sha224, sha256, sha384, sha512 밖의 해시 알고리즘, 호스트에 IDNA가 필요한 URL과 모든 `file:` URL, `Buffer`·`URL`·`URLSearchParams`의 속성 대입, `URL`이나 `Hash`의 `console.log`, Node 자체 오류(`ERR_INVALID_ARG_TYPE`, 잡거나 `instanceof`로 확인하는 것은 됨)의 텍스트 읽기는 로그를 남기는 500입니다. 무작위 값(`randomBytes`, `randomUUID`)은 본래 다릅니다.

## JavaScript 표준 라이브러리 {#standard-library}

`main`에 있고 아직 배포 전입니다(M12). 호출은 이름이 아니라 TypeScript가 호출 대상에 대해 찾은 선언(TypeScript `lib.*.d.ts`의 `interface String` 메서드, `@types/node`의 `crypto` 모듈 함수)으로 찾고, V8과 Node 26이 실행하는 그대로 실행하거나, 그 호출을 이름으로 밝히는 위치가 표시된 [`NU0004`](./diagnostics#nu0004)로 빌드를 실패시킵니다. 실행 중에 대신 로그를 남기는 500으로 답하는 것은 [위](#behavior-that-is-not-reproduced)에 있습니다.

| 영역 | 지원 | 빌드에서 거부 |
| --- | --- | --- |
| 문자열 | `trim`/`trimStart`/`trimEnd`, `toLowerCase`/`toUpperCase`, `slice`, `substring`, `substr`, `at`, `charAt`, `charCodeAt`, `codePointAt`, `includes`, `startsWith`, `endsWith`, `indexOf`, `lastIndexOf`, `padStart`/`padEnd`, `repeat`, `concat`, 문자열 인자의 `split`과 `replace`/`replaceAll` | `localeCompare`와 `toLocale*`(ICU 로캘 데이터), `normalize`, `match`/`matchAll`/`search`와 정규식, 함수를 받는 `replace` |
| 숫자와 `Math` | `toFixed`, `toPrecision`, `toString(radix)`; `Number.isFinite`/`isNaN`/`isInteger`/`isSafeInteger`/`parseFloat`/`parseInt`, `parseFloat`, `isFinite`; `Math.abs`/`ceil`/`floor`/`max`/`min`/`random`/`round`/`sign`/`sqrt`/`trunc`와 상수; `encodeURIComponent`, `decodeURIComponent`, `Boolean()` | `toLocaleString`; `Math.pow`, `exp`, `log*`, 삼각함수, `cbrt`, `hypot`(V8 자체의 fdlibm 이식) |
| `Date` | `new Date(...)`, `Date.UTC`, `Date.parse`, `Date.now`; `getTime`, `toISOString`, `toJSON`, `toUTCString`, `getUTC*`/`setUTC*` 메서드, 로컬 `get*`/`set*` 메서드와 `toString`(UTC 시간대에서); 산술, 비교, JSON, `ClassSerializerInterceptor`, `console` 안의 `Date` | `toLocaleString`/`toLocaleDateString`/`toLocaleTimeString`, 함수로 부른 `Date()` |
| `Map`, `Set` | 아무 이터러블의 `new Map`/`new Set`, `get`, `set`, `has`, `delete`, `clear`, `add`, `size`, `keys`, `values`, `entries`, `forEach`, `next()`; V8처럼 살아 있는 `for...of`, spread, 패턴; `Array.from` | `any` 타입 수신자의 메서드, `WeakMap`/`WeakSet`, `Map.groupBy`, ES2025 `Set` 메서드, 이터레이터 헬퍼, 제너레이터나 사용자 이터러블 순회 |
| 배열 | `at`, `concat`, `fill`, `flat`, `includes`, `indexOf`, `lastIndexOf`, `join`, `pop`, `push`, `shift`, `unshift`, `reverse`, `toReversed`, `slice`, `splice`, 콜백을 받는 `forEach`, `every`, `some`, `find`, `findIndex`, `findLast`, `findLastIndex`, `filter`, `map`, `flatMap`, `reduce`/`reduceRight`, `sort`/`toSorted`(V8 TimSort의 이식); `Array.isArray` | `keys`/`values`/`entries`, `with`, `toSpliced`, `copyWithin`, `toString`; 클래스 메서드나 지역 함수 값인 콜백; 비동기 콜백 |
| `Object`, `JSON` | `Object.keys`/`values`/`entries`/`fromEntries`/`hasOwn`; `JSON.parse(text)`, `JSON.stringify(value, replacer, space)` | reviver를 받는 `JSON.parse`, `Object.freeze`/`create`/`defineProperty` |
| Node | `createHash`/`createHmac`(md5, sha1, sha224, sha256, sha384, sha512), `randomBytes(size)`, `timingSafeEqual`, `randomUUID`; `Buffer.from`/`alloc`/`concat`/`byteLength`/`isBuffer`, `toString`, `toJSON`, `equals`, `subarray`, `readInt*`/`readUInt*` 메서드; POSIX `node:path`(`join`, `resolve`, `normalize`, `isAbsolute`, `dirname`, `basename`, `extname`, `relative`); `URL`, `URL.canParse`, `URLSearchParams`; `process.cwd()`; `Promise.allSettled`, `Promise.race` | 콜백을 받는 `randomBytes`, 해시 옵션, `path.win32`, `createCipheriv`와 목록에 없는 함수, `node:fs`와 그 밖의 I/O, `fetch`, `Promise.any` |

## 아직 지원하지 않는 것 {#not-supported-yet}

그 밖에 빌드가 번역하지 않는 모든 것은 위치가 표시된 진단으로 실패합니다. 구성 요소별로는 [개요](./overview/controllers) 페이지를, 모든 코드는 [진단 코드](./diagnostics)를 참고하세요. 현재 가장 큰 빈 곳은 Prisma와 TypeORM, 정규식과 [위](#standard-library)에 없는 나머지 JavaScript 표준 라이브러리, 예외 필터, 애플리케이션의 미들웨어(`app.use()`), 요청 스코프, `forwardRef()`, 아직 진단으로 남은 `main.ts` 형태([`NU0006`](./diagnostics#nu0006): `rawBody: true`, 로거 객체, `enableVersioning()`, `useStaticAssets()`, `bootstrap()`의 `.then()`, 다른 HTTP 어댑터), 그리고 여덟 개의 [지원 패키지](./packages)를 제외한 모든 패키지입니다.
