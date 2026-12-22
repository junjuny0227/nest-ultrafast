---
title: 알려진 차이
description: nest-ultrafast가 의도적으로 재현하지 않는 것, 500으로 응답하는 요청, 그리고 동작을 비교한 기준 버전.
---

# 알려진 차이

nest-ultrafast는 정확히 번역할 수 없는 소스 코드에 대해 빌드를 실패시킵니다. 하지만 소스에 드러나지 않는 차이도 있습니다. 어떤 차이도 조용히 숨지 않도록 여기에 정리합니다.

## 비교 기준 {#what-the-behavior-is-compared-against}

[차등 테스트](./verification)는 **Express 5.3.0** 위의 `@nestjs/platform-express`, **NestJS 12.6.3**, **Node 26**과 비교하며, 모든 코퍼스 샘플이 고정한 버전인 NestJS 12.6.2에서도 0.2.1의 차등 테스트 전체가 일치했습니다(두 빌드 모드 모두 656/656, macOS arm64, Apple M5, Node 26.13.0). 0.10.0(M16)부터는 drift 워크플로의 `floor` 작업이 받아들이는 가장 오래된 릴리스에서 매일 이를 실행합니다. 그때는 `@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express` 12.5.0과 `@nestjs/swagger` 12.1.2였고(`0c6aa64`에서 모드마다 앱 53개 4,327/4,327, `bootstrap`은 그 릴리스에서 다르게 응답하는 형태 때문에 거부), 0.13.0(M18)부터는 12.0.0의 JavaScript인 `@nestjs/core` 12.0.1, `@nestjs/common` 12.0.0, `@nestjs/platform-express` 12.0.1과 express 5.2.1입니다(`5a21bc4`에서 두 모드로 로컬 측정: 거기서 거부되거나 이름을 밝혀 뺀 앱 말고는 차이 없음). `ValidationPipe`는 class-validator 0.15.1과 class-transformer 0.5.1 기준으로 재현합니다. 기본 `nest new` 앱은 `@nestjs/cli` 12.0.15가 만드는 그대로 확인했고, CI 워크플로가 push마다·매일 최신 12.x로 새 앱을 확인합니다.

