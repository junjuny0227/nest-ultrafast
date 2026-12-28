---
title: 소개
description: nest-ultrafast는 코드를 바꾸지 않은 NestJS 애플리케이션을, Node.js 앱과 똑같이 HTTP 요청에 응답하는 네이티브 Rust 실행 파일로 빌드합니다.
---

# 소개

nest-ultrafast는 [NestJS](https://nestjs.com) 애플리케이션의 [TypeScript](https://www.typescriptlang.org) 소스를 읽어, 같은 애플리케이션이 [Node.js](https://nodejs.org)에서 응답하는 것과 똑같이 HTTP 요청에 응답하는 네이티브 [Rust](https://www.rust-lang.org) 실행 파일을 빌드합니다. 애플리케이션 코드는 하나도 바꾸지 않습니다. `nest build` 대신 `nest-ultrafast build`를 실행하면 됩니다. 기본 빌드는 애플리케이션의 lowering된 프로그램을 미리 빌드한 엔진에 붙이므로 Rust 컴파일러가 필요 없고, `--native`를 주면 cargo로 컴파일합니다.

이 아이디어는 [Spring Boot](https://spring.io/projects/spring-boot)에 대해 같은 일을 하는 [spring-ultrafast](https://github.com/rlaope/spring-ultrafast)에서 왔습니다.

## 원칙 {#philosophy}

번역된 애플리케이션은 원본과 똑같이 동작할 때만 쓸모가 있습니다. 그래서 nest-ultrafast는 보통의 컴파일러보다 규칙 하나를 더 엄격하게 지킵니다. **정확하게 번역할 수 없는 것이 있으면 빌드가 실패합니다.** 해당 구문을 `NUxxxx` 코드와 `file:line:column` 위치로 알려 주고, 일부만 동작하거나 근사한 바이너리로 대신하지 않습니다.

```txt
error[NU0003]: `@Next` is not supported yet
  --> src/cats.controller.ts:20:9
```

"원본과 똑같이 동작한다"는 코드를 읽고 내린 주장이 아니라 측정한 결과입니다. [차등 테스트](./verification)는 테스트 애플리케이션을 실제 Node.js 앱과 nest-ultrafast 빌드로 한 번씩, 두 번 빌드하고, 둘에 같은 요청을 보내 상태 코드, 헤더, 본문을 바이트 단위로 비교합니다.

::: tip 힌트
네트워크에서 관찰되는 모든 동작은 런타임이 재현합니다. [Express](https://expressjs.com) 5 라우팅, Nest의 본문 파서, `res.send`, 예외 본문, ETag, JavaScript의 숫자 포맷과 객체 키 순서까지 포함됩니다. [동작 원리](./how-it-works)를 참고하세요.
:::

## 현재 상태 {#status}

nest-ultrafast는 **pre-alpha** 단계입니다. 지금까지의 마일스톤은 다음과 같습니다.

| 마일스톤 | 범위 | 상태 |
| --- | --- | --- |
| M0 | 루트 모듈의 컨트롤러, `@Get`/`@Post`/`@Put`/`@Patch`/`@Delete`, `NestFactory.create()` + `app.listen()` | <span class="nu-yes">완료</span> |
| M1 | 요청 입력(`@Param`, `@Query`, `@Body`, `@Headers`, 파싱 파이프, `@HttpCode`, `@Header`)과 핸들러 로직 | <span class="nu-yes">완료</span> |
| M2 | 의존성 주입: 프로바이더, 생성자 주입, 모듈 imports와 exports | <span class="nu-yes">완료</span> |
| M3 | `async` 코드와 `console.log`(M3a), 파이프, `ValidationPipe`, 가드, 인터셉터(M3b) | <span class="nu-yes">완료</span> |
| M4 | 커스텀 프로바이더, `@Inject` 토큰, 동적 모듈, 부트스트랩 quick win과 serializer | <span class="nu-yes">완료</span> |
| M5 | [공식 패키지](./packages)를 하나씩 지원: `@nestjs/serve-static`, `@nestjs/cache-manager`, `@nestjs/event-emitter`. 그 뒤의 패키지는 M10과 M11에서([로드맵](./roadmap#done)) | <span class="nu-yes">완료</span> |
| M6 | [엔진 모드](./how-it-works#engine-mode), 당시에는 `build --engine`(옵트인): 미리 빌드한 엔진이 앱의 lowering된 프로그램을 실행, Rust 툴체인 불필요. 네이티브 빌드도 같은 lowering에서 Rust를 출력 | <span class="nu-yes">완료</span> |
| M7 | 엔진 모드가 기본 빌드, cargo 빌드는 `--native`로 유지. 차등 테스트와 코퍼스를 두 모드에서 확인. Node, 네이티브, 엔진을 비교하는 [벤치마크](./benchmarks) | <span class="nu-yes">완료</span> |
| M8 | [npm 배포](./deployment): 여섯 플랫폼용 미리 빌드한 CLI·엔진 패키지를 담은 devDependency, `nest-ultrafast check`, `build --target`, 릴리스 워크플로, Docker 예제. 2026-12-14에 0.1.0 배포 | <span class="nu-yes">완료</span> |
| M9 | 실제 애플리케이션. 첫 부분 완료, 0.2.0으로 배포: [`@nestjs/observe`](./packages#nestjs-observe)를 쓰는 기본 `nest new` 앱, `NestFactory.create()` 옵션, [`@nestjs/config`](./packages#nestjs-config)와 `process.env`. 0.2.1로 배포: 모든 패키지와 Nest 코어의 [테스트한 버전 범위](./packages#version-policy)와 매일 실행하는 drift 검사. 0.3.0으로 배포: GitHub 앱 42개의 [실제 앱 코퍼스](./verification#the-real-app-corpus)(아직 빌드되는 앱 없음), `check --json`, TypeScript 5용 tsconfig, `nest build`와 같은 방식으로 고르는 tsconfig와 엔트리 파일, 실제 앱이 쓰는 [`main.ts` 형태](./diagnostics#nu0006), 코퍼스 재측정, 측정을 마친 [JavaScript 인터롭 스파이크](./roadmap#this-round). 실제 앱을 빌드되게 하는 일은 M10과 M11이 이어 갑니다. | <span class="nu-yes">완료</span> |
| M10 | 모듈까지 읽히는 실제 앱 7개의 핵심 블로커: 라우트 파라미터(커스텀 데코레이터, `ParseUUIDPipe`), 프로바이더의 `Logger` 필드, 일상 문법(`?.`, 구조 분해, 반복문, `switch`), 모듈 수준 상수·enum·함수, 생성자 본문·getter·static·상속, `try`/`catch`, `@Req()`/`@Res()`. 그리고 [`@nestjs/swagger`](./packages#nestjs-swagger)의 데코레이터. 0.4.0으로 배포([로드맵](./roadmap#m10)) | <span class="nu-yes">완료</span> |
| M11 | 인증: HMAC 비밀 키의 [`@nestjs/jwt`](./packages#nestjs-jwt), passport-jwt·passport-local 전략과 `AuthGuard`를 상속하는 가드를 포함한 [`@nestjs/passport`](./packages#nestjs-passport), 주입받은 클래스 인스턴스의 메서드를 호출하는 팩토리, 정확히 읽고 출력하거나 거부하는 잡은 오류, 리터럴 값만 읽는데도 M10이 거부하던 `@nestjs/swagger` 인자. 0.5.0으로 배포([로드맵](./roadmap#m11)) | <span class="nu-yes">완료</span> |
| M12 | JavaScript 표준 라이브러리, Node 26과 똑같이 또는 거부: 문자열·숫자·`Math` 메서드, `Date`, `Map`/`Set`과 그 순회, 콜백을 받는 배열 메서드(V8의 정렬), `Object.*`, `JSON`, Node의 `crypto` 해시, `Buffer`, `node:path`, `URL`([지원 범위](./compatibility#standard-library)). 0.6.0으로 배포([로드맵](./roadmap#m12)) | <span class="nu-yes">완료</span> |
| M13 | [`@nestjs/typeorm`](./packages#nestjs-typeorm)을 통한 Postgres, Node 위의 Nest와 똑같이(응답, 보낸 모든 문장, 테이블 내용) 또는 거부: postgres 드라이버, `DataSource.query()`, 엔티티, find·쓰기 메서드를 갖춘 리포지토리, 쿼리 빌더, 시작 시 마이그레이션. 바이너리 안의 Postgres 클라이언트가 node-pg처럼 동작합니다([지원 범위](./compatibility#typeorm)). 0.7.0으로 배포([로드맵](./roadmap#m13)) | <span class="nu-yes">완료</span> |
| M14 | Postgres 위의 Prisma 7.10.1, Node 위의 Nest와 똑같이 또는 거부: `@prisma/adapter-pg`로 `PrismaClient`를 상속하는 애플리케이션 클래스, 관계와 집계를 포함한 모델 조회, 쓰기, raw SQL, `PrismaClientKnownRequestError`, 인터랙티브 트랜잭션. 모든 쿼리는 바이너리에 링크한 Prisma 자체의 쿼리 컴파일러가 컴파일합니다(빌드에 Rust 1.89 필요, [지원 범위](./compatibility#prisma)). 0.8.0으로 배포([로드맵](./roadmap#m14)) | <span class="nu-yes">완료</span> |
| M15 | `main.ts`의 부트스트랩을 애플리케이션 코드로, Node 위의 Nest와 똑같이 또는 정확히 거부: 헬퍼가 받고 돌려주는 값인 `app`, 분기, `try`, `createApp()`, listen 콜백, 시작할 때 계산한 CORS. Express 설정, 바디 파서, `rawBody`, 정적 파일. 애플리케이션 자체의 LoggerService. `app.use()` 미들웨어, [helmet](./packages#helmet), [cookie-parser](./packages#cookie-parser)([지원 범위](./compatibility#bootstrap)). 0.9.0으로 배포([로드맵](./roadmap#m15)) | <span class="nu-yes">완료</span> |
| M16 | e-invoice-eu의 Nest 계층, Node 위의 Nest와 똑같이 또는 거부: 12.5.0부터의 Nest 코어와 12.1.2부터의 `@nestjs/swagger`(수정 전 릴리스에서 다르게 동작하는 형태는 거부, 그 하한에서 매일 drift 작업), 시작이 실패할 때의 Nest ExceptionsZone, 빌드할 때 계산해 바이트 단위로 그대로 제공하는 `SwaggerModule.setup()`, [multer](./packages#multer)를 통한 파일 업로드, e-invoice-eu의 설정·로거·요청 형태. 그 라이브러리는 위치가 표시된 거부로 남음. 0.10.0으로 배포([로드맵](./roadmap#m16)) | <span class="nu-yes">완료</span> |
| M16b | 파일의 바이트를 읽는 `FileTypeValidator`, Node 위의 Nest와 똑같이: ZIP 리더까지 포함한 file-type 22.3.0의 Rust 포팅이며 정확히 그 버전만 받아들임. 그래서 공식 샘플 `29-file-upload`가 코드 변경 없이 빌드됨. 0.11.0으로 배포([로드맵](./roadmap#m16b)) | <span class="nu-yes">완료</span> |
| M17 | [`@nestjs/schedule`](./packages#nestjs-schedule)과 [`@nestjs/throttler`](./packages#nestjs-throttler), Node 위의 Nest와 똑같이 또는 거부: 시간대와 DST를 쓰는 `@Cron()`(cron 4.4.0과 luxon 포팅, Node의 ICU가 가진 IANA 데이터베이스를 넣음), `@Interval()`, `@Timeout()`, 선언한 작업에 대한 `SchedulerRegistry`, 작업 오류와 종료. 전역·라우트별·상속한 `ThrottlerGuard`, 이름 붙은 throttler, `@Throttle()`/`@SkipThrottle()`, 헤더를 갖춘 429. 하한은 schedule 12.0.0과 throttler 6.6.0이며, 그래서 공식 샘플 `27-scheduling`이 코드 변경 없이 빌드됨. 0.12.0으로 배포([로드맵](./roadmap#m17)) | <span class="nu-yes">완료</span> |
| M18 | 12.0.0부터의 Nest 코어, 테스트한 릴리스 아래의 12.x 메이저 전체, Node 위의 Nest와 똑같이 또는 거부: 릴리스마다의 차이를 설치된 릴리스가 응답하는 대로 응답(전역 접두사 아래의 404, 예외 본문, `ParseUUIDPipe`, `Logger`, `ValidationPipe`, Express 5.2.1의 응답, 훅 순서), 12.5.0 아래의 파일 업로드는 두 릴리스를 지목하며 거부, 매일 실행하는 drift 작업의 하한은 12.0.1(12.0.0의 JavaScript). 0.13.0으로 배포([로드맵](./roadmap#m18)) | <span class="nu-yes">완료</span> |
| M17b | 실행 중에 만드는 작업과 Node의 타이머, Node 위의 Nest와 cron과 똑같이 또는 거부: 애플리케이션 자신의 `cron`(`new CronJob()`, `CronJob.from()`, `new CronTime()`)과 `SchedulerRegistry.addCronJob()`, `addInterval()`, `addTimeout()`, cron이 돌려주는 luxon `DateTime`, DST 차이까지의 cron 4.4.0, 4.4.1, 4.4.2, 환경 변수에서 읽는 `@Cron()` 인자. 클로저를 받는 `setTimeout()`/`setInterval()`, `Timeout` 값, 콜백의 오류가 밖으로 나오면 종료 상태 1. 0.14.0으로 배포([로드맵](./roadmap#m17b)) | <span class="nu-yes">완료</span> |
| 로드 시점 코드 | 파일이 로드될 때 Node가 실행하지만 바이너리는 실행하지 않는 코드를 건너뛰지 않고 위치가 표시된 진단으로 거부: `ConfigModule.forRoot()` 밖의 dotenv와 그 계열 패키지([`NU0006`](./diagnostics#nu0006)), 진입 파일이 아닌 파일의 최상위 문장, 효과만을 위해 계산되는 모듈 값과 static 필드·블록, 효과가 있거나 결과가 대상을 바꾸는 애플리케이션의 데코레이터([`NU0004`](./diagnostics#nu0004)), 기본 거부 검사로. 0.15.0으로 배포([로드맵](./roadmap#load-time-code)) | <span class="nu-yes">완료</span> |
| M19 | 독립 실행형 애플리케이션 컨텍스트, Node 위의 Nest와 똑같이 또는 거부: HTTP 서버가 없는 `NestFactory.createApplicationContext()`, `get()`(`{ strict: true }`도), 모듈이나 동적 모듈 `const`의 `select()`, `resolve()`, `init()`, 생명주기 훅과 함께 쓰는 `close()`, `useLogger()`/`flushLogs()`, 없는 토큰과 모듈에 대한 Nest의 오류. 그래서 공식 샘플 `18-context`가 바꾸지 않은 채 일치합니다. 0.16.0으로 배포([로드맵](./roadmap#m19)) | <span class="nu-yes">완료</span> |
| M20 | Server-sent events를 Node 위의 Nest와 똑같이 실행하거나 거부: RxJS `interval`, `timer`, `of`, `from`, `EMPTY`에 `map`, `filter`, `take`, `tap`을 붙인 Observable을 반환하는 `@Sse()` 라우트, 12.x의 모든 릴리스에서 바이트 단위로 같은 Nest의 이벤트 스트림(헤더, id, 프레이밍, 오류, 완료, 떠나는 클라이언트); `forceCloseConnections: true`, `fs.readFileSync()`, 모듈 자신의 경로(`__dirname`, `fileURLToPath(import.meta.url)`). 그래서 공식 샘플 `28-sse`가 바꾸지 않은 채 일치합니다. 0.16.0으로 배포([로드맵](./roadmap#m20)) | <span class="nu-yes">완료</span> |
| M21 | Standard Schema 검증, Node 위의 Nest와 똑같이 또는 거부: [zod와 valibot](./packages#zod-and-valibot)의 일부를 쓰는 `StandardSchemaValidationPipe`와 `StandardSchemaSerializerInterceptor`. 스키마는 빌드할 때 읽습니다. 그래서 공식 샘플 `35-zod-validation`과 `36-valibot-serializer`가 코드 변경 없이 빌드됨. 0.17.0으로 배포([로드맵](./roadmap#m21)) | <span class="nu-yes">완료</span> |
| M22 | Express의 뷰, Node 위의 Nest와 똑같이 또는 거부: Handlebars의 닫힌 부분 집합([hbs](./packages#hbs))을 쓰는 `app.setViewEngine('hbs')`, `app.setBaseViewsDir()`, `@Render()`. 그래서 공식 샘플 `15-mvc`가 코드 변경 없이 빌드됨. 0.17.0으로 배포([로드맵](./roadmap#m22)) | <span class="nu-yes">완료</span> |
| M23 | Fastify 어댑터 위의 Nest, Node 위의 Nest와 똑같이 또는 거부: 라우팅, 본문 파서, 정적 파일, Handlebars 뷰를 갖춘 `new FastifyAdapter()`([패키지](./packages#nestjs-platform-fastify)). 그래서 공식 샘플 `10-fastify`와 `17-mvc-fastify`가 코드 변경 없이 빌드됨. 두 어댑터에서 HTTP 서버의 연결과 본문을 Node처럼 처리. 0.18.0으로 배포([로드맵](./roadmap#m23)) | <span class="nu-yes">완료</span> |
| M24 | Express의 [WebSocket 게이트웨이](./compatibility#gateways), Node 위의 Nest와 똑같이 또는 거부: Nest 12.5.0부터, Nest의 기본값인 Socket.IO와 ws. 그래서 공식 샘플 `02-gateways`와 `16-gateways-ws`가 코드 변경 없이 빌드됨. `main`에 있고 아직 배포하지 않음([로드맵](./roadmap#m24)) | <span class="nu-yes">완료</span> |

nestjs/nest 저장소의 [샘플 애플리케이션](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample) 39개 중 **21개가 `check`를 통과합니다**(M24, `main`에 있음, `976d5ea`에서 측정. 0.18.0에서는 19개). 샘플 코퍼스에서는 **21개가 코드 변경 없이 빌드되고**, **7개가 코퍼스 테스트의 모든 케이스에서 실제 Nest와 똑같이 응답합니다**(`01-cats-app`, `18-context`, `20-cache`, `21-serializer`, `24-serve-static`, `25-dynamic-modules`, `30-event-emitter`). 엔진 모드와 `--native` 모두 그렇고(`corpus/results.json`), CI는 push마다 이 일곱 개를 두 모드에서 확인합니다. `10-fastify`, `11-swagger`, `15-mvc`, `17-mvc-fastify`, `19-auth-jwt`, `28-sse`, `29-file-upload`, `35-zod-validation`, `36-valibot-serializer`는 포트만 바꾼 소스가 차등 테스트 앱으로 일치하고, `02-gateways`와 `16-gateways-ws`는 [게이트웨이 검사](./verification#gateways)에서, 라우트가 없는 `27-scheduling`은 작업이 쓰는 줄로 일치합니다(`difftest/schedule.mjs`). 나머지 18개는 위치가 표시된 진단으로 멈추며, 크래시하는 앱은 없습니다. [차등 테스트](./verification)의 앱 101개는 기본 `nest new` 앱과 이 샘플 일곱 개를 포함해 두 모드 모두에서 6555/6555 케이스로 실제 Nest와 일치하고(`main`에 있는 M24의 `976d5ea` 기준. TypeORM 앱 일곱 개와 Prisma 앱 다섯 개는 Postgres로 보낸 모든 문장과 테이블 내용까지), `main.ts` 시작 시나리오 116/116, 애플리케이션 `Logger` 줄 비교 15/15, 스케줄러 시나리오 9/9, [원시 연결](./verification#raw-connections) 1,229행도 일치하며, CI 워크플로가 push마다, 그리고 매일 새 `nest new` 앱을 만들어 확인합니다. [검증](./verification#the-corpus)을 참고하세요.

**실제 애플리케이션은 아직 빌드되지 않습니다. 42개 중 0개입니다.** [실제 앱 코퍼스](./verification#the-real-app-corpus)는 GitHub의 NestJS 앱 42개를 커밋으로 고정합니다. Nest 12 앱 20개는 그대로, Nest 11 앱 22개는 의존성 버전만 Nest 12로 올려(`upgraded`로 표시) 측정합니다. 마지막 측정(M23의 `795de70`)에서 측정한 40개는 모두 `check`에서 위치가 표시된 진단으로 멈추고, 2개는 설치할 수 없습니다(저장소만으로는 설치할 수 없는 1개, 그리고 `@nestjs/*` 12.7.x부터 ghostfolio). 이번 라운드의 수정 뒤 `1012db9`에서 다시 측정했습니다. TypeScript 오류는 더 이상 벽이 아닙니다(전에는 24개 앱이 거기서 멈췄고 지금은 13개이며, 그중 12개는 앱 자체의 `tsc`도 실패). 프로젝트 구성에서 멈추는 앱은 없고(전에는 3개), 21개는 `main.ts`에서 멈추며 7개는 그것을 지나 모듈까지 읽힙니다(전에는 0개). 이어서 M10이 이 7개를 다뤘습니다. `544d7df`에서 다시 측정하니 진단이 1,992개에서 1,095개로 줄었습니다. M11(0.5.0, `db01ad0`에서 측정)은 이를 1,042개로, M12(0.6.0, `74bf5e1`에서 측정)는 905개로, M13(0.7.0, `4119e9d`에서 측정)은 836개로, M14(0.8.0, `57473f4`에서 측정)는 canvhq의 Prisma 7 위치를 풀어 762개로 줄였습니다. M15(0.9.0, `920252b`에서 측정)는 `main.ts` 자체를 다뤘습니다. 이제 41개 중 21개 앱이 그것을 지나 모듈까지 읽히고(전에는 7개), 그래서 그 모듈 진단이 처음으로 세어지며(twenty를 뺀 40개 앱에서 1,211개에서 11,300개로), 부트스트랩 자체의 진단은 322개에서 296개로 줄었습니다. 그중 앞자리는 Swagger 설정이었습니다. M16(0.10.0, `a68bfa5`에서 측정)은 40개 앱의 진단을 11,300개에서 11,205개로, 부트스트랩의 진단을 296개에서 262개로 줄였고, 앱 6개에서 Swagger 설정이 사라졌습니다. 여전히 21개가 모듈까지 읽히며, e-invoice-eu는 32개에서 12개가 됐고 모두 그 라이브러리의 위치가 표시된 거부이며 Nest 계층의 것은 없습니다. M17(`8edcd0e`에서 측정)은 앱 42개의 진단을 11,405개에서 11,285개로 줄였습니다. schedule과 throttler 위치 155곳 중 138곳이 해소됐고 나머지는 정확한 거부입니다(환경에서 읽는 `@Throttle()` 값, `cron` 가져오기, `@InjectThrottlerStorage()`). 여전히 21개가 모듈까지 읽힙니다. M18(`3f9733b`에서 측정)은 11,285개를 11,282개로 줄였습니다. Nest 12.0~12.4 앱의 버전 거부 네 개가 사라졌고, 그 앱들은 다른 이유로 아직 빌드되지 않습니다. M17b(`main`에 있음, `ffb3f35`에서 측정)는 11,282개를 11,237개로 줄였습니다. 범위 보고서가 센 타이머 전역 위치는 모두 사라지거나 정확히 거부되며, 그중 많은 곳 뒤에서 결과를 기다리지 않는 promise가 드러났습니다. `ConfigModule.forRoot()` 밖의 dotenv 거부(`main`에 있음, `cd85c83`에서 측정)는 앱 7개에 위치가 표시된 거부 12개를 더합니다. ghostfolio와 hoppscotch의 진단 16개가 빠져 11,233개입니다. 바이너리가 전에는 알리지 않고 건너뛰던, 진입 파일이 아닌 파일의 최상위 코드 거부(`main`에 있음, `22a6fca`에서 측정)는 앱 14개에 위치가 표시된 거부 88개를 더하고, `return { list }`의 오보를 고쳐 mdm-api의 메서드가 더 컴파일되면서 18개(순증)가 더해져 11,339개입니다. 바이너리가 실행하지 않는 static 필드 초기화식과 `static { }` 블록 거부(`main`에 있음, `cd47d1d`에서 측정)는 uhq-panel-os의 static 블록 1개를 더해 11,340개입니다. 자신이 만들지 않은 값을 바꾸는 내장 함수 호출과, 효과가 있는 애플리케이션의 데코레이터와 클래스 정의 거부(`main`에 있음, `193ec39`에서 측정)는 앱 3개에 104개를 더하고(그중 81개는 kan의 메서드를 감싸는 데코레이터) 11,444개입니다. 그 검사를 기본 거부로 바꾸기(`main`에 있음, `31fb6a2`에서 측정)는 앱 3개에 34개를 더해 11,478개입니다(세 번째 검증이 찾은 누수를 막은 `51807df`에서도 그대로). M23(0.18.0, `795de70`에서 측정)은 11,471개를 18,611개로 늘렸습니다. Fastify 앱인 bookorbit과 report-daily의 모듈을 처음으로 읽기 때문이며, 이제 24개 앱이 모듈까지 읽힙니다. 아직 `check`를 통과하는 앱은 없습니다. 그 뒤에서는 패키지가 압도적입니다. 앱마다 nest-ultrafast가 재현하지 않는 패키지가 중앙값 17개입니다. 코퍼스와 `check --json`은 0.3.0에서 새로 나왔습니다.

macOS arm64에서 바이너리 크기는 엔진 모드에서 약 2.8MB, `--native`로는 약 1.4~1.7MB였습니다(M9 전에 있던 difftest 앱 10개, Apple M5, 2026-12-14 측정). M14부터 엔진에 Prisma의 쿼리 컴파일러가 들어가 엔진은 12,093,904바이트입니다(`9bd2716`에서 측정, 0.7.0은 4,771,552바이트). 엔진 모드 바이너리는 엔진에 앱의 프로그램을 붙인 것입니다. M16b의 file-type 포팅은 엔진에 66,736바이트를 더했습니다(`6102550`에서 12,989,408바이트). M17의 스케줄러와 시간대 데이터베이스는 569,072바이트를 더했고(`fa56d18`의 12,989,440바이트에 비해 `8edcd0e`에서 13,558,512바이트), M18의 예전 Nest 릴리스는 67,600바이트를 더했으며(0.12.0의 13,558,496바이트에 비해 `40bf871`에서 13,626,096바이트), M17b의 실행 중에 만드는 작업과 타이머는 84,640바이트를 더했습니다(`8d365b7`에서 13,710,736바이트. 깨끗한 릴리스 빌드, Apple M5). M16부터 `SwaggerModule.setup()`을 부르는 앱은 swagger-ui-dist의 파일을 zstd 프레임 하나에 담습니다. `setup()` 하나를 넣은 `hello-world`는 엔진 모드에서 12,587,680바이트 대신 14,343,920바이트, `--native`로는 1,917,344바이트 대신 3,973,088바이트였습니다(`8b6ce48`에서 측정). [벤치마크](./benchmarks)(Prisma와 TypeORM으로 PostgreSQL을 쓰는 앱 세 개, `374c06a`, Apple M5, Node.js v26.13.0)에서 기본 빌드는 Node 위의 Nest가 233~247 ms 걸린 데 비해 실행 후 18~19 ms 만에 준비됐고, 유휴 메모리는 107~133 MiB 대비 23~28 MiB였으며, 초당 요청 처리량은 데이터베이스에 묶여 Node의 0.85~1.54배였습니다. [데이터베이스 없는 이전 실행](./benchmarks#history-the-2026-12-13-run-without-a-database)(2026-12-13, 앱 네 개, 다른 작업과 함께 쓰던 Apple M5 한 대, Node.js v24.21.0)에서는 두 빌드가 Node 위의 Nest가 160~194 ms 걸린 데 비해 6~9 ms 만에 준비됐고, 유휴 메모리는 99~107 MiB 대비 3~7 MiB였으며, 초당 요청 처리량은 Node의 0.84~1.55배였습니다. 요청당 가드와 인터셉터가 가장 많은 앱에서는 Node보다 빠르지 않았습니다.

## Nest와 똑같이 보입니다 {#looks-like-nest}

### 그대로인 cats 샘플 {#the-cats-sample-unchanged}

nestjs/nest의 [`sample/01-cats-app`](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample/01-cats-app)을 코퍼스 커밋의 모습 그대로 씁니다. `Reflector`로 메타데이터를 읽는 가드, 샘플 자체의 `ParseIntPipe` 클래스, class-validator DTO를 쓰는 전역 `ValidationPipe`, 그리고 `APP_INTERCEPTOR` 두 개가 들어 있습니다.

```ts [sample/01-cats-app/src/cats/cats.controller.ts, lines 9-33]
@UseGuards(RolesGuard)
@Controller('cats')
export class CatsController {
  constructor(private readonly catsService: CatsService) {}

  @Post()
  @Roles(['admin'])
  async create(@Body() createCatDto: CreateCatDto) {
    this.catsService.create(createCatDto);
  }

  @Get()
  async findAll(): Promise<Cat[]> {
    return this.catsService.findAll();
  }

  @Get(':id')
  findOne(
    @Param('id', new ParseIntPipe())
    id: number,
  ) {
    // Retrieve a Cat instance by ID
    console.log(id);
  }
}
```

```ts [sample/01-cats-app/src/common/guards/roles.guard.ts, lines 5-21]
@Injectable()
export class RolesGuard implements CanActivate {
  constructor(private readonly reflector: Reflector) {}

  canActivate(context: ExecutionContext): boolean {
    const roles = this.reflector.get(Roles, context.getHandler());
    if (!roles) {
      return true;
    }
    const request = context.switchToHttp().getRequest();
    const user = request.user;
    const hasRole = () =>
      user.roles.some((role: string) => !!roles.find(item => item === role));

    return user && user.roles && hasRole();
  }
}
```

`nest-ultrafast build --app <sample>`로 빌드해(macOS arm64, Apple M5, 2026-12-14 기준 2,782,960바이트 실행 파일, `--native`로는 1,528,016바이트) 실행하면 실제 앱과 똑같이 응답합니다. 코퍼스는 모드마다 20개 케이스로 실제 Nest와 비교하며 20개 모두 일치합니다(아래에서는 `Date` 헤더를 뺐습니다).

```text
$ curl -i localhost:3000/cats
HTTP/1.1 200 OK
X-Powered-By: Express
Content-Type: application/json; charset=utf-8
Content-Length: 11
Etag: W/"b-EFAlOux7Kcr/ZEgGkn2r+oFAbu4"

{"data":[]}

$ curl localhost:3000/cats/abc
{"message":"Validation failed","error":"Bad Request","statusCode":400}

$ curl -X POST localhost:3000/cats -H 'content-type: application/json' -d '{"name":"Tom","age":3,"breed":"tabby"}'
{"message":"Forbidden resource","error":"Forbidden","statusCode":403}
```

목록은 샘플의 `TransformInterceptor`가 `{ data }`로 감쌉니다. `abc`는 샘플 자체의 파이프에서 실패합니다. 생성 요청이 403인 이유는 샘플이 `request.user`를 설정하지 않아 `RolesGuard`가 모든 `POST`를 거부하기 때문입니다(Nest에서처럼 `ValidationPipe`보다 먼저 실행됩니다). 로깅 인터셉터의 `Before...` / `After... 0ms` 줄은 Node에서처럼 stdout으로 나갑니다.

핸들러가 TypeScript에서 lowering된 프로그램으로, 그리고 그것이 출력하는 Rust로 어떻게 바뀌는지는 [동작 원리](./how-it-works#translate-nest-semantics)에, 빌드가 거부하는 것은 [빌드가 실패할 때](./getting-started#when-the-build-fails)에 있습니다.

## FAQ {#faq}

**기존 `dist/main.js`를 그대로 실행할 수 있나요?**\
아니요. nest-ultrafast는 JavaScript 엔진이 아닙니다. TypeScript 소스와 그에 대한 타입 체커의 관점을 읽고, 이해하는 것을 자체 프로그램으로 lowering한 뒤, 미리 빌드한 엔진에 붙이거나(기본) Rust로 출력합니다(`--native`). npm 패키지의 코드를 위해 바이너리에 JavaScript 엔진도 넣어야 하는지는 [JS 인터롭 스파이크](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/design/js-interop-spike.md)가 측정했습니다. 크기나 속도를 대가로 순수 패키지는 실행할 수 있지만 Node의 I/O는 전혀 할 수 없으며, 그것을 다음 마일스톤으로 삼지 말라는 것이 그 권고입니다([로드맵](./roadmap#next)).

**이해하지 못하는 코드는 어떻게 되나요?**\
위치가 표시된 `NUxxxx` 진단과 함께 빌드가 실패합니다. 조용히 다르게 동작하는 바이너리는 절대 내놓지 않습니다. 런타임이 아직 파싱하지 못하는 몇 가지 요청 형태는 로그를 남기는 500을 받으며, [문서화돼 있습니다](./diagnostics#requests-the-build-cannot-see).

**어떤 버전을 지원하나요?**\
NestJS 12.6.3(그리고 12.6.2, M16부터 12.5.0, M18부터는 서브셋의 동작을 바꾼 12.0.0 이후의 모든 릴리스, 매일 12.0.1에서 drift 작업)과 Express 5.3.0(12.2.0 아래에서는 5.2.1) 위의 `@nestjs/platform-express`, 0.18.0(M23)부터 Fastify 5.12.8 위의 `@nestjs/platform-fastify`, TypeScript 6.0.3, class-validator 0.15.1, class-transformer 0.5.1로 테스트합니다. 0.2.1부터 빌드는 Nest 코어, Express, rxjs, class-validator, class-transformer와 지원하는 각 패키지를 검사하고, 테스트한 버전부터 다음 메이저 전까지(0.x는 다음 마이너 전까지) 받아들입니다. NestJS는 `>=12.0.0 <13.0.0`(0.13.0(M18)부터. 0.10.0부터 0.12.0까지는 `>=12.5.0`, 0.9.0에서는 `>=12.6.2`), 나머지는 [패키지](./packages#version-policy)에 있는 대로입니다. 매일 실행하는 워크플로가 범위 안의 최신 버전을 차등 테스트합니다. TypeScript는 프론트엔드 자체의 것(6.0.3)이며, 0.3.0부터 TypeScript 5를 쓰는 앱의 tsconfig는 TypeScript 5의 규칙으로 읽습니다([TypeScript 버전](./getting-started#for-nest-developers)). `nest new`의 기본 앱은 `@nestjs/cli` 12.0.15로 확인했습니다. CI는 Node.js 22.24.0에서 실행합니다. 실제 앱 코퍼스 실행은 Node.js 26.15.0을, 벤치마크는 Node.js 26.13.0(2026-12-13 실행은 24.21)을 썼고, 이 페이지의 차등 테스트 수치는 Node.js 26.15.0에서 측정했습니다.

**Rust가 필요한가요?**\
아니요. `npm i -D nest-ultrafast`가 그 머신용으로 미리 빌드한 CLI와 엔진을 가져오고, 기본 빌드는 앱을 그 엔진에 붙입니다. cargo는 `--native` 빌드에만, 그리고 모든 앱에 대해 필요하며 체크아웃도 필요합니다.

**Windows에서 동작하나요?**\
M8 기준으로는 아닙니다. 런타임이 아직 그곳의 종료 시그널을 처리하지 않아 `enableShutdownHooks()`가 훅을 절대 실행하지 않기 때문입니다. Linux 패키지가 동작하는 WSL2나 Docker를 쓰세요([Docker](./deployment#docker)).

**더 빠른가요?**\
[벤치마크](./benchmarks)(Prisma와 TypeORM으로 PostgreSQL을 쓰는 앱 세 개, 머신 한 대)에서 기본 빌드는 Node 위의 Nest보다 약 13배 빨리 준비되고, 유휴 메모리는 약 4.7배, 부하 중 메모리는 8~9배 적게 씁니다. 처리량은 데이터베이스에 묶여 Node의 0.85~1.54배입니다. 데이터베이스 없이(2026-12-13 실행) 재면 0.84~1.55배였고, 요청당 가드와 인터셉터가 가장 많은 앱에서는 Node보다 빠르지 않았습니다. 측정 방법과 그 한계는 [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md)에 있습니다.

**NestJS와 관련이 있나요?**\
아니요. 독립 프로젝트입니다. [상표](https://github.com/junjuny0227/nest-ultrafast/blob/main/README.md#trademarks)를 참고하세요.

**라이선스는 무엇인가요?**\
Apache License 2.0입니다. [라이선스](https://github.com/junjuny0227/nest-ultrafast/blob/main/LICENSE)를 참고하세요.

## 다음으로 볼 곳 {#where-to-go-next}

<div class="nu-cards">
  <a class="nu-card" href="./getting-started.html"><strong>시작하기</strong><span>nest-ultrafast를 devDependency로 설치하고, Nest 앱을 검사·빌드하고, 바이너리를 실행합니다.</span></a>
  <a class="nu-card" href="./overview/controllers.html"><strong>개요</strong><span>컨트롤러, 프로바이더, 모듈, 파이프, 가드, 인터셉터: 무엇이 번역되고 무엇이 빌드를 실패시키는지.</span></a>
  <a class="nu-card" href="./how-it-works.html"><strong>동작 원리</strong><span>프론트엔드, JSON IR, 번역기, 런타임, 그리고 계층을 이렇게 나눈 이유.</span></a>
  <a class="nu-card" href="./features.html"><strong>지원 기능</strong><span>번역되는 모든 것을 주제별로, 그것을 가져온 릴리스와 함께.</span></a>
  <a class="nu-card" href="./diagnostics.html"><strong>진단 코드</strong><span>모든 <code>NUxxxx</code> 코드와 실제 컴파일러 출력.</span></a>
</div>
