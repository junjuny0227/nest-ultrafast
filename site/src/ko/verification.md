---
title: 검증
description: 번역된 앱이 실제 NestJS처럼 응답하는지 nest-ultrafast가 확인하는 방법. 차등 테스트, 연결·종료·시작 검사, nestjs/nest 샘플 코퍼스, 실제 앱 코퍼스, CI, 매일 실행하는 drift 워크플로.
---

# 검증

여기서 "실제 NestJS와 일치한다"의 정의는 하나, **차등 테스트**입니다. 코드를 바꾸지 않은 Nest 앱을 실제 Node.js 애플리케이션(**oracle**)과 `nest-ultrafast build`의 결과(**candidate**)로 두 번 빌드하고, 둘에 같은 요청을 보내 응답을 비교합니다.

```bash
npm run difftest                     # every app that has a cases file, engine mode (the default build)
node difftest/run.mjs hello-world    # one app
node difftest/run.mjs --native       # the same, with the native build
```

## 차등 테스트가 하는 일 {#what-the-difftest-does}

`difftest/cases/<app>.json`이 있는 `difftest/apps/`의 앱마다 다음을 실행합니다.

1. 앱 자신의 `tsc -p tsconfig.build.json`으로 **oracle을 빌드**해 `dist/main.js`를 만듭니다.
2. `cargo run -q -p nest-ultrafast-cli -- build --app difftest/apps/<app>`으로 **candidate를 빌드**해 `dist/app`을 만듭니다. 러너가 릴리스 엔진을 한 번 빌드한 뒤의 엔진 모드 빌드입니다. `--native`를 주면 `build --native`(릴리스 cargo 빌드)입니다.
3. 빈 포트에서, 앱의 디렉터리(`@nestjs/config`가 `.env`를 찾는 곳)에서, `PORT=<port>`, `NO_COLOR=1`, 그리고 앱의 [프로세스 변수](#variables-of-the-process)로 **둘 다 시작**합니다.
4. `node:http`로 각 케이스를 둘 모두에 **보냅니다**. 요청마다 새 연결을 씁니다. `"concurrent": n`인 케이스는 동시에 n번 보내고, n개의 응답을 multiset으로 비교합니다.
5. 상태 코드, 헤더, 본문을 **비교**하고 `ok` 또는 모든 차이를 담은 `FAIL`을 출력합니다.

케이스에는 기대 응답을 적지 않습니다. 매 실행마다 oracle이 기대 응답을 만듭니다.

### 프로세스 변수 {#variables-of-the-process}

M9부터 앱에 `difftest/cases/<app>.env.json`을 둘 수 있습니다. 문자열로 된 객체 하나이며, 러너가 oracle과 candidate 두 서버의 환경에 똑같이 더합니다. 배포 환경이 앱의 env 파일 외에 설정하는 변수를 나타냅니다(`config.env.json`은 그중에서도 `.env` 파일에도 있는 변수를 설정해 프로세스 쪽이 이기는지, 그리고 빈 변수를 확인합니다). 앱의 `.env` 파일은 실제 프로젝트처럼 앱 디렉터리에 둡니다. `.env.json`으로 끝나는 파일은 케이스 파일로 취급하지 않습니다.

### 데이터베이스 {#a-database}

M13부터 앱은 `difftest/cases/<app>.db.json`에 Postgres 데이터베이스를 선언할 수 있습니다. 데이터베이스를 시드하는 SQL과 각 서버가 시작할 때 받는 변수(그 쪽 자신의 주소와 데이터베이스를 담은 `DATABASE_URL`)입니다. `orm-typeorm-*` 앱 여섯 개와 M14부터 `orm-prisma-*` 앱 네 개가 그렇게 합니다. 그런 앱이 처음 나오면 러너가 npm `embedded-postgres`의 **PostgreSQL 18.7** 하나를 시작하고(루트 `package.json`에 정확히 고정해 로컬과 CI가 같은 바이너리를 씀, C 로캘, 서버 시간대 UTC, `127.0.0.1`의 빈 포트) 실행이 끝나면 멈춥니다. 앱마다 시드한 템플릿 데이터베이스가 있고, oracle과 candidate가 각자 새 복사본을 받으므로, 둘은 같은 행에서 시작하고 서로의 쓰기를 보지 못합니다. 각 쪽은 **기록 프록시**를 거쳐 자기 복사본에 닿고, 프록시는 클라이언트가 보내는 모든 메시지를 연결별로 적습니다. 시작 매개변수, 쿼리, 값이 담긴 `Parse`/`Bind`, `Describe`, `Execute`, `Sync`, `Close`, `Terminate`입니다(비밀번호 교환은 SCRAM의 nonce가 무작위라 `auth`로만 적음).

케이스가 끝나고 두 서버가 멈춘 뒤, 검사 두 개가 더 앱의 케이스로 셉니다. **`[db] statement log`**는 두 쪽의 메시지이고, **`[db] table dump`**는 `public` 스키마의 모든 테이블(컬럼, 타입, 기본값, 행)과 모든 시퀀스입니다. 응답은 같아도 데이터베이스는 다른 것을 받았을 수 있습니다(다른 문장, 빠진 트랜잭션, 더 써진 컬럼). 음성 대조 몇 개는 문장 로그만 실패시켰습니다. 서버의 시계가 쓰는 타임스탬프(`DEFAULT now()`, TypeORM의 생성·수정 날짜)는 이름으로 가립니다(파일의 `masks`). 덤프에서도, 케이스마다도 그렇습니다. M14부터 Prisma 클라이언트가 무작위로 만드는 식별자(`cuid()`, `uuid()`)와 그 `now()`는 정확히 그 형식일 때만 가리므로(`generated`와 `logMasks`) 형식이 틀리면 여전히 차이로 나옵니다. 그 밖에는 아무것도 느슨하게 하지 않습니다. Prisma 스키마가 있는 앱이면 러너가 먼저 `prisma generate`를 실행해, oracle과 candidate 빌드가 함께 읽는 클라이언트를 씁니다. 데이터베이스 케이스는 `concurrent` 없이 하나씩 실행하므로 연결마다 로그가 결정적입니다.

### 정규화 {#normalization}

적용하는 정규화는 다음뿐입니다.

- 헤더 이름은 소문자로 바꾸고 헤더 순서는 무시합니다. 반복된 헤더는 `", "`로 합칩니다.
- `date`, `connection`, `keep-alive`는 양쪽에서 제외합니다.
- 상태 코드는 같아야 하고, 헤더 값은 문자열로 같아야 하며(`x-powered-by`, `content-type`, `content-length`, `etag` 포함), 본문은 **바이트 단위로** 같아야 합니다.
- `"stdout": true`인 케이스는 실행 중에 각 서버가 stdout에 출력한 것도 같아야 합니다.

매 실행마다 달라지는 값(`randomUUID()`의 UUID)이 응답에 들어가는 케이스는 `mask`를 가질 수 있습니다. 비교 전에 양쪽 응답에서 치환할 정규식이며, 마스크가 치환하지 않은 나머지는 모두 그대로 비교합니다.

### JSON Web Token {#json-web-tokens}

`JwtService.sign()`이 만드는 토큰에는 서명한 초인 `iat`가 들어 있으므로, 두 서버가 같은 초에 답하지 않으면 서로 다른 텍스트가 나옵니다. M11부터 이런 케이스는 비밀 키를 적고(`"jwt": { "secret": "..." }`) 토큰은 **마스킹하지 않고 검증합니다**. 각 쪽에서 서명이 앞의 두 부분을 그 비밀 키로 계산한 HMAC(HS256, HS384, HS512)이어야 하고 `iat`는 요청과 응답 사이의 초여야 합니다. 양쪽 사이에서는 헤더가 바이트 단위로 같고, `iat`, `exp`, `nbf`를 뺀 클레임이 순서와 값까지 같고, `exp - iat`와 `nbf - iat`가 같아야 합니다. 응답의 나머지는 토큰을 `<jwt #n>`으로 바꾼 뒤 바이트 단위로 비교합니다(`etag`는 자기 본문에 대한 Express의 약한 ETag인지 확인한 뒤 뺍니다). `node --test difftest/jwt.test.mjs`(`7720ce8`에서 9/9)는 클레임이 바뀌거나, 수명이 다르거나, 클레임 순서가 바뀌거나, 비밀 키가 틀리거나, `iat`가 요청 밖이거나, 헤더가 다를 때 각각 보고되는지 확인합니다. 케이스가 보내는 토큰은 고정된 텍스트이고 `difftest/apps/{jwt,passport}/scripts/tokens.mjs --write`로 다시 만듭니다.

## 현재 결과 {#current-result}

NestJS 12.6.3 / Express 5.3.0 위의 `@nestjs/platform-express` / Node 26 기준입니다(Fastify 앱은 Fastify 5.12.8 위의 `@nestjs/platform-fastify` 12.6.3).

| 앱 | 마일스톤 | 일치한 케이스 |
| --- | --- | --- |
| `hello-world` | M0 | 29/29 |
| `params` | M1(M18이 `/uuid/*`의 `ParseUUIDPipe` 케이스를 더함) | 122/122 |
| `di` | M2 | 45/45 |
| `async` | M3a | 46/46 |
| `pipeline` | M3b(M18이 falsy `constructor` 키를, 0.17.0이 본문을 더함) | 117/117 |
| `providers` | M4(M18이 프로퍼티 주입이 있는 훅 순서를 더함) | 44/44 |
| `bootstrap` | quick wins | 56/56 |
| `serve-static` | M5 | 60/60 |
| `cache-manager` | M5 | 60/60 |
| `event-emitter` | M5 | 42/42(stdout 비교) |
| `nest-new`(`nest new`가 만든 앱 그대로) | M9 | 18/18 |
| `observe`(`instrument` 없는 `@nestjs/observe`) | M9 | 15/15 |
| `config`(env 파일 두 개, 찾은 모든 dotenv 경우, 팩토리, 경로) | M9 | 76/76 |
| `config-override`(`override`, `skipProcessEnv`, 단독 `ConfigModule`) | M9 | 10/10 |
| `config-ignore`(`ignoreEnvFile`) | M9 | 6/6 |
| `bootstrap-forms`(`const` 화살표 부트스트랩, `const`, `Number(PORT)`, 계산한 접두사) | M9, 0.3.0 | 12/12 |
| `bootstrap-imported`(다른 파일에서 import한 부트스트랩) | M9, 0.3.0 | 6/6 |
| `cors-default`(`app.enableCors()`, 환경 변수에서 읽는 호스트, `.catch()`) | M9, 0.3.0 | 16/16 |
| `cors-options`(`cors` 옵션: origin 목록, 메서드, 헤더, credentials, max age) | M9, 0.3.0 | 19/19 |
| `cors-continue`(`origin: true`, `preflightContinue`) | M9, 0.3.0 | 16/16 |
| `cors-fixed`(고정 origin 하나, `optionsSuccessStatus`) | M9, 0.3.0 | 16/16 |
| `bootstrap-config`(`ConfigService`에서 읽는 포트와 호스트, 프로바이더의 `app.get()`, `Logger`) | M9, 0.3.0 | 7/7 |
| `bootstrap-logger`(`logger` 레벨, `useLogger()`, 정적 `Logger`) | M9, 0.3.0 | 4/4 |
| `params-custom`(`createParamDecorator()`, `ParseUUIDPipe`, 파싱 파이프 옵션) | M10, 0.4.0 | 88/88 |
| `logger-providers`(프로바이더와 컨트롤러의 `Logger` 필드) | M10, 0.4.0 | 10/10 |
| `syntax`(`?.`, 구조 분해, 기본값, spread, 반복문, `switch`, `typeof`, `instanceof`) | M10, 0.4.0 | 68/68 |
| `module-scope`(모듈 `const`, enum, 함수, 생성자 본문, getter, static, 상속) | M10, 0.4.0 | 31/31 |
| `exceptions`(`try`/`catch`/`finally`, `throw new Error()`, 잡은 오류, M18부터 `errorCode` 본문) | M10, 0.4.0 | 71/71 |
| `req-res`(`passthrough`가 있고 없는 `@Req()`, `@Res()`) | M10, 0.4.0 | 72/72 |
| `swagger`(`@nestjs/swagger` 데코레이터, `ValidationPipe` 아래의 DTO, 0.5.0부터는 M11의 인자 형태) | M10, 0.4.0 | 35/35 |
| `jwt`(`JwtModule`, `JwtService`, `ConfigService`를 쓰는 팩토리, `payload.sub`) | M11, 0.5.0 | 65/65 |
| `passport`(passport-jwt·passport-local 전략, `AuthGuard`와 그 하위 클래스, JWT 로그인) | M11, 0.5.0 | 121/121 |
| `caught-errors`(`Logger`와 `console`로 읽고 출력하는 잡은 오류) | M11, 0.5.0 | 71/71 |
| `stdlib-strings`(문자열·숫자·`Math` 메서드, `Number.*`, URI 함수) | M12, 0.6.0 | 252/252 |
| `stdlib-date`(`TZ=UTC` 아래의 `Date`) | M12, 0.6.0 | 317/317 |
| `stdlib-collections`(`Map`, `Set`, 살아 있는 순회, `Array.from`) | M12, 0.6.0 | 387/387 |
| `stdlib-arrays`(콜백을 받는 배열 메서드, V8의 정렬, `Object.*`, `JSON`) | M12, 0.6.0 | 670/670 |
| `stdlib-node`(`node:crypto`, `Buffer`, `node:path`, `URL`, `Promise.allSettled`/`race`. 0.16.0(M20)부터 `fs.readFileSync()`와 `__dirname`) | M12, 0.6.0; M20, 0.16.0 | 909/909 |
| `orm-typeorm-basic`(`ConfigService`와 URL을 쓰는 `forRootAsync()`, `DataSource.query()`, node-pg의 값 타입) | M13, 0.7.0 | 27/27 |
| `orm-typeorm-root`(`process.env`로 만든 `forRoot()`, `@InjectDataSource()`, 라이프사이클 훅의 쿼리, 종료 시 닫는 풀) | M13, 0.7.0 | 7/7 |
| `orm-typeorm-read`(엔티티, `forFeature()`, `@InjectRepository()`, find 메서드와 연산자) | M13, 0.7.0 | 49/49 |
| `orm-typeorm-write`(`create`, `merge`, `save`, `insert`, `update`, `delete`) | M13, 0.7.0 | 39/39 |
| `orm-typeorm-migrate`(마이그레이션 클래스와 `__dirname` glob을 쓰는 `migrationsRun`) | M13, 0.7.0 | 6/6 |
| `orm-typeorm-qb`(쿼리 빌더: select, 조인, 페이지 나누기, 개수, raw 결과, 빌더 쓰기) | M13, 0.7.0 | 50/50 |
| `orm-prisma-read`(adapter-pg를 쓰는 `PrismaClient` 하위 클래스, `$connect`/`$disconnect`, 모델 조회, 필터, DateTime, Json, enum) | M14, 0.8.0 | 43/43 |
| `orm-prisma-relations`(`include`, 중첩 `select`, 관계 필터, `_count`, `aggregate`, `groupBy`, Decimal, Bytes) | M14, 0.8.0 | 62/62 |
| `orm-prisma-write`(쓰기, 중첩 쓰기, 값 생성기, `PrismaClientKnownRequestError`, raw SQL) | M14, 0.8.0 | 56/56 |
| `orm-prisma-tx`(인터랙티브 트랜잭션: 격리 수준, `maxWait`, `timeout`, 롤백) | M14, 0.8.0 | 30/30 |
| `bootstrap-code`(코드로서의 부트스트랩: `setupApp(app)`, `createApp()`, 분기 안의 전역 인터셉터, 시작할 때 계산한 CORS) | M15, 0.9.0 | 14/14 |
| `express-settings`(`trust proxy`, `x-powered-by`, `etag`, `rawBody`, `useBodyParser()`, 경로 아래의 파서, `useStaticAssets()`) | M15, 0.9.0 | 67/67 |
| `express-defaults`(Express 인스턴스의 설정, 꺼진 `query parser`, Nest의 것을 대신하는 애플리케이션 자체의 JSON 파서) | M15, 0.9.0 | 16/16 |
| `bootstrap-app-logger`(`bufferLogs`와 함께 쓰는 애플리케이션 자체의 로거, `app.resolve()`) | M15, 0.9.0 | 4/4 |
| `bootstrap-app-logger-routes`(모듈 두 개에서 쓰는 애플리케이션 자체의 로거, 접두사가 붙은 Nest의 라우트 줄) | M15, 0.9.0 | 5/5 |
| `middleware`(함수의 `app.use()`, 경로 마운트, `next(err)`, 오류 미들웨어, helmet, cookie-parser) | M15, 0.9.0 | 38/38 |
| `zone-abort`(기본 `abortOnError`, `bufferLogs`, `.catch()` 핸들러에서 create가 throw) | M16, 0.10.0 | 5/5 |
| `zone-rethrow`(`abortOnError: false`: 애플리케이션의 `catch`가 오류를 받음) | M16, 0.10.0 | 5/5 |
| `zone-abort-plain`, `zone-rethrow-plain`(`bufferLogs`나 핸들러 없이 같은 것) | M16, 0.10.0 | 각 5/5 |
| `zone-load`(파일을 불러오는 중의 throw) | M16, 0.10.0 | 5/5 |
| `swagger-setup`(`setup()`의 모든 산출물, 304/206/416/`HEAD`를 포함한 swagger-ui-dist 파일, 기본 파일 가드, 컴파일러 플러그인) | M16, 0.10.0 | 76/76 |
| `sample-11-swagger`(nestjs/nest의 `11-swagger`, 포트 말고는 그대로) | M16, 0.10.0 | 22/22 |
| `multer`(인터셉터, 모듈 옵션, 제한과 오류, `ParseFilePipe`. M16b부터 바이트를 읽는 `FileTypeValidator`) | M16, 0.10.0; M16b, 0.11.0 | 109/109 |
| `sample-29-file-upload`(nestjs/nest의 `29-file-upload`. M16b부터 포트 말고는 그대로) | M16, 0.10.0; M16b, 0.11.0 | 20/20 |
| `einvoice-nest`(e-invoice-eu의 Nest 계층, 라이브러리 호출은 애플리케이션 코드로 바꿈) | M16, 0.10.0 | 28/28 |
| `sample-19-auth-jwt`(nestjs/nest의 `19-auth-jwt`, 포트 말고는 그대로) | M16, 0.10.0 | 24/24 |
| `throttler`(`forRoot()`, 헤더를 갖춘 제한과 차단, `@Throttle()`/`@SkipThrottle()`, IPv4·IPv6·mapped·NAT64 tracker, `ThrottlerException`) | M17, 0.12.0 | 46/46 |
| `throttler-named`(`forRootAsync()`, 이름 붙은 throttler 세 개, `errorMessage`, `setHeaders: false`, 두 번 쓴 가드) | M17, 0.12.0 | 19/19 |
| `throttler-guard`(`ThrottlerGuard`를 상속해 메서드를 재정의하는 클래스, `super.` 호출, 동시 요청 케이스) | M17, 0.12.0 | 16/16 |
| `schedule`(시간대와 오프셋을 쓰는 timeout, interval, cron 작업, 작업이 한 일, `SchedulerRegistry`와 그 오류) | M17, 0.12.0 | 17/17 |
| `params-uuid`(`version: 7`과 `'all'`의 `ParseUUIDPipe`. 하한에서 컴파일되도록 `params-custom`에서 옮김) | M18, 0.13.0 | 9/9 |
| `timers`(클로저를 쓰는 `setTimeout()`/`setInterval()`: 지연 시간 변환과 순서, 밀리초 단위로 자르는 소수 지연 시간, interval의 tick에서 만든 타이머, 상수, 루프 상수, 필드, async 콜백, 중첩 타이머, 스스로 clear하는 interval, `ref`/`unref`/`hasRef`, `refresh()`) | M17b, 0.14.0 | 11/11 |
| `schedule-dynamic`(`new CronJob()`/`CronJob.from()`으로 실행 중에 만드는 작업, `addCronJob()`/`addInterval()`/`addTimeout()`, 중복 이름, `setTime()`, `nextDate()`와 `DateTime`, 틱을 멈추는 삭제. 환경 변수에서 읽는 `@Cron()` 인자, await하지 않는 `stop()`/`fireOnTick()`) | M17b, 0.14.0 | 18/18 |
| `schedule-cron-442`(`@nestjs/schedule` 없이 자기 cron 4.4.2: 4.4.2가 답하는 DST 시각, `start()`/`stop()`을 쓰는 `CronJob.from()`) | M17b, 0.14.0 | 3/3 |
| `sse`(`map`, `filter`, `take`, `tap`을 붙인 `interval`, `timer`, `of`, `from`, `EMPTY`와 `@Sse()`: `MessageEvent`의 모든 필드, 헤더 전후의 오류, `@Header()`/`@HttpCode()`, 떠나는 클라이언트, 동시에 셋, HEAD) | M20, 0.16.0 | 21/21 |
| `sse-values`(문자열이 아닌 값과 `data`, `RouterResponseController`의 줄과 함께 헤더 뒤의 오류) | M20, 0.16.0 | 10/10 |
| `sample-28-sse`(nestjs/nest의 `28-sse`, 포트와 tsconfig `types`의 `node` 말고는 그대로) | M20, 0.16.0 | 6/6 |
| `sample-35-zod-validation`(nestjs/nest의 `35-zod-validation`, 포트와 tsconfig `types`의 `node` 말고는 그대로: zod 스키마를 쓰는 `StandardSchemaValidationPipe`) | M21, 0.17.0 | 20/20 |
| `sample-36-valibot-serializer`(nestjs/nest의 `36-valibot-serializer`, 포트와 tsconfig `types`의 `node` 말고는 그대로: valibot `v.transform()`을 쓰는 `StandardSchemaSerializerInterceptor`) | M21, 0.17.0 | 3/3 |
| `standard-schema-zod`(컨트롤러, 핸들러, 파라미터 수준의 파이프와 그 옵션, `@Body`/`@Query`/`@Param` 스키마, 부분 집합의 모든 zod 빌더, 잘리는 메시지, 배열과 실패가 있는 직렬화기) | M21, 0.17.0 | 54/54 |
| `standard-schema-valibot`(전역 파이프와 인터셉터, 핸들러의 `@SerializeOptions()`, transform, valibot의 메시지와 경로 키, 객체로 받는 배열) | M21, 0.17.0 | 22/22 |
| `sample-15-mvc`(nestjs/nest의 `15-mvc`, 포트 말고는 그대로: `useStaticAssets()`, `setBaseViewsDir()`, `setViewEngine('hbs')`, `@Render()`) | M22, 0.17.0 | 9/9 |
| `views`(뷰 디렉터리 둘, 레이아웃, 모든 종류의 값, 블록과 공백, 비동기 핸들러, 오류, 없는 뷰, HEAD, 304, 실행 중에 바뀌고 사라지는 뷰) | M22, 0.17.0 | 31/31 |
| `views-production`(`NODE_ENV=production`: 처음 렌더링한 대로 유지되는 뷰와 레이아웃) | M22, 0.17.0 | 7/7 |
| `views-extension`(`setViewEngine()` 없이 확장자로 부르는 뷰, `toString`이나 `toHTML`이 있는 요청 데이터) | M22, 0.17.0 | 11/11 |
| `sample-10-fastify`(nestjs/nest의 `10-fastify`, 포트만 바꾸고 그대로) | M23, 0.18.0 | 20/20 |
| `sample-17-mvc-fastify`(nestjs/nest의 `17-mvc-fastify`, 포트만 바꾸고 그대로: 정적 파일과 Handlebars 뷰) | M23, 0.18.0 | 15/15 |
| `fastify-edge`(Fastify와 Express가 다른 곳: 모든 종류의 응답, 라우팅, 본문 파서와 그 오류, 쿼리, 가드와 인터셉터의 요청) | M23, 0.18.0 | 299/299 |
| `fastify-prefix`(제외한 라우트가 있는 전역 접두사, `app.listen()`의 호스트와 콜백, 요청 대상의 원시 UTF-8) | M23, 0.18.0 | 29/29 |
| `fastify-static`(마운트 여섯 개의 `useStaticAssets()`: 경로와 그 표기, 조건부 요청, 범위, content type, 생겼다 사라지는 파일) | M23, 0.18.0 | 445/445 |
| `fastify-views`(`setViewEngine()`과 `@Render()`: 이름으로 파일을 찾는 방식, 모든 종류의 데이터, 실행 중에 바뀌는 뷰) | M23, 0.18.0 | 66/66 |
| `fastify-views-production`(`NODE_ENV=production`: 유지되는 컴파일된 템플릿과 캐시에서 밀려나는 템플릿) | M23, 0.18.0 | 111/111 |
| `fastify-packages`(Fastify에서 받아들이는 패키지: `@nestjs/jwt`, `@nestjs/event-emitter`, `cron`과 함께 쓰는 `@nestjs/schedule`, `@nestjs/swagger`의 데코레이터, zod와 valibot) | M23, 0.18.0 | 59/59 |
| `fastify-typeorm`(Fastify 위의 TypeORM. 쿼리, 매개변수, 폼 객체를 리포지토리에 그대로 넘김) | M23, 0.18.0 | 31/31 |
| `fastify-prisma`(Prisma로 같은 것) | M23, 0.18.0 | 30/30 |
| `fastify-top-level`(`main.ts` 최상위의 `const app = await NestFactory.create()`, Fastify) | M23, 0.18.0 | 6/6 |
| `bootstrap-top-level`(Express로 같은 것. 그 자리에서 부르는 `app.get(X).m()`) | M23, 0.18.0 | 6/6 |
| `uploaded-file`(가드, 미들웨어, 데코레이터가 요청에 넣은 것의 `@UploadedFile()`과 `@UploadedFiles()`, 그리고 그 위의 `ParseFilePipe`) | M23, 0.18.0 | 63/63 |
| `fastify-uploaded-file`(업로드 없이 같은 것, Fastify) | M23, 0.18.0 | 44/44 |
| `sse-middleware`(helmet, cookie-parser, 본문 파서, 애플리케이션 함수 뒤의 `@Sse()` 스트림) | M23, 0.18.0 | 66/66 |
| `sse-cors`(`app.enableCors()`와 함께 같은 것) | M23, 0.18.0 | 73/73 |
| `pipe-metadata`(파이프가 `metadata`에서 읽는 것: `metatype`, `type`, `data`) | M24, `main` | 51/51 |
| `builder-swc`, `builder-webpack`(`"builder": "swc"`와 `"webpack"`이 쓰는 파라미터 타입, `ValidationPipe`, 클래스의 필드) | M24, `main` | 26/26, 26/26 |
| **합계** | | **6625/6625** |

0.3.0 표시가 있는 앱은 0.3.0에서, 0.4.0 표시가 있는 앱은 0.4.0에서, 0.5.0 표시가 있는 앱은 0.5.0에서, 0.6.0 표시가 있는 앱은 0.6.0에서, 0.7.0 표시가 있는 앱은 0.7.0에서, 0.8.0 표시가 있는 앱은 0.8.0에서, 0.9.0 표시가 있는 앱은 0.9.0에서, 0.10.0 표시가 있는 앱은 0.10.0에서 추가됐습니다. M16b의 변경은 0.11.0으로 배포했고, 0.12.0 표시가 있는 앱은 M17의 앱으로 0.12.0으로 배포했습니다. M18의 앱과 케이스는 0.13.0으로 배포했습니다. 0.14.0 표시가 있는 앱은 M17b의 앱으로 0.14.0으로 배포했습니다. 0.16.0 표시가 있는 앱은 M20의 앱으로 0.16.0으로 배포했습니다. 0.17.0 표시가 있는 앱은 M21과 M22의 앱으로 0.17.0으로 배포했습니다. 0.18.0 표시가 있는 앱은 M23의 앱으로 0.18.0으로 배포했습니다. `main` 표시가 있는 앱은 M24의 앱으로 아직 배포하지 않았습니다. `orm-typeorm-*`, `orm-prisma-*`, `fastify-typeorm`, `fastify-prisma`의 수에는 [문장 로그와 테이블 덤프](#a-database)가 들어 있습니다. 수치는 M17b의 마지막 빌드 커밋인 `20e0c32`에서 두 모드로 잰 것입니다(macOS arm64, Apple M5, Node.js 26.15.0. M16의 앱 열한 개 중 열 개, M16b의 `sample-29-file-upload`, `multer` 케이스, M17의 앱 네 개, M18이 바꾼 앱 여섯 개, M17b의 앱 세 개는 CI의 Node인 Node.js 22.24.0으로도). `@types/node` 25와 26에서 프론트엔드가 타이머 전역을 찾는 방식만 바꾼 `ffb3f35`도 엔진 모드에서 다시 4879/4879 일치했습니다. `cargo test --workspace`는 `af8ffbf`에서 테스트 582개를 실행합니다(`20e0c32`에서 542개 통과, `ffb3f35`에서 544개, 0.15.0으로 배포한 dotenv와 최상위 코드 거부와 그 수정들이 나머지를 추가. macOS arm64, Node.js 26.15.0), `82e1cab`에서는 595개(M19, 0.16.0: `standalone_context.rs`의 13개), `47e89fe`에서는 607개(M20, 0.16.0: `node_files.rs`와 `sse.rs`), `949683e`에서는 624개(M21: `standard_schema.rs`, `zod.rs`, `valibot.rs`), `222cbb7`에서는 630개(M22: `views.rs`, `hbs.rs`), `f512cf2`에서는 639개, `9beb14e`에서는 642개, `10da02e`에서는 645개(M21과 M22의 수정), `4f8280a`에서는 647개(함께 시작한 쿼리의 순서), `3937c19`에서는 648개(0.17.2), `795de70`에서는 682개(M23), `1c5f27a`에서는 731개입니다(M24). M20의 앱 세 개와 `stdlib-node` 케이스 14개(앱 76개, 4924/4924)는 `47e89fe`에서 두 모드로 실행했고, M21의 앱 네 개(앱 80개, 5006/5006)는 `949683e`에서 두 모드로, 그리고 Node.js 22.24.0과 24.24.0, @nestjs/common 12.0.0(core와 platform-express 12.0.1, express 5.2.1), 12.4.2, 12.7.6에서도 실행했습니다. M22의 앱 세 개(앱 83개, 5053/5053)는 `222cbb7`에서 두 모드로, 그리고 Node.js 22.24.0과 24.24.0, platform-express 12.0.1(express 5.2.1), 12.4.2, 12.5.0, 12.7.6에서도 실행했습니다. 수정과 `views-extension`(앱 84개, 5079/5079)은 `f512cf2`에서, `ValidationPipe` 수정(5101/5101)은 `9beb14e`에서, 0.17.0의 마지막 수정([GHSA-36jw-g5qj-89v3](https://github.com/junjuny0227/nest-ultrafast/security/advisories/GHSA-36jw-g5qj-89v3), 5138/5138)은 `10da02e`에서, 함께 시작한 쿼리의 순서 수정(5141/5141)은 `4f8280a`에서 두 모드로 실행했습니다. M23의 앱 열여섯 개(앱 100개, 6504/6504)는 `795de70`에서 두 모드로 실행했고, 그중 라우팅, 본문, 접두사, 정적 파일, 뷰를 보는 앱 일곱 개는 만드는 동안 Node.js 22.24.0과 24.24.0, Nest 12.6.2와 12.7.6에서도 실행했습니다. `pipe-metadata`와 M24가 더한 케이스(앱 103개, 6625/6625)는 `1c5f27a`에서 두 모드로 실행했습니다. 실제 Nest와 비교하는 검사가 아홉 가지 더 있습니다.

- `node difftest/wiring.mjs`: 연결 픽스처마다 실제 Nest는 시작을 거부하고 `nest-ultrafast build`는 빌드를 거부하는데, **메시지가 같아야 합니다**. 16/16 일치.
- `node difftest/shutdown.mjs`: `SIGTERM`, `SIGINT`, `SIGHUP`에 대한 `app.enableShutdownHooks()`. 각 프로세스가 출력하는 훅 줄과 종료 방식을 비교합니다. 0.16.0(M20)부터 클라이언트가 이벤트 스트림을 읽는 중에 샘플 `28-sse`(`forceCloseConnections: true`)에 보내는 `SIGTERM`도 비교합니다. 그리고 0.18.0(M23)부터는 두 훅이 1.5초씩 기다리는 애플리케이션이 시그널부터 원시 클라이언트 31개에 응답하는 것을 비교합니다. 클라이언트가 받은 바이트, 훅이 실행되는 동안 연결이 닫혔는지, 어느 핸들러가 실행됐는지입니다. `01c6a6b` 기준 5/5 일치(전에는 4/4).
- `node difftest/observe.mjs`(M9): `run.mjs`가 비교하지 않는, `@nestjs/observe`가 더하는 로그 줄. `nest-new` 앱의 시작 안내문(`LOG`, 그리고 `NODE_ENV=production`일 때 `WARN`), `observe` 앱의 35줄("produced no spans" 오류, 500의 오류, 그리고 각 줄 끝의 `   Trace ID:`. `x-request-id`나 무작위 UUIDv7이며 처음 나온 순서로 마스킹), 그리고 Observe를 연결시키므로 바이너리를 시작할 때 멈춰야 하는 변수 세 가지입니다. 비교 전에 Nest의 `[Nest] <pid> - <date>` 접두사와 바이너리의 `nest-ultrafast: `를 떼어 냅니다. 6/6 일치.
- `node difftest/startup.mjs`(0.3.0부터): `main.ts`가 listen 전과 직후에 하는 일을 앱 26개, 시나리오 116개로 비교합니다(M15가 17개를 더함: 코드로서의 부트스트랩, Express 계층, 애플리케이션 자체의 로거, 미들웨어. M16이 25개를 더함: 두 `abortOnError` 값에서 `bufferLogs`와 핸들러가 있을 때와 없을 때의 Nest ExceptionsZone, 파일을 불러오는 중의 throw. M19, 0.16.0, 15개: 아무것도 listen하지 않고 스스로 끝나는 독립 실행형 애플리케이션 컨텍스트로, 바꾸지 않은 공식 샘플 `18-context`, `context`, `context-rethrow`의 종료 상태, stdout, stderr, 로거 줄을 비교합니다. `get()`, `select()`, `{ strict: true }`, `resolve()`, 다시 부르는 `init()`, Nest 순서의 생명주기 훅 다섯 개, 두 번의 `close()`, 그 뒤의 타이머, Nest의 ExceptionsZone 안팎에서 없는 토큰과 모듈, 던지는 `onModuleInit`과 종료 훅 하나하나, `bufferLogs`와 함께 쓰는 `abortOnError: false`. 0.18.0(M23)부터 8개: Fastify 애플리케이션이 listen하는 주소, 잘못되거나 이미 쓰는 포트, `listen()`의 호스트와 콜백). 시나리오마다 실제 Nest와 바이너리를 같은 포트에서 차례로 시작해, listen하는지와 어느 호스트에서 하는지(`0.0.0.0`, `127.0.0.1`, `::1`, `localhost`, `::`), 시작이 실패할 때의 종료 상태(훅이 throw, `PORT`가 숫자가 아니거나 범위 밖, 포트 사용 중, 해석되지 않는 호스트, listen 뒤의 throw, `.catch()` 핸들러가 있을 때와 없을 때), stdout 줄(`await app.getUrl()` 포함), stderr 줄(`.catch()` 핸들러의 `console.error` 줄 포함, 바이너리 자신의 `nest-ultrafast:` 줄과 Node의 처리되지 않은 거부 보고는 제외), 그리고 애플리케이션의 `Logger` 줄을 비교합니다. `Logger` 줄은 양쪽 모두 `LEVEL [Context] message`로 줄이고, Nest 자신의 시작 줄은 뺍니다(M11부터는 시작이 실패할 때 Nest의 `ExceptionHandler` 항목 뒤에 오는 V8 프레임도, M19부터는 바이너리에는 없는 Node stderr의 모든 V8 프레임도 뺍니다. M15부터 애플리케이션 자체의 로거가 출력하는 것은 애플리케이션의 출력이므로 쓰인 그대로 비교합니다). `795de70` 기준 116/116 일치(M23 전에는 108/108, M19 전에는 93/93).
- `node difftest/logs.mjs`(M10): 애플리케이션의 `Logger` 필드, 정적 `Logger`, Nest의 `ExceptionsHandler`가 시작할 때와 요청마다 쓰는 줄을 양쪽 모두 `LEVEL [Context] message`로 줄여 비교합니다. `{ timestamp: true }` 로거의 ` +<ms>ms`는 ` +<n>ms`로 가리고(붙었는지는 비교), V8 스택 프레임(`    at ` 줄)도 가립니다. 바이너리에는 없는 것이기 때문입니다. M10에서는 `ExceptionsHandler` 줄 뒤만 가렸고, M11부터는 애플리케이션의 줄도 잡은 오류를 출력할 수 있으므로 모든 기록에서 가립니다(오류의 속성을 여는 ` {`는 남깁니다). 실행은 열다섯 가지입니다. `logger-providers`를 모든 레벨, `NEST_LOG_LEVEL=warn`, `>=debug`, `error,log`로, `exceptions`, `caught-errors`, 그리고 `event-emitter`(throw하는 `@OnEvent` 리스너의 `ERROR [Event]` 줄. 리스너 오류의 텍스트가 V8의 것이면 바이너리는 대신 자신의 줄을 쓰고, 그 기록이 있다는 것만 비교합니다), `passport`(jsonwebtoken과 passport-local이 콜백 대신 throw하는 오류의 `ERROR [ExceptionsHandler]` 줄), 그리고 M15부터 `bootstrap-app-logger`(`bufferLogs`와 함께 쓰는 애플리케이션 자체의 로거)와 `middleware`(미들웨어 안의 `Logger` 줄, `next(new Error())`의 `ExceptionsHandler` 줄), 그리고 M16부터 `einvoice-nest`(multipart와 JSON 요청에 대한 e-invoice-eu의 `LoggingInterceptor` 줄. 소요 시간과 시작 URL의 포트는 가리고, 가린 횟수를 셈), 그리고 0.16.0(M20)부터 `sse-values`(이벤트 스트림의 헤더가 나간 뒤 오류에 대한 `RouterResponseController`의 `ERROR` 줄), 0.17.0(M22)부터 `views`(Express가 오류에 붙이는 `View`와 함께 없는 뷰, 없는 레이아웃, 객체가 아닌 데이터)와 `views-extension`(배열로 준 디렉터리 하나에 없는 뷰), 0.18.0(M23)부터는 `fastify-prefix`(`console.log`로 출력한 Fastify의 쿼리와 매개변수, `ExceptionsHandler` 줄). 15/15 일치.
- <span id="scheduled-jobs"></span>`node difftest/schedule.mjs`(M17): `run.mjs`가 볼 수 없는 `@nestjs/schedule` 작업이 쓰는 줄. 시나리오마다 실제 Nest와 바이너리를 같은 벽시계 순간(초의 `.100`에 맞춤)에 시작해 둘 다 실행하고, 어느 쪽에서도 작업이 쓰는 순간과 떨어진 같은 순간에 둘 다 끝낸 뒤, 각자 쓴 것을 `logs.mjs`처럼 줄여 비교합니다(작업들이 같은 순간에 쓰면 로거 컨텍스트별로). cron 작업은 벽시계로 실행되므로 양쪽의 틱이 같은 초에 옵니다. cron의 기한 초과 경고(늦은 타이머는 머신의 부하)와, 바이너리가 재현하지 않는 작업 오류의 텍스트(바이너리는 그 자리에 자신의 줄을 씀)는 빼고 그 수를 셉니다. 시나리오는 세 개입니다. 포트 말고는 그대로인 공식 샘플 `27-scheduling`을 `@Cron('45 * * * * *')`이 창 안에서 실행되도록 41초에 시작해 `@Timeout(5000)`, `@Interval(10000)` 줄과 함께 비교합니다(샘플에는 라우트가 없어 이렇게 일치를 판정하며, 소유자의 결정입니다). `schedule-jobs`(작업 오류, 겹치고 건너뛰는 `waitForCompletion` 틱, 비활성 작업), `schedule-shutdown`(`waitForCompletion` 틱 도중의 `SIGTERM`: 작업이 `onApplicationShutdown` 전에 끝남, 그리고 각 프로세스가 끝난 방식). M17b가 여섯 개를 더했습니다. `schedule-dynamic`의 두 개(실행 중에 만든 작업의 `onTick`이 던지는 경우를 cron 자신의 `[Cron] error in callback` 줄로 비교하며 프레임은 가림. `SIGTERM`: 레지스트리의 실행 중 작업, interval, timeout이 `onApplicationShutdown` 전에 멈추고 넣지 않은 작업은 계속 실행됨), 그리고 타이머 콜백의 오류가 밖으로 나올 때 프로세스가 끝나는 방식을 비교하는 `timers`의 네 개(동기 `Error`, `await` 뒤의 async 거부, 속성까지의 interval `HttpException`, `TimeoutOverflowWarning` 뒤의 throw)입니다. 둘 다 상태 1로 끝나며, Node의 소스 줄, 캐럿, 프레임, `Node.js v<version>` 줄은 빼고 비교합니다([알려진 차이](./compatibility#behavior-that-is-not-reproduced)). 9/9 일치.
- <span id="raw-connections"></span>`node difftest/wire.mjs`(M23, 0.18.0부터): 연결의 바이트. `run.mjs`는 HTTP 클라이언트로 온전한 요청을 보내므로 볼 수 없습니다. 1,229행 각각을 실제 Nest와 바이너리에 TCP로 한 단계씩 보냅니다. 앱은 `wire-express` 556, `wire-mounted` 226(경로 아래의 JSON 파서 하나), `wire-fastify` 447의 세 개입니다. 단계마다 응답한 바이트, 연결이 닫히는 때, 어느 핸들러가 어떤 본문으로 실행됐는지를 비교합니다. 아무 데서나 자르거나, 천천히 보내거나, 중간에 끊거나, 형식이 잘못된 헤드와 본문, `Expect: 100-continue`, 트레일러가 있는 chunked 본문, 파이프라인된 요청, 자기 쪽을 닫거나 연결을 재설정하는 클라이언트입니다. 16행은 고정해 둔 [알려진 차이](./compatibility#behavior-that-is-not-reproduced)로, 적어 둔 대로 다른지 확인합니다. 그 뒤 모든 소켓이 닫혔어야 하고, 두 서버는 한꺼번에 많은 연결을 받은 뒤에도 응답해야 하며, 어떤 파서도 보관하면 안 되는 64 MiB 본문 네 개로 프로세스가 32 MiB 넘게 커지면 안 됩니다. `01c6a6b` 기준 Node.js 22.24.0과 26.15.0에서 두 모드 모두 1,229/1,229가 기대대로입니다.
- <span id="gateways"></span>`node difftest/ws.mjs`와 `node difftest/io.mjs`(M24, `main`에 있음): WebSocket 게이트웨이. `ws.mjs`는 바꾸지 않은 공식 샘플 `16-gateways-ws`를 포함해 `WsAdapter`를 쓰는 앱 여섯 개에 원시 바이트를 보내고, 클라이언트마다 받은 모든 바이트, 연결이 끝나는 때, 애플리케이션이 출력하는 것을 비교합니다. 메시지 여러 개를 한 패킷에 담으므로, 응답의 순서가 핸들러마다 마이크로태스크를 몇 번 거치는지 보여 줍니다. `io.mjs`는 포트만 바꾼 샘플 `02-gateways`를 포함해 Socket.IO를 쓰는 앱 여덟 개를 원시 WebSocket 클라이언트, 폴링만 하는 클라이언트, 실제 `socket.io-client`로 움직이며 모든 패킷을 순서대로 비교합니다. `1c5f27a` 기준 두 모드에서 `ws.mjs`는 Node.js 26.15.0에서 429/429, 24.24.0에서 427/427, 22.24.0에서 426/426이고(더 새로운 Node만 하는 일을 보는 행은 그 버전부터 실행), `io.mjs`는 셋 모두에서 182/182입니다. 26.15.0에서 Nest 12.5.1과 12.7.6, ws 8.23.4로도 429/429와 182/182입니다. `976d5ea` 전의 실행에서 한 번 실패한 행(기다리는 메시지 1,100개)의 원인을 찾아 고쳤습니다. 다시 읽기 시작한 클라이언트의 메시지가 기한이 된 타이머보다 뒤로 밀릴 수 있었습니다.

**두 빌드 모드.** 한 번의 실행은 한 모드를 확인합니다. 기본값인 [엔진 모드](./how-it-works#engine-mode), 또는 `--native`를 준 네이티브 빌드입니다. 모든 앱이 두 모드에서 실행되고 두 모드 모두 일치합니다(`1c5f27a` 기준 각각 6625/6625). `node difftest/wiring.mjs`, `node difftest/shutdown.mjs`, `node difftest/observe.mjs`, `node difftest/startup.mjs`, `node difftest/logs.mjs`, `node difftest/schedule.mjs`, `node difftest/wire.mjs`, `node difftest/ws.mjs`, `node difftest/io.mjs`도 같은 플래그를 받으며 두 모드에서 16/16, 5/5(M23 전에는 4/4), 6/6, 116/116(M23 전에는 108/108), 15/15(M23 전에는 14/14), 9/9, 1,229/1,229, 429/429, 182/182 일치합니다. `--engine`은 여전히 받아들이지만 아무것도 바꾸지 않습니다. 한 모드에서만 동작하는 앱이 있다면 `difftest/run.mjs`의 `excluded` 표에 이유와 함께 적히고, 전체 실행이 그 앱을 건너뛰었다고 알립니다. 지금 이 표는 비어 있습니다. candidate 빌드 말고는 케이스와 비교 방식을 포함해 두 모드가 모두 같습니다.

::: tip 음성 대조
러너가 실제로 실패할 수 있는지 확인하려고, 런타임 동작을 일부러 잠시 망가뜨리고 차등 테스트를 다시 돌렸습니다. 라우트 매칭을 대소문자 구분으로 바꾸기, `ParseIntPipe` 메시지 바꾸기(params: 95/104), 라이프사이클 훅 순서 뒤집기(di: 43/45), 인터셉터 체인을 거꾸로 중첩하기(pipeline: 54/59), 캐시 키를 `request.path`로 바꾸기(cache-manager: 19/60), env 파일이 프로세스를 이기게 하기(config: 72/76), `get`이 프로퍼티 경로를 나누지 않게 하기(config: 64/76), 런타임이 `x-request-id`를 무시하게 하기(observe.mjs: 5/6), 전역 접두사의 조건식 뒤집기(bootstrap-imported: 1/6), 고정 CORS origin의 `Vary` 빼기(cors-fixed: 1/16) 등입니다. M10 앱마다 자기 대조 실험이 있습니다. `return` 뒤의 `finally`를 건너뛰고 `instanceof`가 클래스 자신을 무시하게 하기(exceptions: 48/62), `res.send`가 `304`로 답하지 않게 하기(req-res: 67/72), `plainToInstance`가 DTO 필드를 정의하지 않게 하기(swagger: 24/29), 기본값을 `null`에도 적용하고 `switch`가 다음 절로 넘어가지 않게 하기(syntax: 54/68), 커스텀 데코레이터의 순서와 `data` 바꾸기(params-custom: 70/80), 로거가 메시지의 마지막 줄을 빠뜨리게 하기(logs.mjs: 0/4)입니다. M11 앱도 마찬가지입니다. bearer 스킴을 대소문자 구분으로 비교하고 기본 `handleRequest`에서 `!user`를 빼기(passport: 23/86), 오류의 이름과 메시지를 마지막 `": "`에서 나누기(caught-errors: 70/71), `TokenExpiredError`를 `JsonWebTokenError`로 부르고 분을 초로 읽기(jwt: 당시 49/53), 거부된 문자열이 `instanceof Error`에 true로 답하기(event-emitter: 33/38)입니다. M12 앱도 마찬가지입니다. `toFixed`의 동점 규칙을 바꾸고 final sigma를 끄고 `Math.round`를 Rust의 것으로 하기(stdlib-strings: 228/252), 로컬 필드를 한 시간 밀고 다른 두 가지를 망가뜨리기(stdlib-date: 당시 190/313), 스냅샷 위에서 순회하고 다른 세 가지를 망가뜨리기(stdlib-collections: 338/387), TimSort의 gallop 임계값을 바꾸고 다른 네 가지를 망가뜨리기(stdlib-arrays: 637/670), HMAC-SHA256을 SHA-224로 계산하고 다른 것들을 망가뜨리기(stdlib-node: 869/895)입니다. M13 앱마다도 그렇습니다. `Date` 매개변수를 `+01:00` 오프셋으로 쓰기(orm-typeorm-basic: 22/27), 포털 대신 문장을 `Describe`하기(orm-typeorm-basic: 26/27, 문장 로그만), TypeORM의 바깥 괄호 없는 `WHERE`(orm-typeorm-read: 48/49, 문장 로그), `RETURNING`에서 기본값 컬럼 빼기(orm-typeorm-write: 32/39), `START TRANSACTION` 대신 `BEGIN`(orm-typeorm-migrate: 5/6), 조인을 페이지로 나눌 때 정렬에서 기본 키 빼기(orm-typeorm-qb: 49/50)입니다. M14 앱마다도 그렇습니다. SQL 자리 표시자를 2부터 번호 매기기(orm-prisma-read: 8/36), 매개변수화한 쿼리 대신 리터럴 쿼리를 컴파일하기(orm-prisma-read: 35/36, `ILIKE`에서 문장 로그), `groupBy`의 키를 집계 앞에 두기(orm-prisma-relations: 59/62), 쓰기를 내부 트랜잭션 없이 하기(orm-prisma-write: 52/56), throw 뒤에 `ROLLBACK` 대신 `COMMIT`(orm-prisma-tx: 21/27), 인자를 무시하는 함수 값(orm-prisma-tx: 모드마다 13개 이상 실패)입니다. M15 앱마다도 했습니다. `enableCors()`를 붙이지 않기와 `credentials` 끄기(bootstrap-code: 각각 0/14), `x-powered-by` 무시(express-settings: 0/47), `trust proxy` 홉 수를 하나 어긋나게 하기(express-defaults: 당시 12/13), Nest의 JSON 파서를 이름으로 건너뛰지 않기(express-defaults: 15/16), `InstanceLoader`의 문구를 바꾸고 접두사 없는 컨트롤러 줄(startup.mjs: 애플리케이션 로거 시나리오 0/5), falsy인 `j:` 쿠키를 파싱하고 helmet의 제거를 무시하며 마운트 경로를 떼지 않기(middleware: 당시 26/36)입니다. M16도 마찬가지입니다. ExceptionsZone의 종료를 다시 throw로 바꾸기(startup.mjs: zone-abort 3/7), 버퍼 출력 빼기(zone-abort와 zone-rethrow 5/13), `abortOnError: false` 버리기(zone-rethrow 2/6), zone이 프로세스를 끝낸 뒤에도 마이크로태스크 실행하기(zone-abort-plain 3/4), `array[i] = v`를 아무 일도 안 하게 하기(einvoice-nest: 22/28), `res.send(buffer)`를 JSON으로 보내기(einvoice-nest: 27/28), `response.statusCode`를 늘 200으로(logs.mjs einvoice-nest: 0/1). M16b도 마찬가지입니다. 감지한 타입의 메시지 바꾸기(sample-29-file-upload: 16/20), 거기에 `overrideMimeType`까지 무시하기(multer: 101/109). M17도 마찬가지입니다. `Retry-After` 이름 바꾸기(throttler-named: 9/19, throttler-guard: 10/16), NAT64를 6.9.0으로 옮기기(throttler: 45/46), 컨트롤러보다 프로바이더를 먼저 순회하기(schedule: 14/17), 빈 작업 이름을 UUID로 바꾸기(schedule: 12/17), 그리고 `schedule.mjs`에서 `waitForCompletion` 틱을 더는 건너뛰지 않거나 로거 컨텍스트 이름을 바꾸기(schedule-jobs), 실행 중인 작업을 기다리지 않는 종료(schedule-shutdown). M17b도 마찬가지입니다. interval을 다시 예약하지 않고, `clearTimeout()`과 `refresh()`가 아무것도 하지 않고, `hasRef()`가 늘 true이며 지연 시간을 바꾸지 않기(timers: 3/9), 타이머 콜백이 던져도 끝내지 않기(`schedule.mjs` timers: 0/4), cron의 릴리스 스위치 무시하기(schedule-cron-442가 `/cron/times`에서 실패), 삭제한 interval을 clear하지 않기(schedule-dynamic이 `/jobs/delete`에서 실패), 빈 변수에서 `||`가 기본값으로 가지 않기(schedule-dynamic: 17/18), cron의 `[Cron] error` 텍스트 바꾸기(`schedule.mjs` schedule-dynamic: 1/2). 모든 변경은 이후 되돌렸습니다.
:::

`crates/nest-ultrafast-runtime/tests/js_semantics.rs`는 런타임의 JavaScript 의미(숫자 포맷, `JSON.parse` 오류, 프로퍼티 순서, `+`, 쿼리·본문 파싱, `console.log` 포맷)를 생성한 수천 개의 입력으로 실제 Node.js 프로세스와 비교합니다. M12부터는 `builtins.rs`, `dates.rs`, `collections.rs`, `arrays.rs`, `node.rs`가 표준 라이브러리 호출을 Node 26과 같은 방식으로 비교합니다(`builtins.rs`, `arrays.rs`, `node.rs`는 CI의 Node인 Node 22로도). M16b부터는 `file_type.rs`가 file-type 22.3.0의 포팅을 입력 92,543개로 `fileTypeFromBuffer()`와, `file_type_inflate.rs`가 그 압축 해제기를 스트림 150,000개로 Node의 `DecompressionStream('deflate-raw')`와 비교하며, Node 26.15.0과 22.24.0에서 차이가 없습니다. M17부터는 `cron.rs`가 cron 4.4.0과 luxon 3.7의 포팅을 Node의 패키지와 비교합니다. 표현식, 시간대, 시작 시각으로 생성한 케이스 158,060개(30분, 45분, 2시간, 음수, 자정 변경이 있는 23개 시간대의 2015~2036년 모든 DST 변경 포함)마다 cron의 오류나 이어지는 실행 시각 세 개, 넣은 모든 시간대의 1970~2100년 각 전환 시점 오프셋, `TZ` 값 8개에서의 프로세스 시간대, `process.versions.tz`와 비교한 넣은 tz 릴리스이며, Node 26.15.0과 22.24.0에서 차이가 없습니다. DST 공백, 모호한 시각의 추정, 시간을 되돌릴 때의 보정, 단계 파싱을 망가뜨리면 케이스 3,138~12,480개가 달라졌습니다. 0.18.0(M23)부터 `fastify.rs`는 이식한 Fastify의 부분을 설치된 패키지와 비교하고(쿼리 문자열 4,000개, URL 18,000개, 본문 5,000개), `fastify_static.rs`는 @fastify/send의 부분을 비교하며(`Range` 헤더 20,000개, 알려진 모든 확장자), `hbs.rs`는 템플릿을 @fastify/view가 Handlebars를 부르는 방식으로도 렌더링합니다.

## 코퍼스 {#the-corpus}

코퍼스는 실제 코드에 대한 진척을 잽니다. nestjs/nest 저장소의 **샘플 앱 39개**(`sample/01-cats-app`부터 `sample/39-file-storage`까지)를 커밋 `41d2d064e13c48999ef71f60cbefd6e549b88012`(`41d2d06`)에 고정하고, 코드를 바꾸지 않고 빌드합니다.

```bash
npm run corpus                                       # node corpus/run.mjs: all 39 apps, both modes
node corpus/run.mjs --app 01-cats-app                # one app
node corpus/run.mjs --app 01-cats-app --mode native  # one mode: engine, native or both (the default)
```

러너는 앱마다 의존성을 설치하고, 엔진 모드(`nest-ultrafast build`)로 빌드한 다음 네이티브 모드(`nest-ultrafast build --native`)로 빌드합니다. 빌드가 성공했고 `corpus/cases/<app>.json`이 있으면, 다음 빌드가 덮어쓰기 전에 차등 테스트의 코드로 그 빌드를 실제 Nest와 비교합니다. 결과는 앱과 모드마다 결과 하나를 담은 `corpus/results.json`이며, diff에 실제 변화만 나타나도록 결정적으로 만들어집니다. 러너는 마지막에 두 모드의 결과가 어디서든 다른지 알려 줍니다.

**현재 상태: 두 모드 모두 39개 중 21개 빌드, 7개 일치**(`corpus/results.json`. 앱 33개는 `main`에 있는 M24의 `976d5ea`에서 Node.js 26.15.0으로 측정). 포트 3000을 쓰는 일치 샘플 여섯 개(`01-cats-app`, `20-cache`, `21-serializer`, `24-serve-static`, `25-dynamic-modules`, `30-event-emitter`)는 M16 전 마지막 전체 실행의 기록을 그대로 두었고, 다른 포트를 쓰는 사본은 `976d5ea`에서 두 모드 모두 102/102 케이스로 일치합니다. 두 모드는 모든 앱에서 같고, 빌드되지 않는 18개의 위치가 표시된 진단까지 하나하나 같습니다. (M23에서는 19/39, M22에서는 13/39가 빌드됐고, M5부터 M17b까지는 8/39가 빌드되고 6개가 일치했고, M5 전에는 5/39와 3개, M4와 M3b에서는 1/39였습니다.) M9 재실행에서 상태가 바뀐 앱은 없습니다. `39-file-storage`에서 `@nestjs/config`는 이제 번역되지만 여전히 `@nestjs/storage`, multer 등이 필요하고, 여섯 개 앱은 이전과 다른 진단을 보고합니다(예: `NestFactory.create()` 옵션을 이제 그 옵션 위치에서 보고). `nest new` 앱은 nestjs/nest 샘플이 아니므로 차등 테스트와 `nest new` 워크플로가 다룹니다.

M16(0.10.0), M16b, M17, M18, M17b는 샘플 코퍼스를 다시 실행하지 않았습니다(포트 3000을 씀). `d20265c`(M17b)에서 39개 모두에 `nest-ultrafast check --json`을 실행하면 `3f9733b`(M18), `8edcd0e`(M17) 때처럼 12개가 통과합니다(모든 샘플이 Nest 12.6.2를 설치하므로 M18의 낮아진 하한은 아무것도 바꾸지 않고, 실행 중에 작업을 만들거나 타이머 전역을 부르는 샘플은 없음). 아래 8개, `11-swagger`와 `19-auth-jwt`(M16부터)이며 이 둘의 소스는 차등 테스트 앱 `sample-11-swagger`(22/22)와 `sample-19-auth-jwt`(24/24)로 두 모드에서 일치합니다. 그리고 `29-file-upload`(M16b, 0.11.0부터)이며, 포트 말고는 그대로인 그 소스가 `sample-29-file-upload`(20/20)로 실행됩니다. 그리고 `27-scheduling`(M17, 0.12.0부터)이며, 라우트가 없어 [스케줄러 비교](#scheduled-jobs)로 두 모드에서 일치합니다(포트 말고는 소스 그대로인 `sample-27-scheduling`). M17 전에는 `@nestjs/schedule`에서 멈췄고, 0.11.1에서는 11개가 통과했습니다(`7394b20`). M19(0.16.0)에서는 **`82e1cab` 기준 13개가 통과**합니다. 아무것도 listen하지 않는 독립 실행형 애플리케이션 컨텍스트인 `18-context`가 더해졌고, 샘플 러너가 이제 이를 실행 전체로 비교합니다(`corpus/cases/18-context.json`의 `"exits": true`: `difftest/startup.mjs`처럼 종료 상태, stdout, stderr, 로거 줄). `node corpus/run.mjs --app 18-context`(`3ba3037` 기준, 포트를 쓰지 않음)는 두 모드에서 `matches`, 1/1로 기록하므로 `results.json`은 9/39 빌드, 7 일치였습니다. M20(0.16.0)에서는 **`f81c1ab` 기준 14개가 통과**합니다. `28-sse`가 더해졌습니다. 이 샘플은 고정 포트 3000에서 listen하므로 코퍼스 케이스가 없고, `node corpus/run.mjs --app 28-sse`는 두 모드에서 `builds`로 기록하며(10/39 빌드, 7 일치), 포트 말고는 그대로인 소스가 차등 테스트 앱 `sample-28-sse`로 실행됩니다(두 모드에서 6/6, 이벤트 스트림을 타이밍과 함께 바이트 단위로 비교). M21(0.17.0)에서는 **`949683e` 기준 16개가 통과**합니다. `35-zod-validation`과 `36-valibot-serializer`가 더해졌습니다. 둘 다 고정 포트 3000에서 listen하므로 코퍼스 케이스가 없고, 각각의 `node corpus/run.mjs --app`은 두 모드에서 `builds`로 기록하며(12/39 빌드, 7 일치), 포트 말고는 그대로인 소스가 차등 테스트 앱 `sample-35-zod-validation`(20/20)과 `sample-36-valibot-serializer`(3/3)로 두 모드에서 실행됩니다. M22(0.17.0)에서는 **`222cbb7` 기준 17개가 통과**합니다. `15-mvc`가 더해졌습니다. 이 샘플도 고정 포트 3000에서 listen하므로 두 모드에서 `builds`로 기록하고(13/39 빌드, 7 일치), 포트 말고는 그대로인 소스가 차등 테스트 앱 `sample-15-mvc`로 실행됩니다(두 모드에서 9/9). M23(0.18.0)에서는 **`795de70` 기준 19개가 통과**합니다. `10-fastify`와 `17-mvc-fastify`가 더해졌고, 둘 다 고정 포트 3000을 씁니다. 두 모드에서 `builds`이며, 이 실행은 M16부터 M17 사이에 지원하게 된 `11-swagger`, `19-auth-jwt`, `27-scheduling`, `29-file-upload`도 `builds`로 기록했습니다(19/39 빌드, 7 일치). 새 샘플 두 개는 포트 말고는 그대로인 소스가 차등 테스트 앱 `sample-10-fastify`(20/20)와 `sample-17-mvc-fastify`(15/15)로 두 모드에서 실행됩니다. M24(`main`에 있고 아직 배포하지 않음)에서는 **`976d5ea` 기준 21개가 통과**합니다. `02-gateways`와 `16-gateways-ws`가 더해졌고, 둘 다 고정 포트 3000을 쓰며 두 모드에서 `builds`입니다(21/39 빌드, 7 일치). 차등 테스트 앱 `sample-02-gateways`와 `sample-16-gateways-ws`로는 두 모드에서 [게이트웨이 검사](#gateways)에 일치합니다.

| 앱 | 상태(엔진, 네이티브 공통) | 케이스 |
| --- | --- | --- |
| `01-cats-app` | matches | 20/20 |
| `20-cache` | matches | 15/15 |
| `21-serializer` | matches | 12/12 |
| `24-serve-static` | matches | 23/23 |
| `25-dynamic-modules` | matches | 15/15(무작위 id 마스킹) |
| `30-event-emitter` | matches | 17/17(stdout 비교) |
| `28-sse`(M20, 0.16.0) | builds | 없음: 고정 포트 3000에서 listen합니다. 사본 `sample-28-sse`가 일치합니다(6/6) |
| `35-zod-validation`, `36-valibot-serializer`(M21, 0.17.0) | builds | 없음: 고정 포트 3000에서 listen합니다. 사본이 일치합니다(20/20, 3/3) |
| `15-mvc`(M22, 0.17.0) | builds | 없음: 고정 포트 3000에서 listen합니다. 사본 `sample-15-mvc`가 일치합니다(9/9) |
| `10-fastify`, `17-mvc-fastify`(M23, 0.18.0부터) | builds | 없음: 고정 포트 3000에서 listen합니다. 사본이 일치합니다(20/20, 15/15) |
| `02-gateways`, `16-gateways-ws`(M24, `main`에 있음) | builds | 없음: 고정 포트 3000에서 listen합니다. 차등 테스트 앱으로는 [게이트웨이 검사](#gateways)에서 일치합니다 |
| `11-swagger`, `19-auth-jwt`, `29-file-upload`(M16, M16b) | builds | 없음: 고정 포트 3000에서 listen합니다. 사본이 일치합니다(22/22, 24/24, 20/20) |
| `27-scheduling`(M17, 0.12.0) | builds | 없음: 라우트가 없습니다. 사본이 [작업이 쓰는 줄](#scheduled-jobs)로 일치합니다 |
| `08-webpack`, `34-hmr-esm` | builds | 없음: 실제 앱이 listen 직후 종료하므로(ES 모듈의 `module.hot`) 비교할 대상이 없음 |

M24의 `976d5ea`에서 **18개가 위치가 표시된 진단으로 멈춥니다**(`unsupported`). 설치나 빌드가 잘못된 앱은 없습니다. 이 중 17개는 패키지의 런타임(Postgres가 아닌 데이터베이스를 쓰는 TypeORM, Mongoose, Sequelize, GraphQL, microservices, Bull, drizzle, `@nestjs/storage` 등)이, `09-babel-example`은 Babel 빌드가 필요합니다. 진단 코드를 그것에 걸린 앱 수로 보면 `NU0005` 12, `NU0010` 11, `NU0004` 7, `NU0007` 6, `NU0001` 5, `NU0008` 3, `NU0006` 2, `NU0000` 1, `NU0003` 1입니다. 마지막 전체 실행(M16 전)에서는 31개가 멈췄습니다. 그중 28개는 패키지의 런타임(TypeORM, Mongoose, Sequelize, GraphQL, microservices, websockets, Fastify, Swagger, `@nestjs/jwt`, Bull, `@nestjs/schedule`, multer 등)이 필요했고, 3개는 더 큰 코어 기능이 필요했습니다. Babel 빌드(`09-babel-example`), server-sent events(`28-sse`, 0.16.0(M20)부터 빌드됨), 그리고 독립 실행 애플리케이션 컨텍스트(`18-context`, 0.16.0(M19)부터 일치)입니다. 진단 코드를 그것에 걸린 앱 수로 보면 `NU0005` 16, `NU0004` 13, `NU0006` 11, `NU0001` 10, `NU0007` 8, `NU0003` 4, `NU0000` 3, `NU0008` 3이며, 앱별로는 [corpus/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/README.md#what-blocks-the-31-unsupported-apps)에 있습니다.

| 상태 | 의미 |
| --- | --- |
| `unsupported` | 빌드가 위치가 표시된 `NUxxxx` 진단으로 멈춤. 아직 없는 기능에 대한 올바른 실패 방식 |
| `build_error` | 빌드가 다른 방식으로 실패함. 버그 |
| `builds` | 빌드는 성공했지만 케이스 파일이 없어 비교하지 않음 |
| `mismatch` | 빌드되지만 실제 Nest와 다른 케이스가 있음 |
| `matches` | 빌드되고 모든 케이스가 실제 Nest와 일치함 |

## 실제 앱 코퍼스 {#the-real-app-corpus}

샘플은 기능 하나씩을 보여 주는 작은 앱입니다. 실제 앱 코퍼스([`corpus/real/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md), 0.3.0부터)는 사람들이 실제로 운영하는 제품과 서비스, 즉 GitHub의 **실제 NestJS 애플리케이션 42개**로 nest-ultrafast를 측정해, 어떤 패키지와 코어 기능이 가장 많은 실제 앱을 막는지 찾습니다. 각 앱은 `corpus/real/apps.toml`에 커밋으로 고정되며 라이선스(MIT 18, AGPL-3.0 14, Apache-2.0 7, GPL-3.0 1, NOASSERTION 2), Nest 메이저 버전, 쓰는 패키지가 함께 기록되고, 저장소 밖의 캐시로 받아 옵니다(M15부터 `~/.cache/nest-ultrafast/corpus-real`. `NEST_ULTRAFAST_REAL_CACHE`나 `run.mjs --cache <dir>`로 옮길 수 있고, 타입이나 앱이 import하는 패키지를 담은 `node_modules` 아래의 캐시는 가드가 거부합니다. M15 전에는 저장소 안의 `corpus/.cache/real`이었습니다). 그 소스는 이 저장소에 커밋하지 않습니다. **Nest 12 앱 20개**는 그대로 측정합니다. **Nest 11 앱 22개**는 `@nestjs/*` 버전만 Nest 12로 올리고(소스와 tsconfig는 그대로) `upgraded`로 표시합니다.

```bash
node corpus/real/run.mjs              # every app (about an hour cold, 4.6 min with cached installs; ~47 GB of disk)
node corpus/real/run.mjs --app kan    # one app; the other results are kept
node corpus/real/analyze.mjs --write  # the blocker tables of corpus/real/README.md, from results.json
node --test corpus/real/test.mjs      # the harness's own tests, no network (also in CI)
```

러너는 앱마다 고정 커밋을 받아 오고, Nest 11 버전 올림을 적용하고, 앱의 패키지 매니저로 라이프사이클 스크립트 없이 설치한 뒤, 앱을 그대로 둔 채 [`nest-ultrafast check --json`](./diagnostics#machine-readable-output)을 실행합니다. 그대로 끼워 넣었을 때의 수치입니다. 그 검사가 TypeScript 오류에서 멈추면, `nest build`가 쓰는 tsconfig로 앱 자체의 `tsc --noEmit`도 실행해, 타입 검사를 통과하지 않는 앱과 자기 TypeScript로는 통과하지만 nest-ultrafast의 것으로는 통과하지 않는 앱을 구별합니다. 검사가 통과하면 엔진·네이티브 모드로 빌드합니다. (컴파일러 옵션을 고치던 이전의 두 번째 패스 ts6-config는 없앴습니다. 이제 프론트엔드가 TypeScript 5용 tsconfig를 직접 TypeScript 5의 규칙으로 읽기 때문입니다.) 모든 결과는 `corpus/real/results.json`에 기록됩니다. 모든 진단을 담되, 앱마다 처음 200개를 넘는 TypeScript 자체 오류는 TS 코드별 개수로만 남깁니다(전체 목록은 캐시에 있음). `795de70`(M23. [아래](#m23-fastify))에서 2026-12-27에 Node.js 26.15.0으로 다시 측정했습니다. 그 전의 측정 중 `82e1cab`(M19. [아래](#m19-standalone-application-contexts))도 Node.js 26.15.0과 같은 설치로 쟀습니다. 그 전에는 `31fb6a2`(로드 시점 검사를 기본 거부로 바꿈, 0.15.0으로 배포)에서 2026-12-23에 macOS arm64(Apple M5, 32 GB, Node.js 26.13.0)로 다시 측정했고, 그 전 측정들의 설치 그대로 8분 걸렸습니다([아래](#default-deny)). `193ec39`(바이너리가 실행하지 않는 내장 함수 호출, 태그된 템플릿, 애플리케이션의 데코레이터와 클래스 정의 거부, [아래](#decorators-and-class-definitions)), `cd47d1d`(static 필드 초기화식과 `static { }` 블록 거부, [아래](#static-fields-and-blocks))와 `22a6fca`(진입 파일이 아닌 파일의 최상위 코드 거부, [아래](#top-level-code))의 측정도 같았습니다. 그보다 전 측정인 `cd85c83`(dotenv 거부)은 Nest 12 버전 올림이 이제 `@nestjs/*` 12.7.x를 고르는 upgraded 앱 21개를 다시 설치해 11분 걸렸습니다([아래](#dotenv-outside-configmodule)).

**현재 상태: 전과 같이 42개 중 0개 빌드.** 측정한 40개는 모두 `check`에서 프론트엔드의 위치가 표시된 진단으로 멈춥니다. 연결 검사나 lowering까지 간 앱은 없으므로, 빌드하거나 실제 Nest와 비교한 앱도 없습니다. 그중 24개는 모듈까지 읽힙니다. 2개는 설치할 수 없습니다(`install_error`): 전과 같이 저장소만으로는 설치할 수 없는 1개와, `@nestjs/*` 12.7.x부터 ghostfolio입니다([아래](#dotenv-outside-configmodule)).

### 기본 거부 로드 시점 검사 {#default-deny}

0.15.0으로 배포: 파일이 로드되거나 클래스가 정의될 때 실행되는 것의 검사가 최선의 노력(best-effort) 기본 거부(default-deny)입니다. 그런 코드는 모든 부분이 효과가 없는 형태의 명시적 목록에 있을 때만 통과하도록 되어 있고, 호출이나 데코레이터가 닿는 함수는 TypeScript의 심볼로 찾습니다(알려진 한계: [호환성](./compatibility#behavior-that-is-not-reproduced)). 후보의 두 번째 검증이 복합·논리 대입, 구조 분해한 내장 함수, 콜백의 매개변수, 별칭으로 닿는 데코레이터가 이전의 효과 목록을 빠져나가는 것을 찾았기 때문입니다. `193ec39`에서 측정한 `results.json`(`014c2f1`에 커밋)에서 `31fb6a2`까지, Node.js 26.13.0, 8분, 모든 앱의 설치가 같음([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 앱 42개의 진단이 **11,444**개에서 **11,478**개가 됐고, 모듈까지 가는 앱은 여전히 21개, 여전히 42개 중 0개가 빌드됩니다(후보의 세 번째 검증이 찾은, 문법이 순수하다고 보던 일곱 형태를 막은 `51807df`, 결과가 꾸미는 대상을 대신하는 애플리케이션의 데코레이터와 읽지 않는 값의 바인딩 패턴 기본값을 거부하는 `61d7f90`, 애플리케이션의 값에 담은 `applyDecorators`를 따라가고 `null`을 돌려주는 데코레이터를 통과시키는 `af8ffbf`에서 Node.js 26.15.0으로 다시 측정: 매번 모든 진단이 같고 11,478개). +34개는 앱 3개의 새 거부이며 각각 소스와 대조했습니다: 라우트 31개에 붙은 nest-admin의 `@ApiResult()`(마지막 데코레이터가 `queueMicrotask()`에서 Swagger 메타데이터를 쌓는 `applyDecorators()`), `concurrency` 인자가 잘못된 환경 변수 값을 기록하는 invoicerr의 `@Processor()` 두 개, `JwtModule.register({ secret: ensureJwtSecret() })`가 파일을 쓰는 uhq-panel-os의 `@Module()` 하나입니다. 다른 진단은 모두 같습니다. 샘플 39개: 여전히 12개가 `check`를 통과하고, 샘플과 difftest 앱에 대한 프론트엔드의 출력은 전과 바이트 단위로 같습니다.

### 내장 함수 호출, 데코레이터, 클래스 정의 {#decorators-and-class-definitions}

0.15.0으로 배포: 파일이 로드되거나 클래스가 정의될 때 실행되지만 바이너리가 실행하지 않는 것이 더 많은 형태에서 위치가 표시된 [`NU0004`](./diagnostics#nu0004)입니다. 자신이 만들지 않은 값을 바꾸는 내장 함수 호출(`list.push(4)`, `Object.assign(defaults, ...)`), 애플리케이션 함수의 태그된 템플릿, 효과가 있는 애플리케이션의 데코레이터, `extends` 식, 계산된 이름, `enum` 멤버, 그리고 클래스의 static 부분 안의 클래스 식입니다. 객체 리터럴의 메서드는 더 이상 실행된 것으로 보지 않습니다. `cd47d1d`에서 측정한 `results.json`(`b615ed5`에 커밋)에서 `193ec39`까지, Node.js 26.13.0, 8분, 모든 앱의 설치가 같음([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 앱 42개의 진단이 **11,340**개에서 **11,444**개가 됐고, 모듈까지 가는 앱은 여전히 21개, 여전히 42개 중 0개가 빌드됩니다. +104개는 앱 3개의 새 거부입니다: 도구 메서드 81개를 결과를 파싱하는 메서드로 바꾸는 kan의 `@McpResponse()`(`assigns descriptor.value`), 클래스 22개에 붙은 scrape-dojo의 레지스트리 데코레이터 `@Action()`, 그리고 `map()`이 애플리케이션 함수를 부르는 siftgate의 값 하나입니다. 다른 진단은 모두 같습니다. 샘플 39개: 여전히 12개가 `check`를 통과하고, 샘플과 difftest 앱에 대한 프론트엔드의 출력은 전과 바이트 단위로 같습니다.

### static 필드와 `static { }` 블록 {#static-fields-and-blocks}

0.15.0으로 배포: 바이너리가 실행하지 않는, 효과가 있는 static 필드 초기화식이나 `static { }` 블록(Node는 클래스가 정의될 때 실행합니다)은 알리지 않고 건너뛰지 않고 위치가 표시된 [`NU0004`](./diagnostics#nu0004)입니다. `22a6fca`에서 측정한 `results.json`(`2faf50e`에 커밋)에서 `cd47d1d`까지, Node.js 26.13.0, 7분, 모든 앱의 설치가 같음([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 앱 42개의 진단이 **11,339**개에서 **11,340**개가 됐고, 모듈까지 가는 앱은 여전히 21개, 여전히 42개 중 0개가 빌드됩니다. 새 거부는 uhq-panel-os에서 emitter에 `setMaxListeners(0)`를 호출하는 `RingBufferLogger`의 static 블록 하나이고, 다른 진단은 모두 같습니다. 샘플 39개: 여전히 12개가 `check`를 통과하고, 샘플과 difftest 앱에 대한 프론트엔드의 출력은 전과 바이트 단위로 같습니다.

### 진입 파일이 아닌 파일의 최상위 코드 {#top-level-code}

0.15.0으로 배포: 바이너리가 실행하지 않는, 진입 파일이 아닌 파일의 최상위 코드는 알리지 않고 건너뛰지 않고 위치가 표시된 [`NU0004`](./diagnostics#nu0004)입니다. `cd85c83`에서 측정한 `results.json`(`93734bf`에 커밋)에서 `22a6fca`까지, Node.js 26.13.0, 7분, 모든 앱의 설치가 같음([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 앱 42개의 진단이 **11,233**개에서 **11,339**개가 됐고, 모듈까지 가는 앱은 여전히 21개, 여전히 42개 중 0개가 빌드됩니다. +88개가 새 거부이며 앱 14개에 있습니다: 문장 87개(`dayjs.extend()` 23개, handlebars `registerHelper()` 17개, Mongoose `Schema.index()`/`add()` 13개, `for...of`/`if`/`try` 블록, 트레이싱 등 설정 호출, 그리고 두 앱의 생성된 `prisma-client` 코드 안 대입 6개)와 애플리케이션의 `getEnv()`로 계산되는 읽지 않는 값 1개입니다. 가장 많이 늘어난 앱은 swetrix(12 → 40)와 scrape-dojo(209 → 225)입니다. 거부된 메서드가 이름을 부르는 읽지 않는 값은 그 메서드가 컴파일될 때까지 보고하지 않으므로, 거부된 메서드가 읽는 값을 "읽지 않는다"고 하는 메시지는 없습니다(이 규칙이 없던 첫 측정은 그런 값 143개를 셌습니다). +18개는 고친 오보에서 나옵니다: 모듈 수준 `const`의 `return { list }`가 "파라미터도 지역 변수도 아니다"로 거부됐는데, mdm-api에서는 그중 둘 뒤의 메서드가 이제 더 컴파일되어 정규식 리터럴 20개가 드러납니다. `module: preserve`를 이제 ES 모듈로 읽어 kan의 로드 순서는 파일 121개, goat-it-api는 255개를 담습니다(전에는 각각 1개. goat-it-api는 Mongoose 거부 6개가 늘고 kan은 그대로). 샘플 39개: 여전히 12개가 `check`를 통과하고, 나머지 27개는 전과 똑같이 보고합니다(그런 코드가 있는 샘플은 없음).

### `ConfigModule.forRoot()` 밖의 dotenv {#dotenv-outside-configmodule}

0.15.0으로 배포: `ConfigModule.forRoot()` 밖에서 읽는 env 파일은 위치가 표시된 [`NU0006`](./diagnostics#nu0006)입니다. `ffb3f35`에서 측정한 `results.json`(`5216f6b`에 커밋)에서 `cd85c83`까지, Node.js 26.13.0, 11분([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 앱 42개의 진단이 **11,237**개에서 **11,233**개가 됐고, 모듈까지 가는 앱은 여전히 21개, 여전히 42개 중 0개가 빌드됩니다. 설치는 같지 않았습니다. 그사이 `@nestjs/*` 12.7.x가 나와, 버전 올림이 그것을 고르는 upgraded 앱 21개를 다시 설치했고, 2개는 더 이상 설치되지 않습니다(ghostfolio는 npm의 peer 충돌과 npm 설정의 릴리스 날짜 제한, hoppscotch는 `@nestjs/jwt` 12.0.6에 대한 pnpm의 `minimumReleaseAge`). 그래서 두 앱의 진단 16개가 빠집니다. 나머지 진단은 코드, 위치, 메시지까지 모두 같습니다. 새 거부는 앱 7개에서 12개입니다: mdm-api 3개(설정 파일 세 개의 최상위 `dotenv.config()`), swetrix 2개와 invoicerr 2개(`import 'dotenv/config'`), bloom-backend 2개, ever-traduora 1개, uhq-panel-os 1개(`app.module.ts` 안), nestjs-boilerplate 1개(`main.ts`의 `import 'dotenv/config'`). drive-server-wip의 `main.ts`에 있는 `dotenv.config()`는 전에도 거부했으며 문구만 바뀌었습니다. 샘플 39개: 여전히 12개가 `check`를 통과합니다(dotenv를 쓰는 샘플은 없음).

### M23: Fastify 위의 Nest {#m23-fastify}

M23(0.18.0으로 배포)은 어댑터를 어떻게 만들든 `new FastifyAdapter()` 위의 애플리케이션을 알아보고 그 모듈을 읽습니다. `8168d03`에서 잰 `results.json`부터 `795de70`까지, Node.js 26.15.0([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 진단이 11,471개에서 **18,611개**가 되었고, 모듈까지 가는 앱은 24개(전에는 21개), 여전히 42개 중 0개가 빌드됩니다. 지원이 줄어든 것이 아닙니다. 전에는 이 앱들의 검사가 `main.ts`에서 멈췄습니다.

| 앱 | 전 | 후 | 바뀐 것 |
| --- | ---: | ---: | --- |
| bookorbit | 17 | 6,566 | Fastify 앱. 모듈을 처음으로 읽음 |
| report-daily | 5 | 576 | Fastify 앱. 모듈을 처음으로 읽음 |
| goat-it-api | 16 | 21 | Fastify 앱. 모듈을 처음으로 읽고, Express에서만 재현한 패키지를 지목함 |
| multiwa | 20 | 38 | Fastify 앱. 여전히 부트스트랩에서 멈추고, 거기서 Express에서만 재현한 패키지를 지목함 |
| hoppscotch | - | 7 | 다시 설치됨. 앱 자체의 `tsc`도 보고하는 TypeScript 오류 |
| shipkeep | 1,011 | 1,002 | |
| invoicerr | 39 | 38 | `NestFactory.create()`가 없다는 사실이 아닌 메시지가 사라짐 |

나머지 앱 35개의 진단 수는 전과 같습니다. 샘플 39개: `795de70` 기준 **19개가 `check` 통과**(전에는 17개). `10-fastify`와 `17-mvc-fastify`가 더해졌습니다.

### M22: 서버 사이드 뷰 {#m22-views}

M22(0.17.0으로 배포)는 `app.setBaseViewsDir()`, `app.setViewEngine('hbs')`, `@Render()`를 Handlebars의 닫힌 부분 집합과 함께 지원합니다. `949683e`에서 잰 `results.json`부터 `222cbb7`까지, Node.js 26.15.0, 같은 설치([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 진단이 11,473개에서 **11,471개**가 되었고, 모듈까지 가는 앱은 여전히 21개, 42개 중 0개가 빌드됩니다. 두 앱이 바뀌었습니다. idenplane과 ever-traduora의 `app.setBaseViewsDir()`가 통과하고, 둘의 `app.engine()`은 더 정확한 메시지로 계속 거부되며, idenplane의 `app.setViewEngine('hbs')`는 없는 hbs 패키지를 지목합니다(이 앱은 자신의 엔진을 등록합니다). 소스와 대조했습니다. 샘플 39개: `222cbb7` 기준 **17개가 `check` 통과**(전에는 16개). `15-mvc`가 더해졌습니다.

### M21: zod와 valibot의 Standard Schema {#m21-standard-schema}

M21(0.17.0으로 배포)은 Nest의 `StandardSchemaValidationPipe`와 `StandardSchemaSerializerInterceptor`를 zod 4와 valibot 1의 닫힌 부분 집합과 함께 지원합니다. `47e89fe`에서 잰 `results.json`부터 `949683e`까지, Node.js 26.15.0, 같은 설치, 8분 41초([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 앱 42개의 진단은 **11,473**개 그대로이고, 21개가 여전히 모듈까지 가며, 여전히 42개 중 0개가 빌드됩니다. 바뀐 앱은 하나입니다. nestjs-boilerplate의 `@SerializeOptions({ groups })` 11곳(`ClassSerializerInterceptor`를 위한 class-transformer 옵션)이 이제 데코레이터 대신 인수 위치에서 이유와 함께 보고됩니다(`` `@SerializeOptions()` takes `{ schema }` here (the options of class-transformer and `validateOptions` are not supported yet) ``). 소스와 대조해 확인했습니다. 샘플 39개: `949683e` 기준 **16개가 `check`를 통과**합니다(전에는 14개). `35-zod-validation`과 `36-valibot-serializer`가 더해졌습니다.

### M20: server-sent events {#m20-server-sent-events}

M20(0.16.0으로 배포)은 RxJS의 닫힌 하위 집합과 함께 쓰는 `@Sse()`, `forceCloseConnections: true`, `fs.readFileSync()`, 모듈 자신의 경로, `@types/node` 25와 26의 `node:path` 함수를 지원합니다. `82e1cab`에서 `47e89fe`까지 측정한 `results.json`(Node.js 26.15.0, 같은 설치, [corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results))에서 앱 42개의 진단은 **11,486**개에서 **11,473**개가 됐고, 모듈까지 가는 앱은 여전히 21개, 빌드되는 앱은 여전히 42개 중 0개입니다. 바뀐 앱은 12개이고 나머지 30개는 앱마다 코드, 위치, 메시지까지 같습니다. 이제 호출 30곳이 통과하고(`@types/node` 26의 `node:path` 호출 19곳, 그중 16곳이 idenplane, `readFileSync()` 11곳), `__dirname`은 7곳에서 통과하며, `fs` 함수 호출 72곳은 메시지에 이름이 붙고(`` `fs.existsSync()` is not supported yet ``), 그 뒤의 코드는 하위 집합이 재현하지 않는 것(`Handlebars.compile()`, comment-json, `new`로 만드는 패키지 클래스, 화살표 함수가 아닌 `filter()` 등)을 이제 보고합니다. 모두 소스와 대조했습니다. 코퍼스가 닿는 `@Sse` 위치 세 곳(canvhq, siftgate, scrape-dojo)은 데코레이터가 아니라 핸들러에서 거부됩니다. 서비스의 Observable이나 변수에 담은 Observable을 반환하는데, 범위 보고서가 예상한 대로 하위 집합에 들지 않습니다. 샘플 39개: **`47e89fe` 기준 14개가 `check`를 통과**합니다(전에는 13개). `28-sse`가 더해졌습니다.

### M19: 독립 실행형 애플리케이션 컨텍스트 {#m19-standalone-application-contexts}

M19(0.16.0으로 배포)는 `NestFactory.createApplicationContext()`를 지원합니다. `af8ffbf`에서 측정한 `results.json`에서 `82e1cab`까지, Node.js 26.15.0, 같은 설치로([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 앱 42개의 진단이 **11,478**개에서 **11,486**개가 되었고, 여전히 21개가 모듈에 닿으며, 여전히 42개 중 0개가 빌드됩니다. 바뀐 앱은 하나이고, 나머지 41개는 앱마다 코드, 위치, 메시지가 같습니다. shipkeep은 1,003개에서 1,011개가 되었습니다. `main.ts`에 있는 운영자 CLI 분기의 `createApplicationContext()`를 더는 거부하지 않고, 그것이 가리던 코드가 이제 부분 집합이 재현하지 않는 형태 9개를 보고합니다(두 번째 `NestFactory.create()`, `Symbol` 토큰의 `app.get()`, `.catch()` 두 개, 다른 모양의 `new Promise()`, `HttpException`이 아닌 클래스의 throw 두 개, 호출 두 개). 각각 소스와 대조했습니다. 범위 보고서가 찾은 대로, `createApplicationContext()`를 부르는 다른 파일은 코퍼스가 측정하는 진입점 밖의 스크립트, 워커, 마이그레이션입니다. 샘플 39개: `82e1cab` 기준 **13개가 `check` 통과**(전에는 12개). `18-context`가 더해졌습니다.

### M17b: 실행 중에 만드는 작업과 Node의 타이머 {#m17b-run-time-jobs-and-timers}

M17b(0.14.0으로 배포)는 `@nestjs/schedule`의 실행 중에 만드는 작업과 Node의 타이머 전역을 지원합니다. `3f9733b`에서 측정한 `results.json`(`40bf871`에 커밋)에서 `ffb3f35`까지, 설치된 버전이 같은 깨끗한 트리에서, Node.js 26.13.0, 캐시 상태로 4.7분([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 앱 42개의 진단이 **11,282**개에서 **11,237**개가 됐고, 모듈까지 가는 앱은 여전히 21개, 빌드되는 앱은 여전히 42개 중 0개입니다. 바뀐 앱은 열한 개이고, 나머지 31개는 앱마다 같습니다.

| 앱 | 전 | 후 | 바뀐 것 |
| --- | ---: | ---: | --- |
| siftgate | 2,135 | 2,122 | 타이머 위치 43곳이 사라짐. 그 뒤에서 30곳이 드러남(다른 호출 17곳, `void p` 9곳, await하지 않는 promise 4곳) |
| uhq-panel-os | 545 | 534 | 타이머 위치 13곳, `cron` 가져오기, await하지 않는 `job.stop()`, `const`를 거쳐 읽는 `@Cron()`이 사라짐. `void p`와 Prisma 5.22.0 거부가 드러남 |
| scrape-dojo | 217 | 209 | 타이머 위치 8곳이 사라짐 |
| idenplane | 1,863 | 1,860 | 타이머 위치 10곳이 사라지고, `setImmediate()` 2곳은 이제 정확히 거부. await하지 않는 promise 4곳과 `void p` 3곳이 드러남 |
| bookorbit | 19 | 17 | `cron` 가져오기 2곳(cron 4.4.2)이 사라짐 |
| shipkeep | 999 | 997 | 타이머 위치 4곳이 사라지고, 다른 거부 2곳이 드러남 |
| ever-traduora | 609 | 607 | 타이머 위치 2곳이 사라지고, 2곳은 이제 그 `void`에서 거부 |
| mdm-api | 183 | 182 | `main.ts`의 타이머 위치 3곳이 사라지고, 정적 `Logger` 메서드 2곳이 드러남 |
| orderrestro, drive-server-wip, dx-desk | 1,701, 1,222, 128 | 1,700, 1,221, 127 | 타이머 위치 2, 3, 2곳이 사라지고, 다른 거부 1, 2, 1곳이 드러남 |

pwa-rss-reader는 14개 그대로입니다. 그 `addInterval()`은 이제 지원되고, 진단은 콜백 안의 `void this.refresh()`, 결과를 기다리지 않는 promise로 옮겨 갑니다. bloom-backend는 348개 그대로입니다. 타이머 위치 하나가 사라지고 await하지 않는 promise 하나가 드러났으며, 환경 변수에서 읽는 `@Cron()` 시간대 5곳은 이 앱이 `@nestjs/config`를 가져오므로 이제 정확한 `@nestjs/config` 메시지로 거부합니다. 범위 보고서의 타이머 전역 위치 98곳은 모두 사라지거나 정확히 거부됩니다. `@types/node` 26을 쓰는 앱 넷(idenplane, ever-traduora, mdm-api, bloom-backend)은 `@types/node` 25와 26이 선언하는 곳에서 타이머 전역을 찾는 `ffb3f35` 뒤에야 줄었습니다. 샘플은 범위 보고서의 예측대로 39개 중 12개 그대로입니다.

### M18: 12.0.0부터의 Nest core {#m18-nest-core-from-12-0-0}

M18(0.13.0으로 배포)은 Nest 코어를 12.5.0 대신 12.0.0부터 받아들입니다. `8edcd0e`에서 측정한 `results.json`(`21d7d53`에 커밋)에서 `3f9733b`까지, 설치된 버전이 같은 깨끗한 트리에서(모든 앱의 `versions`와 캐시 상태가 같음), Node.js 26.13.0, 캐시 상태로 4.1분([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 앱 42개의 진단이 **11,285**개에서 **11,282**개가 됐고, 모듈까지 가는 앱은 여전히 21개, 빌드되는 앱은 여전히 42개 중 0개입니다. 바뀐 앱은 넷이고, 나머지 38개는 앱마다 같습니다.

| 앱 | 설치된 `@nestjs/core` | 전 | 후 | 바뀐 것 |
| --- | --- | ---: | ---: | --- |
| shipkeep | 12.3.1 | 1,000 | 999 | 버전 거부가 사라짐 |
| canvhq | 12.4.0 | 85 | 84 | 버전 거부가 사라짐 |
| currencyinfo | 12.0.1 | 70 | 69 | 버전 거부가 사라짐. 부트스트랩이 Express의 파서를 쓰는 곳에서 lockfile의 body-parser 2.3.0이 이제 거부됨 |
| report-daily | 12.3.2 | 5 | 5 | 버전 거부가 Fastify 어댑터의 거부로 바뀜 |

범위 보고서가 예측한 바로 그 네 버전 거부입니다(12.3.0의 twenty는 검사 전에 TypeScript 오류에서 멈춤). orderrestro(Nest 12.6.3)는 express 5.2.1 거부 대신 `express runs qs 6.16.1, which nest-ultrafast does not reproduce: it supports qs >=6.17.2 <7.0.0`을 보여 줍니다. M18이 빌드로 풀어 준 앱은 없습니다. 그 가치는 12.0~12.4의 애플리케이션, 곧 코퍼스 42개 중 다섯 앱에 있습니다.

### M17: schedule과 throttler {#m17-schedule-and-throttler}

M17(0.12.0)은 `@nestjs/schedule`과 `@nestjs/throttler`를 지원했습니다. `a68bfa5`에서 측정한 `results.json`(`56d7118`에 커밋)에서 `8edcd0e`까지, 설치된 버전이 같은 깨끗한 트리에서 코드와 메시지와 위치로 센 수입니다([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)).

| 앱 | 전 | 후 | schedule과 throttler 위치 |
| --- | ---: | ---: | --- |
| orderrestro | 1,756 | 1,701 | 55 → 0 |
| idenplane | 1,902 | 1,863 | 41 → 1 |
| canvhq | 94 | 85 | 10 → 1 |
| bloom-backend | 355 | 348 | 12 → 5 |
| uhq-panel-os | 552 | 545 | 10 → 2 |
| currencyinfo | 72 | 70 | 2 → 0 |
| pwa-rss-reader | 16 | 14 | 3 → 1 |
| wikidocs | 109 | 107 | 2 → 0 |
| ever-traduora | 609 | 609 | 17 → 15 |
| bookorbit | 17 | 19 | 0 → 2 |
| swetrix | 9 | 10 | 0 → 1 |
| **앱 42개** | **11,405** | **11,285** | **155 → 31** |

- **사라진 것.** 패키지를 지목하는 위치(출처, 또는 그 데코레이터·모듈·클래스를 지목하는 메시지) 155곳 중 150곳. 그중 12곳은 같은 줄에서 정확한 메시지로 다시 보고되므로 138곳이 해소됐고, 범위 보고서의 추정은 약 140이었습니다.
- **남은 것과 새것.** 정확한 거부 26곳: ever-traduora가 `getNumberOrDefault(...)`로 환경에서 읽는 `@Throttle()` 값 10개와 `@InjectThrottlerStorage()` 3개, 변수에서 온 bloom-backend의 `timeZone` 5개, bookorbit(2)과 uhq-panel-os(1. 표현식도 변수에서 읽음)의 `cron` 가져오기, pwa-rss-reader의 `addInterval()`, canvhq의 `skipIf`, idenplane의 `@Throttle()` 안 함수 값, 파일 최상위에 있는 swetrix의 `ScheduleModule.forRoot()`. ghostfolio의 2개는 throttler 6.8.0의 타입에 맞지 않는 자체 가드 하위 클래스의 TypeScript 오류이고, scrape-dojo의 1개는 cron-parser의 것입니다.
- **모듈까지 가는 앱은 여전히 21개, 42개 중 0개가 빌드됩니다.** 모듈까지 가는 앱 중 가장 작은 것은 이제 pwa-rss-reader(14), currencyinfo(70), canvhq(85)입니다. 앱마다 nest-ultrafast가 재현하지 않는 패키지를 중앙값 17개 가져오며, 가장 많은 앱을 막는 공식 패키지는 이제 `@nestjs/websockets`(13), `@nestjs/terminus`(11), `@nestjs/bullmq`(10)입니다.

### M16: e-invoice-eu {#m16-e-invoice-eu}

M16(0.10.0)은 e-invoice-eu의 Nest 계층을 만들었습니다. 하한, Nest의 ExceptionsZone, 빌드할 때 계산하는 Swagger 설정, multer, 그 설정·로거·요청 형태이며, 라이브러리 코드는 이제 진단에 그 이름이 나옵니다. `920252b`에서 측정한 `results.json`(`4582fe2`에 커밋)에서 `a68bfa5`까지, 설치된 버전이 같은 깨끗한 트리에서 코드와 메시지와 위치로 센 수입니다([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#m16-e-invoice-eus-nest-layer-before--after)).

- **40개 앱(twenty 제외): 진단 11,300개 → 11,205개. 여전히 21개가 모듈까지 읽히며** 같은 21개이고, 처음 멈추는 곳이 바뀐 앱은 없습니다. 부트스트랩 단계 진단은 296개에서 262개로 줄었습니다(`NU0006` 146 → 114).
- **e-invoice-eu: 32 → 12, 모두 그 라이브러리의 위치가 표시된 거부**이며 Nest 계층에도 `main.ts`에도 남은 것이 없습니다. `@e-invoice-eu/core` 8개(그 클래스의 `new` 셋, 포맷 서비스 호출 셋, 스키마 상수 둘), ajv 2개(`instanceof ValidationError`), valibot 1개(`validate` 안), js-yaml 1개입니다.
- **사라진 것.** 307곳이며 그중 47곳은 같은 줄에서 다시 보고되므로 260곳이 풀렸습니다. 하한 4, Swagger 설정과 `array[index]` 읽기 90(앱 6개에서 설정이 완전히 풀림: bloom-backend, drive-server-wip, e-invoice-eu, openclockwork, orderrestro, pwa-rss-reader. 추정은 11개), 앱 7개의 multer 33, e-invoice-eu의 Nest 형태 127(코퍼스 전체에서 요청 읽기 133곳이 사라짐), 더 멀리 컴파일되는 본문 6입니다.
- **옮겨지지 않고 다시 분류된 것.** 782곳의 코드가 바뀌었습니다. 라이브러리가 선언한 것을 부르는 `NU0004`는 이제 패키지 이름을 밝히는 `NU0010`입니다(앱 24개의 패키지 73개: sequelize 331, @shipkeep/domain 78, nestjs-pino 59, uuid 38 등).
- **새로 드러난 것.** 212곳이며 대부분 이제 더 멀리 컴파일되는 코드 뒤에 있습니다. `` `x` can only be used for calling its methods as a statement `` 87곳(애플리케이션 메서드에 넘긴 응답), 요청 속성 읽기 23곳, 리터럴이 아닌 `DocumentBuilder` 인자 8곳, multer `fileFilter` 7곳과 `storage` 6곳입니다.
- **Swagger가 남은 앱 15개**(진단 27개, 전에는 21개 앱에 60개)는 일부러 거부하는 형태입니다. canvhq는 문서를 nestjs-zod의 `cleanupOpenApiDoc()`에 넘기고, ever-traduora와 wikidocs의 `DocumentBuilder` 인자는 리터럴이 아니며, siftgate의 `operationIdFactory`는 함수이고, idenplane은 헬퍼가 돌려주는 문서를 제공합니다.
- **다음 블로커**: "this call is not supported yet" 앱 24개에 1,564개, 라이브러리 거부 24개에 804개, 패키지 데코레이터(`NU0001`) 17개에 837개, 7.10.1이 아닌 Prisma 클라이언트 957개, 그리고 M17의 `@nestjs/schedule`(앱 24개)과 `@nestjs/throttler`(18개).

### M15: 부트스트랩 {#m15-the-bootstrap}

M15(0.9.0)는 부트스트랩을 애플리케이션 코드로 읽고, 이어서 Express의 설정과 파서, 애플리케이션 자체의 로거, 그 미들웨어를 다뤘습니다. `969caaf`의 `results.json`(캐시를 저장소 밖으로 옮긴 뒤)에서 `920252b`까지, 설치된 버전은 같고, 코드와 메시지와 위치로 센 수입니다. "부트스트랩 단계" 진단은 `NU0006`이거나 `main.ts` 안의 모든 진단입니다.

| 앱 | 처음 멈추는 곳 | 진단 | 부트스트랩 단계 |
| --- | --- | ---: | ---: |
| bloom-backend | `main.ts` → 모듈 | 14 → 359 | 8 → 6 |
| currencyinfo | `main.ts` → 모듈 | 11 → 72 | 11 → 8 |
| drive-server-wip | `main.ts` → 모듈 | 18 → 1,227 | 15 → 12 |
| dx-desk | `main.ts` → 모듈 | 3 → 128 | 3 → 2 |
| ever-traduora | `main.ts` → 모듈 | 7 → 612 | 5 → 13 |
| idenplane | `main.ts` → 모듈 | 53 → 1,914 | 51 → 32 |
| kan | `main.ts` → 모듈 | 11 → 210 | 11 → 5 |
| mdm-api | `main.ts` → 모듈 | 9 → 183 | 3 → 6 |
| orderrestro | `main.ts` → 모듈 | 14 → 1,763 | 12 → 8 |
| shipkeep | `main.ts` → 모듈 | 5 → 999 | 2 → 24 |
| siftgate | `main.ts` → 모듈 | 27 → 2,147 | 27 → 21 |
| swetrix | `main.ts` → 모듈 | 9 → 11 | 8 → 6 |
| uhq-panel-os | `main.ts` → 모듈 | 34 → 554 | 33 → 31 |
| wikidocs | `main.ts` → 모듈 | 9 → 114 | 7 → 16 |
| 전에도 모듈까지 읽히던 7개 | 모듈 | 766 → 770 | 53 → 50 |
| 아직 `main.ts`에 있는 7개 | `main.ts` | 81 → 97 | 69 → 52 |
| `NU0000`의 12개(twenty 제외) | `NU0000` | 140 → 140 | 4 → 4 |
| **앱 40개(twenty 제외)** | 모듈 **7 → 21** | **1,211 → 11,300** | **322 → 296** |

- **사라진 것.** 부트스트랩 단계 위치 290곳. 그중 109곳은 같은 줄에서 정확한 메시지로 다시 보고되므로, 범위 보고서의 추정 약 185~195곳 대비 181곳이 풀렸습니다. 코드로서의 부트스트랩 138곳(추정 약 110~120곳: 일반 메시지 하나가 대부분의 문장을 덮고 있었음), Express 계층 22곳(약 40곳: 계산한 정적 경로, qs의 `'extended'`, 오래된 qs와 express 버전은 계속 거부), 애플리케이션의 로거 1곳(12곳: 7곳은 Nest의 인젝터가 순서를 정하는 형태의 정확한 거부로 돌아옴), 미들웨어 20곳(22곳)입니다.
- **새로 드러난 것.** 264곳이고, 그중 153곳은 예전 리더가 닿지 못하던 코드에 있습니다. 새로 모듈까지 읽히는 앱 14개의 모듈 진단 10,103개가 처음으로 세어집니다. twenty는 `NU0000` 70,717개를 그대로 가집니다(포함하면 82,017개).
- **"모듈까지 읽힌다"를 세는 방법**이 M15에서 바뀌었습니다(이번 실행에서 받아들인 결정). 부트스트랩과 그것이 부르는 모든 함수를 애플리케이션 코드로 컴파일하므로, 헬퍼 파일의 `NU0004`는 더 이상 모듈을 읽었다는 증거가 아닙니다. 그래서 `analyze.mjs`는 `NU0006`이 있는 파일 밖에서 모듈 리더만 보고하는 코드(`NU0001`, `NU0002`, `NU0003`, `NU0005`, `NU0007`)만 셉니다. 예전 규칙이라면 25개였고(슬라이스 각자의 재집계는 그 규칙으로 26개라고 했음), 이전 쪽은 두 규칙 모두 7개입니다.
- **아직 `main.ts`에 있는 앱(7개).** 다른 HTTP 어댑터(Fastify의 bookorbit, multiwa, report-daily, `@nestjs/platform-node`의 lemuria, nest-admin), 또는 빌드가 아는 모듈로 `NestFactory.create()`를 부르지 않는 부트스트랩(invoicerr, goat-it-api)입니다.
- **부트스트랩의 다음 벽**, 앱 수 기준: Swagger 설정 앱 22개에 61개(모듈까지 읽히는 21개 중 18개, [M16](./roadmap#m16)), `main.ts`의 버전 하한 앱 17개에 23개, 그 밖의 부트스트랩 코드(Node I/O, 타이머, 패키지 호출) 앱 24개에 127개, 로거 형태 앱 11개에 15개, `process.on()`/`process.exit()` 앱 10개에 17개, 부트스트랩의 프로바이더 호출 앱 7개에 14개, 예외 필터와 버전 관리 앱 8개에 9개, 다른 어댑터·뷰·WebSocket 앱 7개에 17개, 오류를 읽는 핸들러 앱 6개에 7개, 미들웨어 패키지 앱 3개에 6개. 새 앱들의 모듈에서는 "this call is not supported yet"이 앞자리이고(앱 14개에 2,122개), 다음은 패키지 데코레이터(`NU0001`, 813개), 패키지가 만든 객체의 메서드(`NU0007`, 614개), orderrestro의 Prisma 6.19.3 거부 612개입니다.
- **패키지별 지원과 interop, 다시 추정.** 앱 14개의 차단 요인을 더 알게 되어, 알려진 차단 요인을 막는 앱 수 순서로 모두 고치면 200번째 수정까지 0개, 300번째까지 1개 앱이 0이 됩니다. 애플리케이션 코드가 어떤 npm 패키지든 부를 수 있다면 20번째 수정 뒤 1개, 75번째 뒤 3개, 100번째 뒤 4개, 150번째 뒤 5개입니다.

### M14: Prisma 뒤의 앱 7개 {#m14-the-7-apps}

M14는 Prisma 자체의 쿼리 컴파일러로 Prisma 7.10.1을 지원했고, Prisma 6.x와 5.x는 버전으로 거부합니다. `4119e9d`의 `results.json`(M13의 측정, 0.7.0과 같은 파일)에서 `57473f4`까지, 코드와 메시지와 위치로 센 앱 7개의 진단 수입니다.

| 앱 | 전 | 후 |
| --- | ---: | ---: |
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 20 | 20 |
| veganify-api | 64 | 64 |
| nestjs-boilerplate | 69 | 69 |
| canvhq | 149 | 82 |
| scrape-dojo | 226 | 226 |
| openclockwork | 279 | 272 |
| **합계** | **836** | **762** |

- **사라진 것.** canvhq(Prisma 7.10.1): 88곳, 모두 Prisma입니다(`this.prisma`와 `tx`의 모델 호출 74, `$transaction` 콜백 10, 태그를 쓴 `$queryRaw` 템플릿 3, `extends PrismaClient`). 그중 4곳은 같은 표현식이 같은 줄에서 정확한 메시지로 다시 보고된 것이므로(`Promise.all([...])` 안의 쿼리, async가 아닌 메서드가 반환하는 쿼리), 범위 보고서의 추정 67곳 대비 84곳이 풀렸습니다. openclockwork(Prisma 6.19.3): 177곳이 사라지고 170곳이 생겼으며, 그중 96곳은 같은 줄에서 정확한 버전 거부가 되었습니다. 실행되는 것은 없습니다.
- **새로 드러난 것.** canvhq: 21곳(24%, 추정 22~27% 안). 그중 14곳은 코어(`new` 없는 `throw` 5, `in`, `**`, 계산된 키, 메서드가 다시 대입하는 변수를 `$transaction` 콜백이 읽는 것, ...), 3곳은 Prisma 클라이언트를 값으로 쓰는 것입니다. 그래서 canvhq의 순감소는 −67, 전체는 −74입니다. 0에 이르는 앱은 없습니다.
- **다음 벽.** 진단마다 무엇에 관한 것인지로 나누면(M13의 휴리스틱을 다시 쓴 것. `4119e9d` 파일에서 M13의 Prisma, `main.ts`, 정규식, 함수 값 행을 정확히, 나머지는 14 이내로 재현) 코어 언어·Nest·앱 코드 265, Prisma 191(openclockwork의 Prisma 6.19.3 183, canvhq 8), 다른 패키지 83, TypeORM 잔여 46, `main.ts` 46, 정규식 34, Node I/O 34, 다른 내장 기능과 비동기 형태 26, 앱 메서드에 넘기는 함수 값 24, 타이머 8, `Intl`(거부) 5입니다. "This call is not supported yet"는 762개 중 138개(18%)입니다.
- **나머지 앱 34개.** 633 → 640: 파일 최상위의 `@prisma/client` 값 3개가 이제 정확히 거부되고, TypeScript 오류 4개(`NU0000`, dyrectorio, tooljet, hoppscotch)는 캐시가 있던 위치에서 왔습니다. `corpus/.cache/real`이 저장소 안에 있었고, TypeScript는 앱 옆의 타입 없는 패키지보다 상위 `node_modules`의 타입 있는 패키지를 고르며, M14 차등 테스트 앱이 저장소의 `node_modules`에 `prisma`, `@types/pg`, lodash의 타입을 더했기 때문입니다. M15가 캐시를 저장소 밖으로 옮기자 사라졌습니다.

### M13: TypeORM 뒤의 앱 7개 {#m13-the-7-apps}

M13은 TypeORM을 통한 Postgres를 지원했고, Prisma는 그때 만들지 않았습니다(소유자의 결정을 기다렸음, M14 참고). `74bf5e1`의 `results.json`(M12의 측정, 0.6.0과 같은 파일)에서 `4119e9d`까지, 코드와 메시지와 위치로 센 앱 7개의 진단 수입니다.

| 앱 | 전 | 후 |
| --- | ---: | ---: |
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 44 | 20 |
| veganify-api | 64 | 64 |
| nestjs-boilerplate | 68 | 69 |
| canvhq | 149 | 149 |
| scrape-dojo | 272 | 226 |
| openclockwork | 279 | 279 |
| **합계** | **905** | **836** |

- **사라진 것.** 범위 보고서가 찾은 TypeORM 위치 120곳(pwa-rss-reader 25, scrape-dojo 95)이고, 그 밖에는 없습니다. "this call is not supported yet" 95곳, 주입 17곳, 동적 모듈 8곳입니다. 그중 7곳은 같은 줄에서 같은 식이 정확한 메시지로 다시 보고된 것이라(`DataSource.getRepository()` 6곳), 추정 120곳에 대해 113곳이 풀렸습니다. scrape-dojo가 세어지는 것은 pg 하한이 그 앱이 설치하는 8.21.0으로 내려갔기 때문입니다.
- **새로 드러난 것.** 51곳(43%)이고, 그중 46곳은 정확히 거부하는 TypeORM 형태입니다. 모듈 옵션 26곳(scrape-dojo의 팩토리는 `DB_TYPE`에 따라 sql.js, MySQL, Postgres 옵션을 고르고, 재현하는 것은 postgres 드라이버뿐), 컬럼 `transformer` 12곳, `getRepository()` 6곳, 리터럴이 아닌 컬럼 기본값 2곳입니다. 나머지 5곳은 `uuidv4()`, `new Logger()`, 범위 밖에서 쓰는 잡은 오류입니다. 그래서 순감소는 −69이고, 범위 보고서는 약 −88에서 −94를 예상했습니다. 0에 닿는 앱은 없습니다.
- **다음 벽.** 진단마다 무엇에 관한 것인지로 나누면(휴리스틱: 귀속된 패키지, 메시지, 소스 줄) Prisma 285(canvhq 89, openclockwork 196, 당시 소유자 결정 대기), 코어 언어·Nest·앱 코드 238, 다른 패키지 97, TypeORM 잔여 51, `main.ts` 46, 정규식 34, Node I/O 30, 앱 메서드에 넘기는 함수 값 24, 다른 내장 기능과 비동기 형태 18, 타이머 10, `Intl`(거부) 3입니다. "This call is not supported yet"는 836개 중 305개(36%)이고, 그중 168개가 Prisma 호출입니다.
- **나머지 앱 34개.** 629 → 633: 파일 최상위의 TypeORM 값 4곳을 이제 정확히 거부합니다. 처음 멈추는 곳은 같습니다.

### M12: 표준 라이브러리 뒤의 앱 7개 {#m12-the-7-apps}

M12는 JavaScript 표준 라이브러리 호출과 Node의 내장 기능을 지원했습니다. `db01ad0`의 `results.json`(M11의 측정, 0.5.0과 같은 파일)에서 `74bf5e1`까지, 코드와 메시지와 위치로 센 앱 7개의 진단 수입니다.

| 앱 | 이전 | 이후 |
| --- | ---: | ---: |
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 44 | 44 |
| veganify-api | 67 | 64 |
| nestjs-boilerplate | 69 | 68 |
| canvhq | 159 | 149 |
| scrape-dojo | 349 | 272 |
| openclockwork | 325 | 279 |
| **합계** | **1,042** | **905** |

- **사라진 것.** 289곳입니다. 그중 24곳은 같은 줄의 같은 식이 더 정확한 메시지로 다시 보고된 것이므로(정규식 18곳), 실제로 풀린 곳은 265곳이고 범위 보고서가 만든 다섯 조각에 추정한 266곳과 앱마다 1 이내로 맞습니다. 바뀐 것은 모두 `NU0004`입니다(846 → 709).
- **드러난 것.** 사라진 진단이 가리던 152곳(53%, M11은 22%, M10은 27%)입니다. 표준 라이브러리 호출은 대개 Prisma(54곳), 정규식(32곳), Node I/O(13곳)로 이어지는 본문의 첫 정지점이었습니다. 그래서 순감소는 −137이고, 범위 보고서는 여섯 조각 전부에 약 −210~−225를 예상했습니다. 추정대로 0이 된 앱은 없습니다.
- **다음 벽.** 진단마다 무엇에 관한 것인지로 나누면(휴리스틱: 귀속된 패키지, 메시지, 소스 줄) Prisma 285, 코어 언어·Nest·앱 코드 232, TypeORM 125, 그 밖의 패키지 94, `main.ts` 46, 정규식 34, Node I/O 29, 앱 메서드에 넘기는 함수 값 24, 그 밖의 내장 기능과 비동기 형태 23, 타이머 8, `Intl`(거부) 5입니다. "this call is not supported yet"은 905개 중 397개(44%)이고, 그중 270개가 Prisma와 TypeORM 호출입니다.
- **나머지 앱 34개.** 사라지거나 생기거나 메시지가 바뀐 곳이 없습니다(629 → 629).

### M11: 인증 뒤의 앱 7개 {#m11-the-7-apps}

M11은 `@nestjs/jwt`와 `@nestjs/passport`, 주입받은 클래스 인스턴스의 메서드를 부르는 팩토리, `any` 타입 값의 `payload.sub`, 잡은 오류 읽기와 출력, 리터럴 값만 읽는 `@nestjs/swagger` 인자를 지원했습니다. `544d7df`의 `results.json`(M10의 측정, 0.4.0으로 배포)에서 `db01ad0`까지, 코드와 메시지와 위치로 센 앱 7개의 진단 수입니다.

| 앱 | 전 | 후 |
| --- | ---: | ---: |
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 44 | 44 |
| veganify-api | 69 | 67 |
| nestjs-boilerplate | 84 | 69 |
| canvhq | 160 | 159 |
| scrape-dojo | 378 | 349 |
| openclockwork | 331 | 325 |
| **합계** | **1,095** | **1,042** |

- **사라진 것.** 68곳입니다(범위 보고서는 이번 실행의 조각들에 59~61곳을 추정). `@nestjs/jwt`와 `@nestjs/passport` 37곳(`JwtService` 호출과 주입, `PassportStrategy()`/`AuthGuard()`를 상속하는 클래스, 가드, 동적 모듈), 잡은 오류 23곳(`message` 읽기 18곳, `Logger` 인자 3곳, 그 밖의 사용 2곳), `any` 타입 값의 `payload.sub`, `sort`, `search` 읽기 8곳입니다. 코드별로 `NU0001` 37 → 31, `NU0004` 874 → 846, `NU0005` 42 → 36, `NU0007` 63 → 49입니다.
- **드러난 것.** 사라진 진단이 가리던 15곳(22%, M10은 27%)이며, 그중 5곳이 "this call is not supported yet"입니다. 추정대로 0이 된 앱은 없습니다.
- **다음 벽.** "this call is not supported yet"이 1,042개 중 548개(53%)입니다. JavaScript 표준 라이브러리, Prisma, TypeORM이고, 그다음은 패키지나 JavaScript 클래스의 `new` 90개, 배열 콜백이 아닌 함수 84개, `main.ts`의 문장 36개입니다.
- **나머지 앱 34개.** swagger 인자 수정으로 `NU0010`이 302개에서 39개로(전체 진단은 892 → 629) 줄었습니다. mdm-api 205 → 9, idenplane 93 → 53, multiwa 27 → 11입니다. 처음 멈추는 곳이 바뀐 앱은 없습니다.

### M10: 모듈까지 읽히는 앱 7개 {#m10-the-7-apps}

M10은 이 7개 앱이 함께 막히는 코어 기능을 고치고 `@nestjs/swagger` 데코레이터를 지원했습니다. `1012db9`의 `results.json`(0.3.0의 측정)에서 `544d7df`까지, 코드와 메시지와 위치로 센 진단 수입니다.

| 앱 | 전 | 후 |
| --- | ---: | ---: |
| e-invoice-eu | 50 | 29 |
| pwa-rss-reader | 59 | 44 |
| veganify-api | 111 | 69 |
| nestjs-boilerplate | 118 | 84 |
| canvhq | 229 | 160 |
| scrape-dojo | 601 | 378 |
| openclockwork | 824 | 331 |
| **합계** | **1,992** | **1,095** |

- **사라진 것.** 1,262곳의 진단이 사라졌습니다. 코어 795곳(범위 보고서의 추정은 807), swagger 데코레이터 415곳, 그리고 `extends AuthGuard('jwt')`인 가드를 쓰는 52곳입니다. 마지막 것은 이제 그 클래스에서 한 번만 보고하며 `@nestjs/passport`의 몫입니다. 코드별로 `NU0001` 503 → 37, `NU0003` 366 → 10, `NU0007` 104 → 63입니다.
- **드러난 것.** `NU0004`는 메서드 본문마다 지원하지 않는 첫 구문만 보고하고, 거부된 파라미터는 핸들러 본문 전체를 가렸습니다. 그래서 진단이 없던 364곳에 이제 진단이 있고, 그중 344곳이 `NU0004`입니다(전체 913 → 874, 남은 것의 80%). 가장 많은 것: "this call is not supported yet" 187곳(앱 7개), 패키지나 JavaScript 클래스의 `new` 29곳, 배열 콜백이 아닌 함수 28곳, `HttpException`이 아닌 잡은 오류의 `err.message` 18곳, 값으로 쓴 주입된 프로바이더 15곳.
- **다음 벽.** "this call is not supported yet"이 1,095개 중 554개입니다. Prisma 클라이언트 133, 문자열·배열·`Map`/`Set`·`Date`·`RegExp`의 메서드 132, TypeORM 92, 그 밖의 패키지 69, JavaScript와 Node 전역 49, Node 내장 모듈 40, 기타 39. JavaScript 표준 라이브러리와 ORM 두 개가 대부분입니다.
- **나머지 앱 34개.** 처음 멈추는 곳이 바뀐 앱은 없습니다. 프로그램 전체에 걸친 `@nestjs/swagger` 데코레이터 인자 검사와 컴파일러 플러그인 검사가 그중 13개 앱에 `NU0010` 291개를 더했고, 일부는 다음 실행에서 볼 과잉 거부로 보입니다.

### 0.3.0 라운드 {#the-0-3-0-round}

첫 측정(`5858dd0`의 `results.json`)에서 `1012db9`까지 바뀐 것:

| 그대로 넣은 검사가 멈추는 곳 | 전 | 전, ts6-config 패스 | 지금 |
| --- | ---: | ---: | ---: |
| 설치 실패 | 1 | 1 | 1 |
| `NU0000`, 앱 자체의 `tsc`도 실패 | 11 | 11 | 12 |
| `NU0000`, 앱 자체의 `tsc`는 통과 | 13 | 4 | 1 |
| `NU0008`: 프로젝트 구성 | 3 | 4 | 0 |
| `main.ts` 진단만(`NU0006`, `NU0010`) | 14 | 22 | 21 |
| 모듈 진단(모듈까지 읽음) | 0 | 0 | 7 |
| 모든 앱의 `NU0006` 진단 수 | 68 | 172 | 301 |
| 프론트엔드 통과, 빌드 | 0 | 0 | 0 |

데이터가 말하는 것:

- **TypeScript 5는 더 이상 벽이 아닙니다.** 앱 자체의 `tsc`는 통과했지만 `NU0000`에서 멈추던 13개 중 12개가 이제 통과합니다(없앤 패스는 9개). 남은 dyrectorio는 TypeScript 6의 체커는 보고하고 자기 5.9.3은 보고하지 않는 오류 하나가 있으며, 이를 끄는 컴파일러 옵션은 없습니다. `NU0000`에 남은 나머지 12개는 자체 `tsc`도 실패합니다. [`NU0000`](./diagnostics#nu0000)을 참고하세요.
- **`NU0008`은 사라졌습니다.** Nest 모노레포 프로젝트 하나와 솔루션 형태 tsconfig 두 개를 `nest build`와 같은 방식으로 읽습니다([`NU0008`](./diagnostics#nu0008)).
- **이제 대부분의 앱은 `main.ts`에서 멈춥니다.** `NU0006` 진단이 있는 앱은 28개(전에는 14개), 모두 301개(68개)입니다. 읽는 쪽이 호출 형태에서 멈추지 않고 모든 문장을 나열하게 된 것도 한 이유입니다. 새로 드러난 주요 차단 요인: `bootstrap()` 안의 다른 코드(21개 앱: Swagger 설정, 헬퍼 호출, 조건문), Express 미들웨어와 설정(9개), 진입 파일의 문장(7개), `rawBody`와 `logger` 생성 옵션(6개), `useStaticAssets`(4개), 시그널 처리(4개), `enableVersioning`(3개). 이제 모듈까지 읽히는 앱 7개는 언어 부분집합에 부딪히며, 앱마다 서로 다른 코어 기능 차단 요인이 15~43개입니다.
- **패키지가 압도적입니다.** 앱마다 실행 시점에 import하는 패키지 중 nest-ultrafast가 재현하지 않는 것이 중앙값 22개(`@nestjs/*` 5개, 그 밖의 npm 패키지 16개)이고, 모두 합쳐 454개(`@nestjs/*` 21개, 서드파티 Nest 통합 23개, 그 밖의 npm 패키지 410개)입니다. 막는 앱 수로는 `@nestjs/swagger` 41개 중 32개, `@nestjs/schedule` 24개, `@nestjs/jwt` 22개, `@nestjs/throttler` 18개, `@nestjs/passport` 17개입니다. M10부터 `@nestjs/swagger` 데코레이터를 지원하므로 중앙값은 21개이고 `@nestjs/schedule`이 맨 앞입니다. `@nestjs/jwt`와 `@nestjs/passport`까지 지원하면(M11, `db01ad0`) 20개입니다.
- **패키지별 지원과 인터롭, 다시 추정.** 알려진 차단 요인을 막는 앱 수 순서대로 고치면 75번째 수정까지 0이 되는 앱이 없고, 100번째에 1개, 150번째에 3개입니다. 애플리케이션 코드가 **어떤** npm 패키지든 호출할 수 있다면 2번째 수정 뒤에 1개, 12번째 뒤에 2개, 20번째 뒤에 4개, 30번째 뒤에 6개, 50번째 뒤에 10개 앱이 0이 됩니다(전: 11번째 뒤에 1개, 20번째 뒤에 6개). 이는 인터롭의 **상한**입니다. 모든 npm 패키지가 실행된다고 가정하기 때문입니다. [JS 인터롭 스파이크](./roadmap#this-round)는 바이너리에 넣은 엔진이 순수 패키지만 실행한다는 것을 확인했습니다(410개 중 120개는 Node의 I/O가 필요하고 5개는 네이티브 애드온이며, 순수하거나 shim으로 대신할 수 있는 패키지만 호출하는 앱은 41개 중 1개).
- **버전을 올린 Nest 11 앱**은 모두 설치되지만 22개 중 13개는 대체 방법이 필요했습니다(`--legacy-peer-deps`나 engines 검사 끄기. Nest 12 앱은 20개 중 2개). 20개는 설치된 Nest나 TypeScript를 peer 범위에서 제외하는 의존성이 있고, 10개는 버전을 올린 뒤 자체 `tsc`가 실패합니다. 코퍼스는 올리기 전 상태를 측정하지 않으므로 이는 상한입니다. 그 밖에는 Nest 12 앱과 같은 차단 요인에 부딪힙니다.

알려진 차단 요인은 **하한**입니다. TypeScript 오류나 프론트엔드가 읽지 못하는 `main.ts`가 나머지보다 먼저 프론트엔드를 멈추므로, 하니스는 각 앱이 소스에서 실행 시점에 import하는 패키지도 셉니다. 이 수치로 정한 것은 [로드맵](./roadmap#next)에 있습니다. 앱별 표는 모두 [corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md)에 있습니다.

이 코퍼스에는 차등 테스트 케이스가 없습니다. 42개 중 데이터베이스나 Redis 없이 시작하는 앱은 3개뿐이고, 데이터베이스 없이 실제 Nest가 죽는 앱은 일치할 수 없기 때문입니다. CI는 하니스의 테스트만 실행합니다. 코퍼스 자체는 네트워크와 GitHub 러너보다 많은 약 47 GB의 디스크가 필요해 직접 실행합니다.

## CI {#ci}

`.github/workflows/ci.yml`은 `main`에 대한 모든 push와 모든 pull request에서 `ubuntu-latest`, Node.js 22로 실행되며, job은 여섯 개입니다.

1. **tests, rustfmt, clippy, native-mode difftest**: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo check -p nest-ultrafast-runtime --no-default-features --all-targets --locked`(`prisma`, `file-type`, `schedule` feature 없는 런타임, Prisma를 쓰지 않는 앱(M14부터), 파일 바이트를 읽는 `FileTypeValidator`가 없는 앱(M16b부터), `@nestjs/schedule`을 쓰지 않는 앱(M17부터)에서 `--native`가 컴파일하는 그대로), `cargo test --workspace --locked`, `node --test corpus/real/test.mjs`([실제 앱 코퍼스](#the-real-app-corpus) 하니스의 테스트, 네트워크 없음), `node --test difftest/jwt.test.mjs`(M11부터, [JWT 비교](#json-web-tokens)), 그다음 `node difftest/run.mjs --native`, `node difftest/wiring.mjs --native`, `node difftest/shutdown.mjs --native`, `node difftest/observe.mjs --native`, `node difftest/startup.mjs --native`, `node difftest/logs.mjs --native`, M17부터 `node difftest/schedule.mjs --native`, M23부터 `node difftest/wire.mjs --native`, `main`에서는(M24) `node difftest/ws.mjs --native`와 `node difftest/io.mjs --native`
2. **difftest (engine mode, the default)**: 릴리스 엔진을 빌드하고, 프로그램 없이 실행한 엔진이 "without an application" 메시지와 함께 상태 코드 1로 끝나는지 확인한 뒤, `node difftest/run.mjs`, `node difftest/wiring.mjs`, `node difftest/shutdown.mjs`, `node difftest/observe.mjs`, `node difftest/startup.mjs`, `node difftest/logs.mjs`, `node difftest/schedule.mjs`, M23부터 `node difftest/wire.mjs`, `main`에서는(M24) `node difftest/ws.mjs`와 `node difftest/io.mjs`를 실행합니다.
3. **corpus parity (matching apps, engine and native mode)**: `corpus/results.json`에 모드별로 `matches`로 커밋된 모든 앱을 새 `results.json`에서 두 모드로 다시 빌드하고, 각 앱이 `matches`로 커밋된 모든 모드에서 모든 케이스가 일치하는 `matches`가 아니면 job이 실패합니다.
4. **rust-version (1.89)**: 워크스페이스의 `rust-version`인 Rust 1.89에서 `cargo check --workspace --all-targets --locked`와 기본 feature 없는 런타임 검사(M14 전에는 1.88. M14의 Prisma 쿼리 컴파일러가 1.89를 요구)
5. **npm install, build and serve without Rust**, Linux(`linux-x64-gnu`)와 macOS(`darwin-arm64`)에서: 런처 테스트를 실행한 뒤, CLI와 엔진을 빌드해 npm 패키지로 패킹하고, 일회용 로컬 레지스트리에 올려 `hello-world`의 새 복사본에 `npm i -D nest-ultrafast`로 설치합니다. `PATH`에 `cargo`도 `rustc`도 없는 상태로 앱을 빌드하고, 차등 테스트 케이스 하나하나를 실제 NestJS와 비교합니다.
6. **examples/docker (linux-x64-musl)**: 패킹한 `linux-x64-musl` 패키지로 [Docker 예제](./deployment#docker)를 빌드하고, 이미지가 `GET /`와 `GET /nope`에 실제 NestJS와 같은 응답을 해야 합니다.

그 앞에서 `changes` job([`scripts/ci/changes.mjs`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/ci/changes.mjs))이 커밋을 바로 앞 커밋이 아니라 이 브랜치에서 CI가 마지막으로 통과한 커밋과 비교합니다(pull request는 merge base와 비교). 새 push가 대기 중인 실행을 대신하기 때문입니다. 바뀐 경로가 모두 문서(`npm/platform/README.md`와 `corpus/real/README.md`를 뺀 Markdown, `site/`, `docs/`, `bench/results/`)이면 여섯 job을 건너뛰고 그 job만으로 통과합니다. 같은 job이 `README.md`가 npm이 보여 주는 65,536자 안에 드는지도 확인합니다. `nest-new.yml`도 매일 실행을 빼고는 같은 방식으로 스캐폴드 job을 건너뜁니다. 두 워크플로 모두 직접 실행하면 항상 전부 돌립니다.

`.github/workflows/nest-new.yml`(M9)은 NestJS 개발자가 오늘 받는 앱을 `main`에 대한 모든 push, 모든 pull request, 그리고 매일 Node.js 24에서 확인합니다(CI에서 Node.js 22의 npm 10은 스캐폴드를 설치하지 못했습니다). `scripts/ci/nest-new.mjs`가 `npx @nestjs/cli@12 new`로 새 앱을 만들고(최신 12.x, 아무것도 고정하지 않음), 스캐폴드가 더 이상 `@nestjs/observe`를 연결하지 않으면 실패하며, `nest-ultrafast check`가 통과해야 하고, 앱을 엔진·네이티브 모드로 빌드해 각 바이너리를 실제 NestJS 위의 앱과 비교합니다. `difftest/cases/nest-new.json`의 모든 케이스와 Observe의 시작 안내문입니다. 기본 앱을 바꾸는 `@nestjs/cli`나 `@nestjs/observe` 릴리스는 이 저장소에 push가 없어도 이 워크플로를 실패시킵니다.

릴리스 워크플로(`.github/workflows/release.yml`)는 무엇이든 배포하기 전에 같은 설치·실행 검사를 여섯 플랫폼 모두에서 실행합니다.

전체 코퍼스는 직접 실행하고 결과를 커밋하며, CI는 일치하는 앱을 가드로 실행합니다. 성능은 [벤치마크](./benchmarks)가 CI와 따로, 직접 실행해 측정합니다. 차등 테스트가 두 서버의 "spawn부터 첫 TCP accept까지" 시간을 출력하지만, 이는 정확성 검사 중 얻은 표본 하나일 뿐 측정값이 아닙니다.

### drift 워크플로 {#the-drift-workflow}

[`.github/workflows/drift.yml`](https://github.com/junjuny0227/nest-ultrafast/blob/main/.github/workflows/drift.yml)([테스트한 범위 버전 정책](./packages#version-policy)과 함께 추가)은 매일 04:47 UTC, 수동 실행, 그리고 범위나 워크플로를 바꾸는 `main` push마다 실행됩니다. 빌드는 받아들이지만 커밋된 lockfile은 설치하지 않는 버전을 지켜봅니다. [`scripts/ci/drift.mjs`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/ci/drift.mjs)가 프론트엔드 레지스트리에서 모든 범위(Nest 코어, `ValidationPipe`의 패키지, 지원하는 각 패키지와 그것이 실행하는 패키지)를 읽어(새 패키지나 범위는 스크립트를 고치지 않아도 포함됨) 각각 npm `override`로 만들고, lockfile 없이 범위 안의 최신 버전을 설치합니다. 범위마다 테스트한 하한, lockfile의 버전, 설치된 버전(`tested`, `newer than tested`, `OUT OF RANGE`)을 출력하고(job 요약에도), 그 설치 위에서 다음을 실행합니다.

1. 모든 차등 테스트 앱에 `nest-ultrafast check`. `NU0010`이 하나라도 있으면 실패합니다.
2. 빌드 모드(엔진, 네이티브)마다 `difftest/run.mjs`, `wiring.mjs`, `shutdown.mjs`, `observe.mjs`(M16부터 `startup.mjs`와 `logs.mjs`, M17부터 `schedule.mjs`, M23부터 `wire.mjs`, `main`에서는(M24) `ws.mjs`와 `io.mjs`도).
3. `cargo test -p nest-ultrafast-runtime --test serve_static --test config --test jwt --test file_type --test file_type_inflate --test cron`. 런타임이 옮긴 npm 코드(send의 헬퍼, mime-types 표, dotenv의 파서, es-toolkit의 `toPath`, M11부터 jsonwebtoken과 ms, M16b부터 범위 안 최신 strtok3, token-types, @tokenizer/inflate 위의 file-type과 그 압축 해제기, M17부터 cron과 최신 luxon 3.x)를 설치된 패키지와 비교합니다.

실제 Nest와 다른 응답이 하나라도 있거나 어느 단계든 실패하면, 이 저장소에 push가 없어도 릴리스 당일 실패합니다. 정확히 고정한 것(`mime-types`, `mime-db`)에는 override를 두지 않으므로, 새 `mime-db`는 check 단계를 실패시킵니다. 정확한 릴리스의 목록(M17b부터 cron의 4.4.0, 4.4.1, 4.4.2)도 마찬가지입니다. 루트 자신의 `cron`은 npm이 애플리케이션에 짝지어 줄 것처럼 범위 안의 최신 `@nestjs/schedule`이 고정한 릴리스를 따르고, luxon의 행은 cron이 불러오는 복사본을 읽습니다. 로컬에서는 `node scripts/ci/drift.mjs`가 체크아웃의 임시 복사본에서 같은 일을 합니다(`--mode engine`은 한 모드만, `--pin name@version`은 새 하한 같은 한 버전을 측정). macOS arm64(Apple M5, Node.js 24.21.0, 2026-12-14)에서 약 4.5분 걸렸고, `@nestjs/*` 12.6.3(하한 12.6.2), `dotenv` 18.0.10(하한 18.0.3), `es-toolkit` 1.54.0(하한 1.53.1)을 설치했으며 나머지는 모두 하한 그대로였습니다. `check`는 진단을 보고하지 않았고, 차등 테스트는 모드마다 656/656, 연결 14/14, 종료 3/3, observe 6/6이 두 모드에서 일치했습니다. 범위 위인 `keyv` 6.2.0으로 고정하면 실패했습니다. 앱 하나가 거부됐고 `NU0010`이 11개였습니다.

**`floor` 작업**(M16, 0.10.0부터)은 같은 스크립트를 아래에 적은 패키지의 받아들이는 가장 오래된 릴리스에 고정해 두 모드로 매일 실행하며, `startup.mjs`와 `logs.mjs`도 실행합니다(최신 버전 작업도 M16부터 이 둘을 실행). 0.13.0(M18)부터는 `@nestjs/core` 12.0.1, `@nestjs/common` 12.0.0, `@nestjs/platform-express` 12.0.1(12.0.0의 JavaScript. 12.0.0의 core와 어댑터는 `--legacy-peer-deps` 없이는 설치되지 않음)과 express 5.2.1(범위마다 override가 되므로 고정하지 않으면 어댑터 12.0.1 아래에 5.3.0이 설치됨), `@nestjs/swagger` 12.1.2, M17부터 `@nestjs/schedule` 12.0.0과 `@nestjs/throttler` 6.6.0에 고정합니다. 다른 패키지(zod, valibot, hbs 포함)는 여기서도 최신 버전입니다. 수정 전 릴리스에서는 check가 그 릴리스에서 다르게 응답하는 형태를 두 버전을 짚어 거부합니다. 그런 진단으로만 거부된 앱은 이름을 밝혀 빼고(M18의 하한에서는 `bootstrap`, `multer`, `sample-29-file-upload`, `einvoice-nest`, `schedule-jobs`, `schedule-shutdown`, M23부터는 하한이 12.6.2인 Fastify 앱, M24부터는 하한이 12.5.0인 게이트웨이 앱도), 두 앱은 어떤 릴리스 아래에서 이름으로 뺍니다. 예전 타입에 그 옵션이 없는 `params-uuid`(common 12.1.2 아래)와, 요청 하나를 바이너리가 실행 중에 거부하는 `caught-errors`(12.2.0 아래)입니다. 그래서 그 밖의 거부나 불일치가 있을 때만 작업이 실패합니다. `5a21bc4`에서 두 모드로 로컬 측정(Apple M5, Node.js 26.15.0): 다른 것은 지금 빠진 그 `caught-errors` 요청뿐이었습니다([실행과 음성 대조](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix)). M16의 12.5.0 실행(`0c6aa64`): `bootstrap` 거부, 나머지 앱 53개 4,327/4,327, 연결 16/16, observe 6/6, 시작 68/68, 로그 10/10이 모드마다 일치. multer의 릴리스 차이는 `tests/multer.rs`가 12.5.0부터 12.7.2까지 확인합니다.