0.6.0(M12)부터 nest-ultrafast가 실행하는 [JavaScript 표준 라이브러리 호출](#standard-library)은 차등 테스트의 실제 Nest가 도는 **Node 26**(V8 14.6, Unicode 18.0)과 비교합니다. Rust 테스트의 생성 입력과 `stdlib-*` 차등 테스트 앱으로 비교합니다. V8이나 Node가 버전마다 다르게 동작하는 곳에서는 Node 26을 따릅니다. 원소가 8개보다 적은 `Array.prototype.sort`는 V8 14.6의 이진 삽입 정렬이 고르는 쌍으로 비교 함수를 부르는데, Node 22와 24(V8 12.4와 13.6)는 거기서 TimSort의 run을 돌려 다른 쌍으로 부릅니다(일관된 비교 함수라면 결과 순서는 같습니다). `toUpperCase`/`toLowerCase`는 Unicode 18.0의 매핑을 씁니다(Node 22는 Unicode 17.0). `new URLSearchParams(null)`은 `null=`입니다. CI는 Node 22로 돌기 때문에, 그 테스트와 케이스는 이런 입력을 피합니다.

0.7.0(M13)부터 [TypeORM을 통한 Postgres](#typeorm)는 `@nestjs/typeorm` 12.0.3, **TypeORM 1.1.3**, **node-pg 8.23.1**과 **PostgreSQL 18.7**(npm `embedded-postgres`, 로컬과 CI에서 같은 서버)에 대고 비교합니다. 응답, 각 쪽이 보낸 모든 문장, 끝난 뒤의 테이블 내용입니다. scrape-dojo가 설치하는 버전인 TypeORM 0.3.31과 pg 8.21.0도 저장소 밖의 짝 실행으로 비교했습니다.

0.8.0(M14)부터 [Prisma 7](#prisma)은 **Prisma 7.10.1**(`@prisma/client`, `prisma`, `@prisma/adapter-pg`, prisma-client-js 생성기)과 node-pg 8.23.1로 같은 PostgreSQL 18.7에 대고 같은 세 가지로 비교합니다. 쿼리 컴파일러는 7.10.1 클라이언트가 싣는 엔진(`d1b3f37`)의 Prisma 자체 crate이므로 그 계획은 구조상 Prisma의 것입니다. 그 주변의 클라이언트 TypeScript는 포팅했고, 문장 로그가 그 포팅을 확인합니다.

0.13.0(M18)부터 Nest 코어를 **12.0.0**부터 받아들입니다. 12.0.0부터 12.5.0까지 각 릴리스를 diff하고 실제 Nest로 probe했으며, 서브셋 애플리케이션에서 릴리스마다 다른 곳에서는 바이너리가 설치된 릴리스처럼 응답하거나(수정마다 스위치 하나, Nest가 로드하는 패키지로부터 빌드할 때 계산), 두 릴리스를 지목하며 그 형태를 거부합니다([패키지](./packages#version-policy), [표](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix)).

0.12.0(M17)부터 [예약 작업과 요청 제한](#scheduled-jobs-and-rate-limiting)은 **cron 4.4.0**과 luxon 3.7.2 위의 **`@nestjs/schedule` 12.0.4**, **`@nestjs/throttler` 6.8.0**과 비교하고, 하한인 schedule 12.0.0과 throttler 6.6.0(6.7.0, 6.7.1도)에서도 비교합니다. cron의 시간 계산은 생성한 테스트로 Node의 cron, luxon과, 작업이 쓰는 줄은 두 프로그램을 같은 순간에 시작하는 `difftest/schedule.mjs`로, throttler의 응답은 차등 테스트로 비교합니다. 시간대는 오라클 Node의 ICU가 가진 IANA 데이터베이스 tz 2026e(Node 26.15.0과 22.24.0 모두)를 바이너리에 넣어 씁니다. M17b(0.14.0으로 배포)는 Node에서 각 복사본과 비교하는 cron 4.4.1과 4.4.2, 그리고 애플리케이션이 실행 중에 만드는 작업과 Node의 타이머 전역을 더하며, 이들은 차등 테스트 앱 `schedule-dynamic`, `schedule-cron-442`, `timers`와 `difftest/schedule.mjs`(cron이 출력하는 줄, 타이머의 오류가 끝내는 프로세스)로 비교합니다.

0.2.1부터 빌드는 앱이 `NestFactory.create()`를 호출하는 곳에서 Nest 코어를 [지원하는 패키지](./packages#version-policy)와 같은 방식으로 확인합니다. 각각 테스트한 버전부터 다음 메이저 전까지(0.x 패키지는 다음 마이너 전까지) 받아들입니다.

| 확인하는 것 | 범위 |
| --- | --- |
| `@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express` | `>=12.0.0 <13.0.0`(0.13.0(M18)부터. 0.10.0부터 0.12.0까지 `>=12.5.0`, 0.9.0은 `>=12.6.2`) |
| `express`(`@nestjs/platform-express`가 로드) | `>=5.2.1 <6.0.0`(M18부터. 그 전은 `>=5.3.0`) |
| `rxjs`(핸들러와 인터셉터의 observable) | `>=7.8.2 <8.0.0` |
| `class-validator`, `class-transformer`(`new ValidationPipe()`가 있는 곳) | `>=0.15.1 <0.16.0`, `>=0.5.1 <0.6.0` |
| `class-transformer`(`ClassSerializerInterceptor`가 있는 곳) | `>=0.5.1 <0.6.0` |

그 밖의 설치된 버전과 모든 프리릴리스는 [`NU0010`](./diagnostics#nu0010)으로 빌드를 실패시킵니다. 0.2.0이 빌드하던 NestJS 12.0~12.6.1 앱은 0.2.1부터 실패했습니다. 그 버전들은 테스트한 적이 없기 때문입니다(M16부터 M17까지는 12.0~12.4.x, M18부터는 모든 12.x를 받아들임). lockfile이 예전 body-parser(2.3.0)나 qs(6.16.1)를 유지하는 12.0~12.4 앱은 Nest 검사를 통과하고도 부트스트랩이 Express의 파서를 쓰는 곳에서 그 패키지를 지목하는 위치 표시 `NU0006`으로 멈출 수 있습니다. 그 패키지를 `npm update`하면 해결됩니다([Express가 실행하는 것](./packages#version-policy)). 하한과 최신 릴리스 사이에서 서브셋의 동작을 바꾼 릴리스는 새 쪽으로 재현하고, 그보다 오래된 릴리스가 설치돼 있으면 다르게 응답하는 형태마다 두 버전을 짚어 거부합니다([수정 전 릴리스](./packages#version-policy)). Express 자신의 의존성(qs, body-parser, router, path-to-regexp 등)은 하나하나 확인하지 않습니다. [drift 워크플로](./verification#the-drift-workflow)가 매일 모든 범위의 최신 버전과 그에 따라 Express가 해석하는 버전을 설치하고 두 모드로 차등 테스트를 실행합니다.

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
- **모듈 수준 코드는 번역된 코드가 읽는 곳에서만 실행합니다**(M10). Node는 로드하는 모든 파일의 최상위 문장을 모두 실행합니다. nest-ultrafast는 번역된 코드가 읽는 모듈 수준 값(`const`, `enum`, static 필드)만 Node의 순서대로, 다른 무엇보다 먼저 평가합니다. 진입 파일의 최상위는 코드로 실행합니다. `main`에 있고 0.15.0으로 배포 예정인 변경으로, 다른 파일의 나머지 최상위 코드는 조용히 건너뛰지 않고 위치가 표시된 [`NU0004`](./diagnostics#nu0004)입니다: 문장(호출, 대입, `if`/`for`/`try`, `throw`, 최상위 `await`), 애플리케이션 코드나 `console`, `Logger`, `process`를 호출해 계산되는 읽지 않는 `const`, 모듈 수준 값 안의 `await`. 번역된 코드가 읽지 않는, 그런 효과가 있는 static 필드 초기화식과 `static { }` 블록(Node는 클래스가 정의될 때 실행합니다), 자신이 만들지 않은 값을 바꾸는 내장 함수 호출(`list.push(4)`, `Object.assign(defaults, ...)`, `Object.assign(process.env, ...)`), 효과가 있는 애플리케이션의 데코레이터, `extends` 식, 계산된 이름, `enum` 멤버(레지스트리 데코레이터, `process.env`에 쓰는 데코레이터)도 마찬가지이며, 이것들은 전에는 알리지 않고 실행하지 않았습니다. `31fb6a2`부터 이 검사는 기본 거부(default-deny)입니다: 그런 코드는 모든 부분이 효과가 없는 형태의 명시적 목록에 있을 때만 통과하고, 호출이나 데코레이터가 닿는 함수는 TypeScript의 심볼로 찾습니다. 그래서 모든 대입 연산자(`*=`, `??=`), 별칭이나 구조 분해나 콜백의 매개변수로 닿는 `console.log`와 `Object.assign`, 별칭으로 닿거나 `applyDecorators()`가 적용하는 애플리케이션의 데코레이터, 효과가 있는 패키지 데코레이터의 인자, 최상위 `using`도 거부합니다. 일부러 실행하지도 거부하지도 않는 것: 패키지의 코드(`const x = dayjs.extend(utc)`처럼 패키지 호출이나 `new`로만 계산되는 읽지 않는 값이나 static 필드, 패키지의 데코레이터, 워크스페이스 라이브러리의 `.d.ts` 빌드, 패키지가 타입을 선언하는 함수)로, 그 코드가 실행하는 애플리케이션의 콜백도 포함합니다. 코퍼스, 샘플, difftest 앱에서 그런 값은 빌더와 생성자(`z.object()`, `createParamDecorator()`)이고, 패키지에 무언가를 등록하는 호출은 문장으로만 나오며 그것은 거부됩니다. 로드 시점 코드가 실행되는 동안 소스에 호출 없이 JavaScript가 부르는 애플리케이션 코드(getter나 setter, 연산자나 템플릿을 통한 `toString()`/`valueOf()`, `toJSON()`, `instanceof`를 통한 `Symbol.hasInstance`, 스프레드나 `for...of`나 `new Map(iterable)`을 통한 이터레이터, thenable의 `then()`)와, 로드 시점 코드가 잡지 않고 도달하는 `throw`(Node는 애플리케이션이 시작하기 전에 로드에 실패해 상태 코드 1로 끝나고, 바이너리는 시작합니다)도 보지 못합니다. 번역된 코드가 읽는 모듈 수준 값이 throw하면 바이너리 자신의 줄과 상태 코드 1로 시작을 멈춥니다.
- **중첩 동적 모듈**은 동시에가 아니라 레벨별로 추가합니다. 테스트한 형태(한 레벨)에서는 순서가 같습니다.
- **`console.log`의 열 너비.** `util.inspect`가 항목이 여섯 개를 넘는 배열을 열로 맞출 때, 드문 전각·폭 없는 문자는 열 패딩이 다를 수 있습니다.
- **종료: 시그널은 Unix에서만.** `app.enableShutdownHooks()`는 Unix에서 `signal(2)`로 시그널을 받으며, 다른 시스템에서는 시그널을 받지 않습니다. 예외를 던지는 종료 훅은 Nest의 스택 포함 `Logger.error` 대신 `nest-ultrafast: X.onModuleDestroy() threw ...`로 로그를 남깁니다.
- **`ClassSerializerInterceptor`는 실행하는 것이 아니라 재현한 것입니다.** 빌드가 받아들이는 데코레이터에 대해서입니다.
- **`@nestjs/serve-static`은 실행하는 것이 아니라 재현한 것입니다.** 파일은 `send`처럼 통째로 읽어 `Content-Length`와 함께 보내지만 스트리밍하지는 않습니다. 보내는 도중 바뀌는 파일이나 첫 바이트 이후의 읽기 오류는 다르게 끝납니다.
- **Nest 로거 줄은 바이너리 고유의 형태입니다.** 바이너리는 Nest의 시작 로그(`[NestFactory]`, `[InstanceLoader]`, `[RoutesResolver]` 등, Observe가 더하는 모듈의 줄 포함)를 출력하지 않습니다. 바이너리가 Nest 로거로 쓰는 줄(예외의 오류, Observe의 안내문, 0.3.0부터는 `main.ts`에 있는 애플리케이션 자체의 `Logger` 줄, 그리고 M10부터는 프로바이더와 컨트롤러의 `Logger` 필드가 쓰는 줄)은 Nest의 `[Nest] <pid> - <date>` 접두사와 스택 없이 `nest-ultrafast: LEVEL [Context] message` 형태로 stderr에 갑니다. Nest는 `VERBOSE`, `DEBUG`, `LOG`, `WARN`을 stdout에 씁니다. 어떤 줄이 출력되는지와 그 문구는 Nest와 같으며, `difftest/observe.mjs`, `difftest/startup.mjs`, `difftest/logs.mjs`가 Nest와 비교합니다. `{ timestamp: true }` 로거의 ` +<ms>ms`는 Nest에 있을 때만 붙고, 그 숫자는 바이너리 자신의 시간입니다. M15부터 애플리케이션 자체의 로거(`app.useLogger(app.get(AppLogger))`)를 쓰면 Nest의 시작 줄과 모든 `Logger` 줄이 Nest에서처럼 대신 그 메서드로 가고, 출력되는 것은 애플리케이션 자신의 출력입니다.
- **`NestFactory.create()`가 인스턴스를 만드는 중에 실패하는 시작, `.catch()` 핸들러가 있을 때**(0.3.0~0.9.0). Nest의 기본값 `abortOnError: true`에서는 거기서 생성자나 팩토리가 throw하면 Nest가 오류를 로그로 남기고 핸들러를 실행하지 않은 채 상태 코드 1로 종료합니다. 0.9.0까지 바이너리는 핸들러를 실행하고 그 상태 코드로 종료했습니다. 0.10.0(M16)부터는 두 `abortOnError` 값 모두, 그리고 throw하는 애플리케이션의 동기 메서드에 대해서도 Nest의 ExceptionsZone처럼 동작하며, `difftest/startup.mjs`가 비교합니다(`zone-*` 앱). 그 뒤에 실패하는 시작(라이프사이클 훅, 포트, 호스트, `listen()` 뒤의 문장)은 양쪽이 같고 차등 테스트합니다.
- **실패한 시작이 애플리케이션의 줄 말고 쓰는 것**(0.3.0부터). 바이너리는 자신의 줄을 stderr에 씁니다. listen하면 `nest-ultrafast: listening on port <n>`을 쓰고(Node가 아무것도 쓰지 않는 `NestFactory.create(AppModule, { logger: false })`에서도 씁니다), 시작이 실패하면 그 이유를 말하는 줄(`nest-ultrafast: Address already in use (os error 48)`)을 씁니다. Node는 `.catch()` 핸들러가 거부를 처리하면 자기 줄을 쓰지 않고, 핸들러가 없으면 오류를 스택과 함께 출력합니다. `.catch()` 핸들러의 `console` 줄과 `Logger` 줄은 양쪽이 같습니다. `difftest/startup.mjs`가 실패한 모든 시작의 stdout, stderr, 로거 줄을 비교하며, 바이너리 자신의 `nest-ultrafast:` 줄과 Node의 처리되지 않은 거부 보고는 빼고 비교합니다.
- **숫자가 아닌, 설정에서 읽은 포트.** `ConfigService`에서 읽은 숫자가 아닌 문자열을 `app.listen()`에 주면 Node는 그 이름의 Unix 소켓이나 named pipe에서 listen합니다. 바이너리는 그렇다고 알리는 메시지와 함께 시작을 거부합니다.
- **`any` 타입의 `Logger` 인자.** 부트스트랩의 `Logger` 줄에 넘긴 객체는 타입이 그렇다고 말하면 빌드 진단입니다. `any` 타입인데 실행해 보니 객체인 값은, 지원하지 않는다는 런타임 오류로 시작을 실패시킵니다. 메서드 본문에서는(M10) `any`나 `unknown` 타입의 인자가 빌드 진단입니다.
- **`@nestjs/observe`는 연결되지 않은 상태로만 재현합니다.** 프로세스 안에서 기록하는 span은 재현하지 않습니다. 연결되지 않은 상태에서는 아무도 읽지 않기 때문입니다. Observe 브라우저 SDK의 `traceparent`를 가진 요청은 무작위 UUIDv7을 trace id로 받는데, Observe라면 SDK의 id를 다시 씁니다(로그 줄에서만 보임). 환경에 키 하나만 설정하면 바이너리는 시작할 때 멈추지만, Observe라면 경고하고 아무것도 보내지 않습니다.
- **`@nestjs/config`는 애플리케이션 코드가 실행되기 전에 env 파일을 읽습니다.** Node는 `ConfigModule.forRoot()`를 호출하는 파일이 로드될 때, 그 파일이 import하는 파일들 다음에 읽습니다. 그래서 더 먼저 로드되는 파일에서 실행되는 코드는 Node에서는 파일의 변수를 못 보지만 바이너리에서는 봅니다. 팩토리, `app.listen(process.env.PORT)`, 핸들러는 양쪽에서 같은 `process.env`를 봅니다. 바이너리의 `process.env`는 자체 뷰이며 운영체제 환경에는 쓰지 않습니다. `main`에 있고 0.15.0으로 배포 예정인 변경으로, Node가 로드하는 어느 파일에서든 그 밖의 방법(`import 'dotenv/config'`, dotenv의 `config()`, dotenv-expand, dotenv-flow, @dotenvx/dotenvx)으로 env 파일을 읽으면 위치가 표시된 [`NU0006`](./diagnostics#nu0006)이므로, env 파일이 여기에 들어오는 길은 `@nestjs/config`뿐입니다.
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

0.6.0(M12)부터:

- **UTC 밖의 `Date` 로컬 시간은 거부합니다.** Node는 로컬 시간(`UTC`가 없는 getter와 setter, `getTimezoneOffset`, `toString`, 템플릿 안의 `Date`, `new Date(year, month, ...)`, 오프셋 없는 ISO 날짜·시간)을 ICU가 `TZ`에서, 없으면 `/etc/localtime`에서 읽는 시간대로 계산합니다. 바이너리에는 tz 데이터가 없어서, 그 시간대가 UTC일 때만(`TZ=UTC`, `Etc/UTC`, `GMT`와 그 밖의 이름 여덟 개) 로컬 시간을 정확히 재현하고, 그 밖에는 로그를 남기는 500으로 답합니다(`... does not support local time of a Date in the time zone Asia/Seoul ...`). UTC 메서드, `getTime`, `toISOString`, JSON, `Z`나 오프셋이 있는 ISO 문자열은 어느 시간대에서나 정확합니다. 대부분의 서버와 컨테이너처럼 `TZ=UTC`로 바이너리를 실행하세요.
- **V8이 레거시 파서로 읽는 문자열의 `Date.parse`는 거부합니다.** ISO 8601(V8의 ES5 파서, 이식)과 IMF-fixdate 문자열은 정확하고, `2026-1-1`, `2026-01-01 10:00`, `Jan 1 2026`은 로그를 남기는 500입니다.
- **`any`를 거쳐 닿은, nest-ultrafast가 그 종류의 값에는 실행하지 않는 내장 메서드**(배열의 `keys`, 클래스 인스턴스의 `toString`)는 로그를 남기는 500입니다. 그 메서드가 없는 값은 Node와 같이 V8의 `TypeError`를 받습니다.
- **`ClassSerializerInterceptor` 아래의 `Map`이나 `Set`**, 값으로 읽은 `Map`, `Set`, `Buffer`, `URL`의 메서드(`const get = map.get`)는 로그를 남기는 500입니다.
- **바이너리가 담지 못하는 배열과 JSON**: 콜백이 배열을 줄인 `map()`(V8은 구멍을 남김), 1,000단계보다 깊게 중첩된 `flat()`과 `JSON.stringify`, 주입된 인스턴스의 `Object.keys`는 로그를 남기는 500입니다.
- **nest-ultrafast가 재현하는 범위 밖의 Node 내장 기능**: md5, sha1, sha224, sha256, sha384, sha512 밖의 해시 알고리즘, 호스트에 IDNA가 필요한 URL과 모든 `file:` URL, `Buffer`·`URL`·`URLSearchParams`의 속성 대입, `URL`이나 `Hash`의 `console.log`, Node 자체 오류(`ERR_INVALID_ARG_TYPE`, 잡거나 `instanceof`로 확인하는 것은 됨)의 텍스트 읽기는 로그를 남기는 500입니다. 무작위 값(`randomBytes`, `randomUUID`)은 본래 다릅니다.

0.7.0(M13)부터:

- **시작할 때 닿지 않는 데이터베이스는 시작을 바로 끝냅니다.** @nestjs/typeorm은 드라이버 오류의 스택과 함께 `Unable to connect to the database. Retrying (1)...`을 로그로 남기고, `retryDelay`(3000) ms마다 `retryAttempts`(9)번 다시 시도한 뒤 실패합니다. 바이너리는 첫 연결 실패에서 자기 줄(`nest-ultrafast: creating DataSource threw ...: a database that cannot be reached at startup (...)`)과 종료 상태 1로 멈춥니다. 비밀번호가 설정되지 않았는데 서버가 비밀번호를 요구하는 경우(node-pg는 `~/.pgpass`를 읽음)와 trust, cleartext, MD5, SCRAM-SHA-256 밖의 인증 방식도 같은 식으로 거부합니다.
- **빌드가 읽지 못한 TypeORM 옵션은 시작할 때 확인합니다.** `forRootAsync()` 팩토리가 돌려주는 것은 `DataSource`를 만들 때 확인합니다. 다른 `type`, `false`가 아닌 `synchronize`나 `logging`, TLS(`ssl`), `extra`, 쿼리 매개변수가 있는 URL(`?sslmode=require`), 소켓, 주소와 자격 증명 밖의 node-pg 변수(`disable`이 아닌 `PGSSLMODE`, `PGAPPNAME`, ...), 빌드가 읽지 않은 엔티티나 마이그레이션은 그 옵션을 밝히는 `nest-ultrafast: creating DataSource threw ...`와 종료 상태 1로 시작을 끝냅니다. Node라면 실행합니다.
- **실패하는 마이그레이션은 시작을 끝냅니다.** Node처럼 롤백하고, @nestjs/typeorm이 오류를 로그로 남기고 다시 시도할 곳에서 바이너리는 종료 상태 1로 끝납니다. 마이그레이션은 빌드가 컴파일한 파일에서 옵니다. Node는 디렉터리에 남은 오래된 컴파일 파일도 읽습니다.
- **UTC 밖의 날짜는 거부합니다.** node-pg는 `date`와 `timestamp`(시간대 없음) 값을 프로세스의 로컬 시간대로 읽고, `Date` 매개변수를 로컬 오프셋으로 씁니다. `Date`의 로컬 시간처럼 둘 다 UTC 시간대에서만 재현하고, 그 밖에는 로그를 남기는 500입니다. `interval`, `point`, `circle` 값, escape 형식의 `bytea`, 클래스 인스턴스나 `Map`인 매개변수도 로그를 남기는 500입니다.
- **`QueryFailedError`와 `EntityNotFoundError`는 정확히 읽히지만 출력되지 않습니다.** `message`(서버의 텍스트, TypeORM의 텍스트), `name`, `String(e)`는 Node와 같습니다. `Logger`나 `console`로 출력하면 로그를 남기는 500이고, 처리되지 않고 Nest에 닿으면 Nest의 500으로 답하되 `ExceptionsHandler` 항목 대신 바이너리 자신의 로그 줄을 씁니다.
- **범위 밖의 TypeORM은 호출할 때 로그를 남기는 500으로 답합니다**: 조인이 필요한 find 옵션(`relations`, 관계에 대한 `select`나 `order`, 조인 컬럼에 대한 연산자가 아닌 관계의 `where`), `cache`, `lock`, `transaction`. 관계 값이 있는 쓰기(cascade), 엔티티 배열, 복합 기본 키. `where` 객체나 `Brackets`를 쓰는 빌더, 주 별칭의 관계가 아닌 조인, 조인한 별칭을 선택한 `getMany()`. Postgres의 63자를 넘는 별칭.
- **쿼리 매개변수는 호출 뒤 마이크로태스크 하나 뒤에 읽습니다.** node-pg는 몇 마이크로태스크 뒤에 읽습니다. 그 사이에 다른 promise 체인이 바꾼 것만 다릅니다.
- **typeorm 0.3.x와 1.x는 다섯 가지 형태에서 다르고, 바이너리는 설치된 메이저를 따릅니다**: `where` 안의 `undefined`나 `null`(1.x는 throw, 0.3.x는 조건을 뺌), id 하나의 `whereInIds()`(`= $1` 대 `IN ($1)`), 마이그레이션 전의 `hasTable()`(매개변수 대 이름을 넣은 문장), 빌더의 `select()`가 이름 붙인 컬럼의 순서, 선택 별칭에 대한 `ORDER BY`의 따옴표.

0.8.0(M14)부터:

- **범위 밖의 Prisma 쿼리는 문장을 실행하기 전에 로그를 남기는 500으로 응답합니다**: `include`나 `omit`과 함께 쓴 `select`, JSON 값이나 `Date`가 아닌 값(NaN, 잘못된 `Date`, 클래스 인스턴스), Prisma가 `relationJoins` 프리뷰 기능에서만 만드는 메모리 내 연산이 있는 계획, Prisma가 여러 덩어리로 나눌 문장(매개변수 32766개 초과), `cuid(2)`, `ulid()`, `nanoid()`, 그리고 쿼리 컴파일러가 거부하는 쿼리(호출 위치를 인용하는 텍스트를 가진 Prisma의 `PrismaClientValidationError`).
- **쿼리 결과의 `BigInt`는 로그를 남기는 500으로 응답합니다.** 런타임에는 `bigint`가 없습니다. 그런 행을 그대로 반환하면 Node에서도 500입니다(`JSON.stringify`가 throw). 필드를 변환하거나 빼는 코드는 Node에서 200, 여기서는 500입니다. 그 필드를 select하지 않거나 `omit`하세요.
- **Prisma 오류는 코드와 meta는 그대로, 텍스트는 아닙니다.** `PrismaClientKnownRequestError`의 `code`, `meta`, `clientVersion`, `name`과 `JSON.stringify`는 정확합니다. 메시지는 호출 위치를 밝히므로(``Invalid `prisma.user.update()` invocation``) `e.message`, `String(e)`, `e.stack`을 읽거나 오류를 출력하면 로그를 남기는 500으로 응답하고, 처리되지 않은 오류는 Nest의 500으로 응답하되 `ExceptionsHandler` 항목 대신 바이너리 자신의 로그 줄을 씁니다.
- **raw SQL은 `bigint`와 배열에서 멈춥니다.** `int8` 컬럼(`COUNT(*)`), 배열 컬럼과 리스트 매개변수(`Prisma.join`을 쓰세요), `bigint`, `Decimal`, 바이트 매개변수, `Prisma.empty`는 로그를 남기는 500으로 응답합니다.
- **트랜잭션의 타이머는 Node에서나 여기서나 벽시계 시간입니다.** timeout의 `ROLLBACK`이 가는 중에 `tx`로 보낸 쿼리는 즉시 P2028을 throw합니다. Node는 롤백을 먼저 기다립니다. 같은 오류가 더 일찍 나는 것입니다. 만료된 트랜잭션의 P2028은 시간 길이인 `timeTaken`을 담은 `meta`를 가지며, 그것을 읽으면 로그를 남기는 500으로 응답합니다.

0.9.0(M15)부터:

- **라우트를 정하는 호출은 정확히 한 번 실행되어야 합니다.** `app.useGlobalPipes/Guards/Interceptors()`, `app.setGlobalPrefix()`, `app.enableShutdownHooks()`는 바이너리를 빌드할 때 고정됩니다. 실행되지 않는 분기 안의 호출이나 두 번 실행되는 호출은 그 호출을 짚는 줄과 함께 상태 1로 시작을 끝냅니다. Nest라면 다른 라우트나 enhancer로 시작합니다.
- **Express가 거부하는 설정 값은 바이너리 고유의 줄로 시작을 끝냅니다.** proxy-addr가 거부하는 `trust proxy` 주소, bytes가 읽지 못하는 바디 `limit`, body-parser가 거부하는 `parameterLimit`, `depth`, `defaultCharset`: 둘 다 상태 1로 끝나며, Nest는 `ExceptionHandler` 항목을 스택과 함께 남기고 바이너리는 자기 줄을 씁니다.
- **애플리케이션 자체의 로거와 Nest의 `ExceptionsHandler` 항목.** `HttpException`이 아닌 오류에 대해 Nest는 로거의 `error()`에 오류 객체를 넘깁니다. 바이너리에는 넘길 그런 객체가 없으므로 Nest의 500으로 응답하고, 로거를 부르는 대신 자기 줄을 씁니다. 요청 중이나 애플리케이션이 멈출 때 Nest가 쓰는 줄에서 로거가 throw하면 stderr에 알립니다. Nest의 핸들러라면 그 오류로 실패합니다.
- **바이너리가 실행하는 범위를 넘는 애플리케이션 미들웨어는 로그를 남기는 500으로 응답합니다.** `next()`를 부르거나 응답하기 전에 I/O나 타이머를 기다리는 미들웨어(`await fetch(...)`, `setTimeout`), `next()`도 부르지 않고 응답도 하지 않는 것(Node는 요청을 열어 둠), 응답을 보낸 뒤의 `next()`나 throw, Express나 body-parser의 오류(http-errors 객체나 `SyntaxError`)를 받는 오류 미들웨어, 미들웨어가 `Content-Type`을 정한 뒤 Nest의 응답으로 답하는 라우트입니다.
- **`extended: false`의 urlencoded 바디**: 대괄호로 시작하는 키(`[a]=b`)는 로그를 남기는 500으로 응답합니다. 다른 대괄호 키는 qs가 깊이 0으로 읽듯 평평하게 남습니다.

0.10.0(M16)부터:

- **프래그먼트가 붙었거나 absolute-form인 요청 대상.** Node는 Express에 클라이언트가 보낸 요청 대상을 그대로 넘깁니다(`req.url`). `#` 프래그먼트(`GET /docs/#x`)와 absolute-form 대상(`GET http://host/path`, 프록시가 보내는 형태)의 스킴과 호스트도 포함됩니다. 바이너리의 HTTP 계층은 둘 다 간직할 수 없습니다. hyper는 `http` 크레이트로 대상을 파싱하는데, 이 크레이트가 바이너리의 코드가 실행되기 전에 `#`부터 끝까지를 버리고, 원래 요청 줄의 사본도 남기지 않으므로 프래그먼트는 재현할 수도 감지할 수도 없습니다. hyper는 absolute-form 대상의 스킴과 호스트는 간직하므로, 정적 디렉터리 리다이렉트는 serve-static처럼 그것을 다시 만듭니다(`http://127.0.0.1/static/docs` -> 양쪽 모두 `Location: http://127.0.0.1/static/docs/`). 라우팅, `req.path`, `req.query`, 라우트 파라미터, 정적 파일과 Swagger의 파일은 origin-form 대상과, 호스트가 평범한 이름이나 IP 리터럴이고 포트가 비었거나 숫자인 absolute-form 대상(빈 경로는 `/`로 읽힘)에서 똑같이 응답합니다(Express는 이것들을 `parseurl`로 읽고, 거기서도 프래그먼트, 스킴, 호스트가 빠집니다). 다른 점은 이렇습니다. 애플리케이션이 읽는 `req.url`과 `req.originalUrl`, Nest의 404 메시지(Node는 `Cannot GET /nope#x`와 `Cannot GET http://127.0.0.1/nope`, 바이너리는 `Cannot GET /nope`), 프래그먼트가 붙은 대상에 대한 정적 디렉터리 리다이렉트의 `Location`과 본문(`/static/docs#x`: Node는 `/static/docs/#x`, 바이너리는 `/static/docs/`), 사용자 정보가 붙은 absolute-form 대상(`http://u:p@h/static/docs`: Node는 `Location`에 `u:p@`를 남기고 바이너리는 `/static/docs/`를 보냅니다), 호스트에 `%`, `'`, `;`가 있는 대상(Node의 `url.parse()`가 호스트의 나머지를 경로로 옮겨 그 경로로 라우팅합니다), 경로에 백슬래시가 있는 대상(Node는 그것을 `/`로 읽습니다), 포트가 숫자가 아닌 absolute-form 대상(`http://h:abc/...`: Node의 `url.parse()`가 예외를 던져 Node는 404 `Cannot GET resource`로 응답하고, 바이너리는 경로를 라우팅합니다), IPv6 리터럴 밖의 `[`나 `]` 또는 두 번째 `:`가 권한 부분에 있는 대상(Node는 404, 바이너리는 빈 400), `#`가 권한 부분에 있는 대상(Node는 400, 바이너리는 그 앞의 경로를 라우팅합니다), 호스트가 빈 대상(`http:///path`: Node는 경로를 라우팅하고 바이너리는 빈 400), 서로 상대의 페이지를 받는 `/docs#/`와 `/docs/#x`의 Swagger UI 페이지, 그리고 `@nestjs/platform-express` 12.7.0부터 프래그먼트 때문에 대상이 평범한 형태가 아니게 된 정적 파일이나 swagger-ui-dist 파일(`/static/hello.txt#/../x`, `/docs/swagger-ui.css#/..`)입니다. 거기서 `serveFiles()`는 404로 응답하고 바이너리는 파일을 보냅니다(`/static/docs#/..` 같은 디렉터리라면 리다이렉트합니다). 브라우저, `curl`, `fetch()`는 프래그먼트를 보내지 않고, absolute-form 대상은 프록시만 보냅니다. 원시 클라이언트(그런 `path`를 준 Node의 `http.request()`)는 둘 다 보낼 수 있습니다.
- **Node는 받아들이고 hyper는 거부하는 요청 대상 바이트.** Node의 HTTP 파서는 요청 대상에 들어 있는 몇몇 원시 바이트를 받아들이지만, hyper는 바이너리의 코드가 실행되기 전에 그것을 거부합니다. 그러면 바이너리는 Node가 요청을 라우팅하는 곳에서 빈 본문과 `Content-Length: 0`으로 `400 Bad Request`를 응답합니다. 대상 어디든 있는 원시 `<`나 `>`, 경로의 백틱, 쿼리의 `"`가 그렇습니다(`GET /api/cats?x="a"`: Node는 200, 바이너리는 400). 경로의 원시 `"`, 쿼리의 백틱, 경로나 쿼리 어디든 있는 `{`, `}`, `|`, `\`, `^`, `[`, `]`는 똑같이 응답합니다. absolute-form 대상의 권한 부분에 있는 `"`, `<`, `>`, `\`, `^`, 백틱, `{`, `|`, `}`는 양쪽 모두 `400`을 받고, 바이너리만 `Content-Length: 0`을 더합니다. 원시 제어 바이트(0x01, 탭, 0x7F)나 ASCII가 아닌 바이트는 양쪽 모두 `400`을 받지만 바이너리는 `Content-Length: 0`을 더합니다. 모든 릴리스가 이렇게 다릅니다(`@nestjs/platform-express` 12.5.0, 12.6.3, 12.7.2에서 측정). 브라우저는 이런 바이트를 퍼센트 인코딩하고, `curl`은 입력한 그대로 보냅니다. 이것을 받아들이는 일은 [로드맵](./roadmap)의 HTTP 계층 항목입니다.
- **Swagger UI의 파일에는 빌드한 머신의 날짜가 붙습니다.** 바이너리는 swagger-ui-dist의 파일을 빌드한 머신에 있던 사본의 크기와 수정 시각으로 제공하므로, `ETag`와 `Last-Modified`는 그 머신에서 Node가 보여 주는 값입니다. OpenAPI 문서, UI 페이지, 초기화 스크립트는 바이너리를 빌드할 때 고정됩니다. 시작할 때 환경이 바뀌어도 그대로입니다(그것에 기대게 만드는 형태는 거부함).
- **잘못된 multipart 본문 몇몇은 Node의 읽기가 어떻게 나뉘는지에 달려 있습니다.** busboy는 소켓 읽기가 줄 때마다 파싱하고, 바이너리는 본문을 한 번의 읽기로 파싱합니다. 올바른 본문과 흔한 잘못된 본문은 어떻게 나뉘든 같게 응답합니다. 경계 줄 뒤에 `-`나 `\r` 하나만 오고 다시 경계가 오는 본문, 또는 끝 구분자 뒤의 파트가 다음 읽기에 오는 본문은 Node에서 다르게 끝날 수 있습니다. 끝 구분자 뒤에서 끝나지 않는 파일 파트는 Node의 요청을 열어 두고, 바이너리는 로그를 남기는 500으로 응답합니다.
- **V8이 문구를 만드는 예약 작업의 오류**(M17). Nest는 작업이 던진 것을 `util.inspect`로 출력한 오류와 함께 `ERROR [Scheduler]`로 로그에 남깁니다. 바이너리는 애플리케이션의 오류, `HttpException`, 포팅한 패키지의 오류에 대해 V8 프레임만 빼고 같은 줄을 쓰고, V8이 텍스트를 만드는 오류(`undefined`의 프로퍼티를 읽은 `TypeError`)에는 재현하지 않는다는 자신의 줄을 씁니다. 작업은 양쪽 모두 계속 실행됩니다.
- **cron의 기한 초과 경고**(M17). cron은 작업의 타이머가 늦게 실행되면 `[Cron] Missed execution deadline by <n>ms ...`를 씁니다. 바이너리는 같은 조건에서 같은 줄을 쓰지만, 타이머가 늦는지와 얼마나 늦는지는 동작이 아니라 각 프로세스의 스케줄링입니다.
- **시작할 때 만들 수 없는 작업**(M17). 클래스가 두 모듈에서 제공돼 같은 이름의 작업이 두 개가 되면 Nest의 메시지로 시작이 실패하며, 바이너리가 실패한 시작을 출력하는 방식(Node의 소스 줄과 프레임 없이)으로 출력됩니다. Node의 ICU는 알지만 넣은 IANA 데이터베이스에는 없는 시간대(`PST`, `SystemV/*`, `+09:00`)나 정확히 IANA 이름이 아닌 프로세스 시간대(`TZ`, `/etc/localtime`)는, Node라면 작업을 실행할 곳에서 시간대를 지목하며 시작을 실패시킵니다. 다음 실행 시각을 찾지 못하는 cron 작업(cron은 현재 날짜가 든 오류로 알림)은 그렇다는 줄과 함께 다시 예약하지 않습니다. 빌드는 실행되지 않는 리터럴 표현식을 모두 거부합니다.
- **@nestjs/throttler 6.6.0과 6.7.0은 타이머로 히트를 지웁니다**(M17). 바이너리는 모든 릴리스에서 6.7.1 이후처럼 만료 시각을 유지합니다. 히트는 정확히 `ttl` 밀리초 동안 세어지는데, 6.6.0과 6.7.0에서는 바쁜 이벤트 루프가 타이머를 늦게 실행하면 조금 더 오래 세어집니다. 창의 끝에서 그만큼 가까이 온 요청에서만 응답이 다릅니다.
- **애플리케이션 자체의 로거와 ExceptionsZone의 항목.** 시작이 zone에서 끝나고 애플리케이션이 자기 로거를 설정했다면 Nest는 그 로거에 오류 객체를 넘깁니다. 바이너리는 그것을 재현하지 않는다는 줄과 자기 줄을 쓴 뒤 zone처럼 종료하거나 다시 throw합니다.

0.13.0(M18)부터, 12.5.0 아래의 Nest 코어에 대해, 그리고 하나는 모든 릴리스에서:

- **`@nestjs/common` 12.3.3 전, V8의 스택보다 깊게 중첩된 본문.** 거기서는 `ValidationPipe`가 요청 본문을 재귀로 훑어서, 약 10,000단계 중첩된 JSON 본문은 V8의 스택을 넘치고 Nest는 500으로 응답합니다. 바이너리는 모든 릴리스에서 12.3.3 이후처럼 훑습니다(대신 12.3.3 아래에서 `ValidationPipe`를 거부하면, 어떤 클라이언트도 보내지 않는 본문 때문에 12.0~12.3의 애플리케이션 대부분을 거부하게 됩니다).
- **`@nestjs/common` 12.2.0 전, `Logger` 줄의 `e.stack`.** 거기서 Nest의 `ConsoleLogger`는 잡힌 오류의 스택을 스택으로 보지 않으면 컨텍스트나 메시지로, V8의 스택 프레임과 함께 출력하고(두 줄짜리 오류의 `Logger.error('static', e.stack)`), 내장 함수가 던진 `TypeError`의 한 줄짜리 스택을 스택으로 볼지는 V8의 첫 프레임에 달려 있습니다. 바이너리에는 둘 다 없으므로 그런 줄은 로그를 남기는 500으로 응답합니다(``nest-ultrafast does not support `e.stack` of a caught error as the context of a `Logger` line ...``). 애플리케이션이 만든 오류(`new TypeError('x')`)는 Nest가 읽는 대로 읽습니다.
- **`@nestjs/core` 12.1.1 전, `listen()` 콜백에서 throw하는 애플리케이션 로거.** 거기서는 버퍼의 줄을 서버의 `listen()` 콜백에서 다시 출력하고, 애플리케이션 로거의 throw는 잡히지 않은 예외가 됩니다. 둘 다 상태 코드 1이지만 Node는 오류를 스택과 함께 출력하고 바이너리는 자기 줄을 씁니다.
- **`@nestjs/common` 12.1.1 전의 `FATAL` 줄**은 Nest에서 `LOG`처럼 stdout으로 갑니다. 바이너리는 위와 같이 모든 로거 줄을 stderr에 씁니다.
- **NU0009의 문구는 최신 릴리스의 것입니다.** 와이어링 오류의 문구가 바뀐 곳(`@nestjs/core` 12.1.0, 12.3.0)에서 빌드는 모든 릴리스에서 최신 문구로 보고합니다. 애플리케이션은 어느 릴리스에서도 시작하지 못합니다.
- **컨트롤러나 라우트 경로 안의 `//`**(모든 릴리스). Nest는 `@Controller('a//b')`와 `@Get('c')`를 `/a//b/c`로 등록해서 `/a//b/c`에 응답하고 `/a/b/c`에는 404로 응답합니다. 바이너리는 `//`를 합쳐서 반대로 응답합니다. `@nestjs/core` 12.0.1부터 12.6.3까지 두 모드로 측정했고, 이후 마일스톤에서 고칩니다.

0.14.0(M17b)부터:

- **cron의 `[Cron] error in callback` 줄에는 V8 프레임이 없습니다.** 실행 중에 만든 작업의 `onTick`이 던지는(또는 거부하는) 것은 Nest의 로거를 거치지 않고 cron이 직접 `console.error('[Cron] error in callback', error)`로 출력합니다. `util.inspect`가 출력하는 오류에 V8 프레임까지입니다. 바이너리는 애플리케이션의 오류, `HttpException`, 포팅한 패키지의 오류에 대해 프레임 없이 같은 줄을 쓰고, `difftest/schedule.mjs`는 프레임만 가립니다. 이 작업들에서도 cron의 기한 초과 경고는 머신의 부하에 달려 있습니다(위).
- **타이머 콜백 밖으로 나온 오류: 같은 종료, 더 짧은 보고.** 두 프로세스 모두 상태 1로 끝납니다. Node는 오류 위에 `<file>:<line>`, 소스 줄과 캐럿을, 아래에 V8 프레임을, 마지막에 `Node.js v<version>`을 출력합니다. 바이너리는 `util.inspect`가 보여 주는 오류(`Error: boom`, 속성까지의 `HttpException`)만 쓰고 그 앞뒤는 쓰지 않습니다. V8이 텍스트를 만드는 오류(`TypeError`)에는 대신 자기 줄을 씁니다: `nest-ultrafast: a timer callback threw ...: an uncaught exception, which ends the process with status 1`.
- **타이머 경고는 Node 26을 따르고, 타이머를 만들 때 씁니다.** 1부터 2³¹−1 밖의 지연 시간은 Node 26처럼 `TimeoutOverflowWarning`을 매번, `TimeoutNegativeWarning`이나 `TimeoutNaNWarning`을 프로세스마다 한 번 출력합니다(Node 22는 overflow 경고만). Node는 다음 tick에, 바이너리는 곧바로 쓰므로, 그 사이에 다른 stderr 출력이 끼면 순서가 바뀔 수 있습니다. 타이머는 Node처럼 만든 시각을 밀리초 단위로 잘라 시작합니다. 바이너리의 밀리초 시계는 자기 것이라, 눈금에서 1밀리초 안에 만든 타이머만 다른 순서로 실행될 수 있으며, 이는 Node를 두 번 실행할 때도 마찬가지입니다.
- **Nest가 작업을 마운트할 때 cron이 거부하는 환경 변수 값.** `@Cron(process.env.NAME ?? '...')`나 그렇게 읽는 `timeZone`에서 cron이 거부하는 값(`61 * * * * *`, `Mars/Olympus`, 빈 표현식, 오지 않는 날짜)은 두 쪽 모두 상태 1로 시작을 끝냅니다. Node는 잡히지 않은 `CronError`를 소스 줄, 캐럿, 프레임과 함께, 바이너리는 `nest-ultrafast: SchedulerOrchestrator.onApplicationBootstrap() threw Error: <cron's message>`를 출력합니다. 환경 변수에서 온, ICU만 아는 시간대(`PST`)는 작업을 마운트할 때 거부하며(상태 1), Node는 그 작업을 실행합니다.
- **머신의 zoneinfo에 없는 옛 시간대 이름.** zoneinfo에 그 파일이 없는 머신(`tzdata-legacy` 없는 Ubuntu 24.04)에서 `TZ`를 옛 링크 이름(`CET`, `EST`, `ROK`, `PRC`, `W-SU` 등)으로 두면, Node는 ICU가 여전히 그 이름을 알려 주는데도 로컬 시각을 UTC로 계산합니다. 그래서 `timeZone` 없는 작업과 cron의 8년 오류 텍스트가 다릅니다. 바이너리는 언제나 넣어 둔 데이터베이스를 쓰며, 그 파일이 있는 머신의 Node와 같습니다. CI에서 발견했습니다.

## Postgres와 TypeORM {#typeorm}

0.7.0(M13)부터, [`@nestjs/typeorm`](./packages#nestjs-typeorm)과 postgres 드라이버. 바이너리는 node-pg 8처럼 Postgres와 직접 통신하고, 설치된 TypeORM(0.3.x 또는 1.x)이 만드는 그대로 TypeORM의 문장을 만듭니다. Prisma는 [따로 정리](#prisma)했습니다.

| 영역 | 지원 | 거부 |
| --- | --- | --- |
| 모듈 | `TypeOrmModule.forRoot()`/`forRootAsync()` 한 번, `type: 'postgres'`, `url` 또는 `host`/`port`/`username`/`password`/`database`, `entities: [...]`, 마이그레이션 클래스나 `join(__dirname, '<glob>')`을 쓰는 `migrationsRun`, `false`인 `synchronize`/`logging`/`autoLoadEntities`, `retryAttempts`/`retryDelay` | 다른 드라이버, `ssl`, `extra`, `name`, 두 번째 `forRoot()`, `useClass`/`useExisting`, 엔티티 glob, 작업 디렉터리 기준 마이그레이션 경로(빌드). 팩토리가 돌려주는 목록 밖 옵션, 닿지 않는 데이터베이스(시작) |
| `DataSource` | 타입이나 `@InjectDataSource()`로 주입, node-pg의 타입으로 `query(sql, parameters)` | `transaction()`, `manager`, `createQueryRunner()`, `getRepository()` |
| 엔티티 | `@Entity`, `@Column`(정수, numeric, 부동소수점, 텍스트, uuid, boolean, date, timestamp, JSON), `@PrimaryColumn`, `@PrimaryGeneratedColumn`(`increment`, `uuid`), `@CreateDateColumn`, `@UpdateDateColumn`, `@ManyToOne`/`@OneToMany`/`@OneToOne`, `@JoinColumn`, `@Index`/`@Unique`/`@Check` | 엔티티의 메서드·접근자·생성자·기반 클래스, eager·lazy 관계, `@ManyToMany`, `@DeleteDateColumn`, `@VersionColumn`, `@RelationId`, `transformer`, enum과 `simple-json` 컬럼, 리터럴이 아닌 기본값 |
| 리포지토리 | `forFeature()`, `@InjectRepository()`. `select`, `where`와 그 연산자, `order`, `skip`, `take`를 받는 `find*`, `count*`, `exists*`. `create`, `merge`, `save`, `insert`, `update`, `delete` | `upsert`, `softDelete`, `restore`, `remove`, `increment`, `preload`(빌드). `relations`, cascade, `save()`의 배열과 복합 키(호출할 때) |
| 쿼리 빌더 | `createQueryBuilder()`. `select`, `addSelect`, `:name`/`:...list`를 쓰는 `where`/`andWhere`/`orWhere` 문자열, `setParameter(s)`, 주 별칭의 관계에 대한 `innerJoin`/`leftJoin`, `orderBy`, `skip`/`take`/`limit`/`offset`, `getMany`, `getOne`, `getCount`, `getManyAndCount`, `getRawMany`, `getRawOne`, `execute()`를 쓰는 빌더 `insert`/`update`/`delete` | `leftJoinAndSelect`, `innerJoinAndSelect`, `groupBy`, `having`, `getQuery`, `new Brackets()`(빌드). `where` 객체, 엔티티 클래스·테이블·조인한 별칭의 관계에 대한 조인, `getMany()`의 조인한 별칭(호출할 때) |

## Prisma 7 {#prisma}

0.8.0(M14)부터, `@prisma/adapter-pg`를 거쳐 Postgres를 쓰는 [`@prisma/client`](./packages#prisma-client) 7.10.1. 모든 쿼리는 클라이언트의 엔진 해시 그대로 바이너리에 링크한 Prisma 자체의 쿼리 컴파일러가 컴파일하고, 7.10.1 클라이언트와 adapter-pg처럼 실행합니다. 다른 엔진으로 도는 Prisma 6.x와 5.x는 버전으로 거부합니다.

| 영역 | 지원 | 거부 |
| --- | --- | --- |
| 클라이언트 | prisma-client-js 생성기의 클라이언트, datasource `postgresql`. `super({ adapter: new PrismaPg(options) })`로 `PrismaClient`를 상속하는 애플리케이션 클래스, 인스턴스 하나. `$connect()`, `$disconnect()` | `prisma-client` 생성기, 프리뷰 기능, 다른 `PrismaClient` 옵션(`log`, `omit`, ...)과 어댑터, `PrismaClient`를 직접 쓰는 것, `$extends`, `$on`과 다른 `$` 메서드, 다른 클라이언트 버전, Prisma 6 이하(빌드) |
| 조회 | `findUnique`, `findFirst`(와 그 `OrThrow` 형태), `findMany`, `count`, `aggregate`, `groupBy`. 스칼라·관계 필터를 받는 `where`, 깊이에 상관없는 `select`, `include`, `omit`, `_count`, `orderBy`(관계의 필드도), `cursor`, `distinct`, `take`, `skip`. DateTime, Json, enum, Decimal, Bytes | `include`와 함께 쓴 `select`, BigInt 결과, `relationJoins`가 필요한 계획(호출할 때) |
| 쓰기 | 중첩 쓰기, `increment`/`decrement`/`multiply`/`divide`, 클라이언트의 내부 트랜잭션, `now()`, `@updatedAt`, `uuid()`, `cuid()`를 포함한 `create`, `createMany`, `createManyAndReturn`, `update`, `updateMany`, `updateManyAndReturn`, `upsert`, `delete`, `deleteMany` | `cuid(2)`, `ulid()`, `nanoid()`, 덩어리로 나뉘는 문장(호출할 때) |
| 쿼리 | 호출한 곳에서 await하거나 async 함수가 반환 | await하지 않음, `Promise.all([...])` 안, 펼침이나 더 많은 인자(빌드) |
| 오류 | `e instanceof Prisma.PrismaClientKnownRequestError`, `e.code`, `e.meta`, `e.clientVersion`, `e.name` | 메시지, `String(e)`, `e.stack`, 출력(호출할 때). `'code' in e`(빌드) |
| raw SQL | 태그로 쓰거나 `Prisma.sql`을 받는 `$queryRaw`/`$executeRaw`, `$queryRawUnsafe`, `$executeRawUnsafe`, `Prisma.sql`, `Prisma.join`, `Prisma.raw` | `int8`과 배열 컬럼, 리스트·bigint·Decimal·바이트 매개변수, `Prisma.empty`(호출할 때) |
| 트랜잭션 | await하거나 반환하는 `$transaction(callback, options)`, 콜백은 그 자리에 쓴 화살표 함수(`async`든 아니든, 매개변수 최대 하나), `isolationLevel`, `maxWait`, `timeout`. `Prisma.TransactionClient` 타입의 메서드로 넘기는 `tx` | `$transaction([...])`, `tx.$transaction()`, 자기 메서드의 변수에 대입하거나 메서드가 다시 대입하는 변수를 읽는 콜백(빌드). `Snapshot`과 잘못된 옵션(호출할 때) |

## `main.ts`의 부트스트랩 {#bootstrap}

0.9.0(M15)부터 부트스트랩은 애플리케이션 코드로 번역됩니다. 진입 파일의 문장은 async 함수 하나가 되고, 그것이 부르는 함수는 평범한 함수이며, `NestFactory.create()`가 돌려주는 애플리케이션은 값입니다. 각 형태는 차등 테스트 앱 `bootstrap-code`, `express-settings`, `express-defaults`, `bootstrap-app-logger`, `bootstrap-app-logger-routes`, `middleware`와 `difftest/startup.mjs` 시나리오가 두 빌드 모드 모두에서 실제 Nest 12.6.3과 비교합니다([검증](./verification#current-result)). 0.10.0(M16)부터는 `zone-abort`, `zone-rethrow`, `zone-abort-plain`, `zone-rethrow-plain`, `zone-load`, `swagger-setup`, `sample-11-swagger`, `einvoice-nest`도 비교합니다. 거부되는 것은 모두 이유와 위치가 붙은 [`NU0006`](./diagnostics#nu0006)(또는 `NU0004`, `NU0010`)입니다.

| 영역 | 지원 | 거부 |
| --- | --- | --- |
| 모양 | `app`을 받는 헬퍼(`setupApp(app)`), 그것을 돌려주는 `createApp()`, 어느 파일에서든; `try` 안에서 대입하는 `let app`; `if`, 반복문, 구조 분해; `NestFactory.create()` 전의 `new Logger(context)`; `NestFactory.create(M, new ExpressAdapter(), options)` | 다른 어댑터(Fastify, `@nestjs/platform-node`, 직접 만든 것), 두 번째 `NestFactory.create()`, 빌드가 이름을 알 수 없는 루트 모듈(매개변수) |
| 진입 파일 | `bootstrap()` 전의 호출; `if (require.main === module)`; `bootstrap();`, `void bootstrap();`, `await bootstrap();`, `bootstrap().then(() => { ... })`, 마지막의 `.catch(handler)`; 부트스트랩인 진입 파일의 문장 | `process.argv`, `process.on()`/`once()`, `dotenv.config()`(`main`에 있음, 0.15.0으로 배포 예정: 어느 파일에서든 `ConfigModule.forRoot()` 밖에서 env 파일을 읽는 모든 것, 즉 `import 'dotenv/config'`, dotenv의 로더, dotenv-expand, dotenv-flow, @dotenvx/dotenvx), Sentry와 OpenTelemetry 설정, undici의 `setGlobalDispatcher()`, worker thread와 cluster, `.then(value => ...)`, 오류를 읽는 핸들러, 호출 뒤의 문장 |
| 시작할 때의 값 | 어떤 값이든 받는 `listen(port, host, callback)`(Node의 `server.listen()` 규칙), `await app.listen()` 뒤의 코드보다 먼저 실행되는 콜백; 시작할 때 계산한 `enableCors(options)`와 `cors` 옵션; `app.get(Token)`, `app.resolve(Token)`, `getUrl()` | CORS 옵션의 `origin` 함수나 RegExp, `listen()`이 돌려주는 것(HTTP 서버), `getHttpServer()` |
| 빌드할 때 고정 | `useGlobalPipes/Guards/Interceptors(new X())`, 빌드할 때 아는 접두사의 `setGlobalPrefix(prefix, { exclude })`, `enableShutdownHooks()`; 각각 `listen()` 전에 소스 순서대로 정확히 한 번 실행되어야 함 | 시작할 때 계산한 접두사(라우트는 빌드할 때 고정됨), `useGlobalFilters()`, `enableVersioning()` |
| Express 설정 | `app.getHttpAdapter().getInstance()`에서도 쓰는 `app.set()`, `enable()`, `disable()`: `trust proxy`(proxy-addr의 모든 형태), `x-powered-by`, `etag`, `query parser`(`true`, `false`, `'simple'`); `@Ip()`, `req.ip`, `ips`, `protocol`, `secure`, `hostname` | `query parser` `'extended'`(qs), 다른 설정(`json spaces`, `strict routing`, 뷰 등), 설정 읽기, 함수인 설정, 그 밖의 방식으로 쓰는 어댑터나 Express 인스턴스 |
| 바디 파서와 정적 파일 | `bodyParser: false`, `rawBody: true`; `'json'`, `'urlencoded'`, `'text'`, `'raw'`의 `useBodyParser(type, options)`; express나 body-parser의 `app.use([path, ]json(options))`와 `urlencoded`, `text`, `raw`의 같은 형태(body-parser 2의 옵션); `useStaticAssets(path, { prefix, ...options })` | 다른 파서 종류, `type`, `verify`, `reviver` 옵션, 빌드할 때 모르는 정적 경로, path-to-regexp `prefix` |
| 애플리케이션의 로거 | `app.useLogger(app.get(AppLogger))`나 `await app.resolve(AppLogger)`: 모든 `Logger` 줄과 Nest 자체의 시작 줄이 `@nestjs/common`이 부르듯 그 메서드로 감; 모듈 하나인 애플리케이션에서는 `bufferLogs`와 함께 | `logger` 옵션의 로거 객체와 모듈이 둘 이상인 `bufferLogs`(Nest의 `InstanceLoader` 순서), `new AppLogger()`, `ConsoleLogger` 하위 클래스, 다른 패키지의 로거(`app.get(PinoLogger)`), async 로거 메서드, 스코프가 있는 `app.resolve()` |
| 미들웨어 | 애플리케이션 함수의 `app.use([path, ]fn)`(경로 하나나 경로 목록), `(req, res, next)`나 `(err, req, res, next)`, `async`도, 마지막의 `next()`나 `next(err)`; 빌드할 때 아는 옵션의 [helmet](./packages#helmet) 8; [cookie-parser](./packages#cookie-parser) 1.4 | 마지막이 아니거나 넘겨지는 `next()`, `next('route')`, 호출이 돌려주는 미들웨어(`app.use(makeMw())`), `app.use()` 하나에 둘, compression, express-rate-limit, morgan, pino-http, nestjs-pino |
| 실패하는 시작(M16) | Nest의 ExceptionsZone: `abortOnError: true`(기본값)에서 `NestFactory.create()`나 애플리케이션의 동기 메서드(`get`, `set`, `useBodyParser`, `use`, `useLogger` 등)가 throw하면 로그를 남기고 버퍼의 줄을 출력한 뒤, 그것을 감싼 `catch`도 `.catch()` 핸들러도 실행하지 않고 1로 종료. `abortOnError: false`에서는 오류가 애플리케이션에 닿음. 파일을 불러오는 중의 throw는 1로 종료 | `abortOnError: false`에서 바이너리가 시작할 때 거부할 호출을 감싼 `try`(애플리케이션에 Express의 오류를 줄 수 없음), `if`의 한 분기에만 붙은 `.catch()` |
| Swagger 설정(M16) | 체인 하나인 `new DocumentBuilder()....build()`, 빌드할 때 아는 인자의 `SwaggerModule.createDocument(app, config, options)`와 `SwaggerModule.setup(path, app, document, options)`, `if` 안에서도; tsc 빌더의 컴파일러 플러그인([패키지](./packages#swagger-setup)) | 시작할 때 계산한 인자, 읽거나 바꾸거나 헬퍼가 돌려주는 문서, 함수 옵션, `customSwaggerUiPath`, 파라미터가 있는 경로, swc·webpack 빌더, tsconfig `paths` |

## JavaScript 표준 라이브러리 {#standard-library}

0.6.0(M12)부터. 호출은 이름이 아니라 TypeScript가 호출 대상에 대해 찾은 선언(TypeScript `lib.*.d.ts`의 `interface String` 메서드, `@types/node`의 `crypto` 모듈 함수)으로 찾고, V8과 Node 26이 실행하는 그대로 실행하거나, 그 호출을 이름으로 밝히는 위치가 표시된 [`NU0004`](./diagnostics#nu0004)로 빌드를 실패시킵니다. 실행 중에 대신 로그를 남기는 500으로 답하는 것은 [위](#behavior-that-is-not-reproduced)에 있습니다.

| 영역 | 지원 | 빌드에서 거부 |
| --- | --- | --- |
| 문자열 | `trim`/`trimStart`/`trimEnd`, `toLowerCase`/`toUpperCase`, `slice`, `substring`, `substr`, `at`, `charAt`, `charCodeAt`, `codePointAt`, `includes`, `startsWith`, `endsWith`, `indexOf`, `lastIndexOf`, `padStart`/`padEnd`, `repeat`, `concat`, 문자열 인자의 `split`과 `replace`/`replaceAll` | `localeCompare`와 `toLocale*`(ICU 로캘 데이터), `normalize`, `match`/`matchAll`/`search`와 정규식, 함수를 받는 `replace` |
| 숫자와 `Math` | `toFixed`, `toPrecision`, `toString(radix)`; `Number.isFinite`/`isNaN`/`isInteger`/`isSafeInteger`/`parseFloat`/`parseInt`, `parseFloat`, `isFinite`; `Math.abs`/`ceil`/`floor`/`max`/`min`/`random`/`round`/`sign`/`sqrt`/`trunc`와 상수; `encodeURIComponent`, `decodeURIComponent`, `Boolean()` | `toLocaleString`; `Math.pow`, `exp`, `log*`, 삼각함수, `cbrt`, `hypot`(V8 자체의 fdlibm 이식) |
| `Date` | `new Date(...)`, `Date.UTC`, `Date.parse`, `Date.now`; `getTime`, `toISOString`, `toJSON`, `toUTCString`, `getUTC*`/`setUTC*` 메서드, 로컬 `get*`/`set*` 메서드와 `toString`(UTC 시간대에서); 산술, 비교, JSON, `ClassSerializerInterceptor`, `console` 안의 `Date` | `toLocaleString`/`toLocaleDateString`/`toLocaleTimeString`, 함수로 부른 `Date()` |
| `Map`, `Set` | 아무 이터러블의 `new Map`/`new Set`, `get`, `set`, `has`, `delete`, `clear`, `add`, `size`, `keys`, `values`, `entries`, `forEach`, `next()`; V8처럼 살아 있는 `for...of`, spread, 패턴; `Array.from` | `any` 타입 수신자의 메서드, `WeakMap`/`WeakSet`, `Map.groupBy`, ES2025 `Set` 메서드, 이터레이터 헬퍼, 제너레이터나 사용자 이터러블 순회 |
| 배열 | `at`, `concat`, `fill`, `flat`, `includes`, `indexOf`, `lastIndexOf`, `join`, `pop`, `push`, `shift`, `unshift`, `reverse`, `toReversed`, `slice`, `splice`, 콜백을 받는 `forEach`, `every`, `some`, `find`, `findIndex`, `findLast`, `findLastIndex`, `filter`, `map`, `flatMap`, `reduce`/`reduceRight`, `sort`/`toSorted`(V8 TimSort의 이식); `Array.isArray` | `keys`/`values`/`entries`, `with`, `toSpliced`, `copyWithin`, `toString`; 클래스 메서드나 지역 함수 값인 콜백; 비동기 콜백 |
| `Object`, `JSON` | `Object.keys`/`values`/`entries`/`fromEntries`/`hasOwn`; `JSON.parse(text)`, `JSON.stringify(value, replacer, space)` | reviver를 받는 `JSON.parse`, `Object.freeze`/`create`/`defineProperty` |
| Node | `createHash`/`createHmac`(md5, sha1, sha224, sha256, sha384, sha512), `randomBytes(size)`, `timingSafeEqual`, `randomUUID`; `Buffer.from`/`alloc`/`concat`/`byteLength`/`isBuffer`, `toString`, `toJSON`, `equals`, `subarray`, `readInt*`/`readUInt*` 메서드; POSIX `node:path`(`join`, `resolve`, `normalize`, `isAbsolute`, `dirname`, `basename`, `extname`, `relative`); `URL`, `URL.canParse`, `URLSearchParams`; `process.cwd()`; `Promise.allSettled`, `Promise.race` | 콜백을 받는 `randomBytes`, 해시 옵션, `path.win32`, `createCipheriv`와 목록에 없는 함수, `node:fs`와 그 밖의 I/O, `fetch`, `Promise.any` |

## 예약 작업과 요청 제한 {#scheduled-jobs-and-rate-limiting}

0.12.0(M17)부터, [`@nestjs/schedule`](./packages#nestjs-schedule) 12.x와 [`@nestjs/throttler`](./packages#nestjs-throttler) 6.6.0~6.8.x로. 다른 점은 [위](#behavior-that-is-not-reproduced)에 있습니다.

| 영역 | 지원 | 거부 |
| --- | --- | --- |
| schedule 모듈 | 리터럴 `cronJobs`, `intervals`, `timeouts`를 쓰는 `ScheduleModule.forRoot()` | `forRootAsync()`, 파일 최상위의 `forRoot()`(빌드) |
| 작업 | 프로바이더와 컨트롤러의 메서드에 상수 인자로 붙는 `@Cron()`, `@Interval()`, `@Timeout()`(0.14.0(M17b)부터는 `process.env.NAME ?? 'text'`나 같은 형태의 논리 OR로 쓴 `@Cron()`의 표현식과 `timeZone`도). cron의 옵션 `name`, `timeZone`, `utcOffset`, `waitForCompletion`, `disabled`, `threshold`, `initialDelay`, `unrefTimeout` | 상수가 아닌 인자, 한 메서드의 schedule 데코레이터 두 개, 같은 이름을 쓰는 한 종류의 작업 두 개, cron이 거부하는 것(잘못된 표현식, 시간대, 오프셋, 오지 않는 날짜), 12.0.2 전의 `initialDelay`, 12.0.3 전의 `waitForCompletion`(빌드). ICU는 알지만 IANA 데이터베이스에는 없는 시간대(시작) |
| `SchedulerRegistry` | 선언한 작업에 대한 `doesExist`, `getCronJob`(`start`, `stop`, `lastDate`, `fireOnTick`), `getCronJobs`, `deleteCronJob`, `getIntervals`, `getTimeouts`, `deleteInterval`, `deleteTimeout`. 0.14.0(M17b)부터 `addCronJob`, `addInterval`, `addTimeout`, `getInterval`, `getTimeout`과 그 항목들의 삭제, 중복 이름에 대한 Nest의 500 | 다음 두 행이 거부하는 것 |
| 실행 중에 만드는 작업(M17b, 0.14.0부터) | 애플리케이션의 `cron` 4.4.0, 4.4.1, 4.4.2: `onTick`으로 화살표 함수를 받는 `new CronJob(...)`와 `CronJob.from({ ... })`, `new CronTime(...)`, 작업의 `start`, `stop`, `lastDate`, `fireOnTick`, `nextDate`, `nextDates`, `setTime`, `isActive`, `isCallbackRunning`, 시간의 `sendAt`, `getNextDateFrom`, `getTimeout`. 이들이 돌려주는 luxon `DateTime`(`toISO`, `toJSDate`, `toMillis`, `valueOf`, `toJSON`, `toString`). await하지 않고 둔 `job.stop()`/`fireOnTick()` | 다른 cron 릴리스, `null`이 아닌 `onComplete`/`context`/`errorHandler`, `onTick`인 명령, 시간인 `Date`나 `DateTime`, luxon 자체의 함수와 다른 메서드, `validateCronExpression`, 작업의 `cronTime`, 문자열로 쓴 작업이나 시간(빌드) |
| Node의 타이머(M17b, 0.14.0부터) | 그 자리에 쓴 화살표 함수를 받는 `setTimeout`/`setInterval`, `clearTimeout`/`clearInterval`, `ref`, `unref`, `hasRef`, `refresh`, `close`가 있는 `Timeout`. Node 26의 지연 시간 규칙(밀리초 단위)과 경고. 콜백의 오류가 밖으로 나오면 종료 상태 1 | 지연 시간 뒤의 인자, 다른 콜백, `setImmediate`, `queueMicrotask`, 선언이 값을 갖기 전에 읽는 변수, 다시 대입하는 지역 변수나 루프 변수, 숫자나 문자열로 쓰거나, 객체나 배열 안에 든 채로라도 출력하거나 JSON에 넣거나 돌려준 `Timeout`(빌드) |
| throttler 모듈 | `ThrottlerModule.forRoot()`(목록, 또는 `throttlers`, `setHeaders`, 문자열 `errorMessage`, `ipv6SubnetPrefix`), `forRootAsync({ imports, inject, useFactory })`. `name`, `ttl`, `limit`, `blockDuration`, `setHeaders`. 메모리 저장소 | `storage`(Redis, 애플리케이션 클래스), `skipIf`, `getTracker`, `generateKey`, `ignoreUserAgents`, 함수인 `errorMessage`, 빈 목록, `useClass`/`useExisting`, 6.7.1 전의 양수가 아닌 값(빌드). 팩토리가 돌려주는 함수 값(요청이 만났을 때) |
| 가드와 데코레이터 | `APP_GUARD`나 `@UseGuards()`의 `ThrottlerGuard`. 이를 상속해 `canActivate`, `getTracker`, `generateKey`, `shouldSkip`, `throwThrottlingException`, `getErrorMessage`를 재정의하는 클래스. 상수를 쓰는 `@Throttle()`, `@SkipThrottle()`. `ThrottlerException` | `@InjectThrottlerStorage()`, `@InjectThrottlerOptions()`, 하위 클래스의 생성자나 가드의 다른 멤버, `new ThrottlerGuard()`, 상수가 아니거나 함수인 `@Throttle()` 값(빌드) |

## 아직 지원하지 않는 것 {#not-supported-yet}

그 밖에 빌드가 번역하지 않는 모든 것은 위치가 표시된 진단으로 실패합니다. 구성 요소별로는 [개요](./overview/controllers) 페이지를, 모든 코드는 [진단 코드](./diagnostics)를 참고하세요. 현재 가장 큰 빈 곳은 Prisma 6 이하, 위에 없는 Prisma와 TypeORM([Prisma](#prisma), [TypeORM](#typeorm)), 정규식과 [위](#standard-library)에 없는 나머지 JavaScript 표준 라이브러리, 예외 필터, 요청 스코프, `forwardRef()`, 아직 진단으로 남은 `main.ts` 형태([위](#bootstrap): 다른 HTTP 어댑터, 로거 객체, `enableVersioning()`, `process.on()`, 시작할 때 계산한 인자의 Swagger 설정), 애플리케이션이 부르는 라이브러리 코드(`NU0010`에 그 이름이 나옴), 기다리지 않고 둔 promise(fire-and-forget, `void p`: M17c 후보), 그리고 열여섯 개의 [지원 패키지](./packages)를 제외한 모든 패키지입니다.
