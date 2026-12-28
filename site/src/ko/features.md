---
title: 지원 기능
description: nest-ultrafast가 번역하는 모든 것을 주제별로 - 애플리케이션 구조, 요청 입력, 핸들러 코드, 비동기 코드, 파이프·가드·인터셉터, 부트스트랩, 로깅, 설정, 표준 라이브러리, 데이터베이스, 인증, 파일 업로드, Swagger, 예약 작업과 요청 제한, 패키지 계층 - 각각을 가져온 릴리스와 함께 정리합니다.
---

# 지원 기능

아래의 모든 항목은 [차등 테스트](./verification)나 [코퍼스](./verification#the-corpus)가 실제 Nest와 비교해 확인합니다. 여기에 없는 것은 위치가 표시된 진단과 함께 빌드가 실패합니다([진단 코드](./diagnostics)). Nest의 구성 요소별 설명은 [개요](./overview/controllers) 페이지에, 지원하는 패키지와 그 버전은 [패키지](./packages)에 있습니다.

각 항목 끝에는 그것을 가져온 릴리스가 붙어 있습니다. <span class="nu-since">0.1.0(M1)부터</span>는 마일스톤 M1이 0.1.0으로 배포했다는 뜻입니다. [릴리스별](#milestone-by-milestone)에 마일스톤을 순서대로 정리했습니다.

**이 페이지:** [영역별](#by-area) · [애플리케이션 구조와 모듈](#application-shape) · [라우트와 요청 입력](#request-input) · [핸들러 코드: JavaScript 부분 집합](#handler-code) · [비동기 코드](#async-code) · [파이프, 가드, 인터셉터](#pipes-guards-interceptors) · [부트스트랩: `main.ts`와 Express](#bootstrap) · [로깅](#logging) · [설정과 환경](#configuration) · [JavaScript 표준 라이브러리](#standard-library) · [데이터베이스](#databases) · [인증](#authentication) · [파일 업로드](#file-uploads) · [OpenAPI: `@nestjs/swagger`](#swagger) · [예약 작업과 요청 제한](#scheduling-and-rate-limiting) · [패키지와 버전](#packages-and-versions) · [릴리스별](#milestone-by-milestone)

## 영역별 {#by-area}

| 영역 | 지원 범위 |
|---|---|
| 애플리케이션 구조 | `imports`/`exports`/`providers`/`controllers`를 가진 `@Module`, 재내보내기, `@Global()`; `@Controller`, `@Get`/`@Post`/`@Put`/`@Patch`/`@Delete`; `NestFactory.create(AppModule, options?)` + `app.listen(port, host?)`; 생성된 그대로의 `nest new` 기본 앱 |
| 요청 입력 | `@Param`, `@Query`, `@Body`, `@Headers`; Express 5의 쿼리·본문 파싱; `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`; `@HttpCode`, `@Header`. 0.4.0(M10)부터: 커스텀 파라미터 데코레이터(`createParamDecorator()`), `ParseUUIDPipe`와 파싱 파이프 옵션, Express 5의 응답을 갖춘 `@Req()`와 `@Res()`. 0.9.0(M15)부터: 애플리케이션의 `trust proxy`에 따른 `@Ip()`와 `req.ip`/`ips`/`protocol`/`secure`/`hostname`. 0.10.0(M16)부터: 구조 분해한 요청(`const { method, url } = request`)이나 Express의 `Request` 타입으로 애플리케이션 메서드에 넘긴 요청, `getResponse()`의 `response.statusCode` |
| 핸들러 로직 | JavaScript의 의미를 그대로 따르는 JavaScript 부분 집합, `HttpException`과 그 내장 하위 클래스, `console.log` 등, `process.env.NAME`. 0.4.0(M10)부터: `?.`, 구조 분해, 파라미터 기본값, 스프레드, 반복문과 `switch`, `typeof`/`instanceof`; `try`/`catch`/`finally`와 `throw new Error()`; 모듈 수준 `const`·enum·함수; 프로바이더와 컨트롤러의 `Logger` 필드. 0.5.0(M11)부터: 잡은 오류의 `message`, `name`, `String(e)`, 그리고 `Logger`나 `console`로 출력하기(정확하게 또는 실행 시 거부). 0.10.0(M16)부터: `array[index]` 읽기와 쓰기, `res.send(buffer)` |
| 클래스(M10, 0.4.0부터) | 생성자 본문, getter, static 필드와 메서드, 애플리케이션 클래스 사이의 상속 |
| DI | `@Injectable()`, 생성자 주입과 `@Inject()` 프로퍼티 주입, `@Optional()`, 클래스·문자열·심볼 토큰의 `useValue`/`useFactory`/`useClass`/`useExisting`, 앱 자체의 동적 모듈; `onModuleInit`, `onApplicationBootstrap`과 종료 훅. 0.5.0(M11)부터: 주입받은 클래스 인스턴스의 메서드를 호출하는 팩토리(`(config: ConfigService) => ...`). 0.10.0(M16)부터: `providers: [Logger]`와 주입받은 `Logger`, `ConfigService`를 상속하는 클래스 |
| 비동기 | `async`/`await`, `Promise.resolve()`, `Promise.all()`, `new Promise` 안의 `setTimeout`, V8의 마이크로태스크 순서; 0.6.0(M12)부터 `Promise.allSettled()`와 `Promise.race()`. 0.14.0(M17b)부터: 그 자리에 쓴 화살표 함수를 받는 Node의 `setTimeout()`/`setInterval()`, `clearTimeout()`/`clearInterval()`, 이들이 돌려주는 `Timeout`, 콜백이 던지면 종료 상태 1 |
| 파이프라인 | 파이프 클래스, class-validator DTO를 쓰는 `ValidationPipe`, `Reflector`를 쓰는 가드, RxJS `map`/`tap`을 쓰는 인터셉터. 전역·클래스·메서드·파라미터 수준에서 Nest의 순서대로 |
| Server-sent events(M20, 0.16.0부터) | RxJS `interval`, `timer`, `of`, `from`, `EMPTY`에 `map`, `filter`, `take`, `tap`을 붙인 Observable을 반환하는 `@Sse()` 라우트: 12.x의 모든 릴리스에서 Nest의 이벤트 스트림을 바이트 단위로(헤더, id, 프레이밍, 오류, 완료, 떠나는 클라이언트); `forceCloseConnections: true` |
| 부트스트랩 | `useGlobalPipes/Guards/Interceptors`, `APP_PIPE`/`APP_GUARD`/`APP_INTERCEPTOR`, `setGlobalPrefix(prefix, { exclude })`, `enableShutdownHooks()`, `module.hot`; `NestFactory.create()` 옵션 `instrument`(`@nestjs/observe`)와 Nest의 기본값(`bodyParser: true`, ...). 0.3.0부터: `enableCors()`와 `cors` 옵션, `process.env`나 `ConfigService`에서 읽는 포트와 호스트, `ConfigService`나 프로바이더의 `app.get()`, `logger` 옵션·`bufferLogs`·`useLogger()`를 쓰는 Nest의 `Logger`, `process.exit()`로 끝나는 `bootstrap().catch()`, `const` 화살표 함수이거나 import한 부트스트랩, 엔트리 파일의 `const`(목록은 [아래](#bootstrap)). 0.9.0(M15)부터: 애플리케이션 코드로서의 부트스트랩, 헬퍼가 받고 돌려주는 값인 `app`, 분기, `try`, `createApp()`, listen 콜백, 시작할 때 계산한 CORS 옵션; Express 설정, 바디 파서, `rawBody`, `useStaticAssets()`; 애플리케이션 자체의 LoggerService; `app.use()` 미들웨어, helmet과 cookie-parser. 0.10.0(M16)부터: `abortOnError`가 `true`이든 `false`이든, 시작이 실패할 때의 Nest ExceptionsZone. 0.16.0(M19)부터: 독립 실행형 애플리케이션 컨텍스트, `get()`, `select()`, `init()`, `close()`, 생명주기 훅과 함께 쓰는 `NestFactory.createApplicationContext()`. 0.18.0(M23)부터: `main.ts`의 최상위에 쓴 `const app = await NestFactory.create()`, `app.get()`이 돌려주는 것의 메서드를 그 자리에서 부르기 |
| Fastify 위의 Nest(M23, 0.18.0부터) | Nest 12.6.2부터의 `new FastifyAdapter()`: Fastify의 라우팅, 바디 파서, 쿼리, 응답, listen, `app.useStaticAssets()`와 Handlebars 뷰. `@Res()`, `@Sse()`, 미들웨어, CORS, 플러그인, 업로드는 아직 안 됩니다([아래](#fastify)) |
| WebSocket 게이트웨이(M24, `main`에 있음) | Nest 12.5.0부터, Express의 `@WebSocketGateway()`를 Socket.IO나 ws 위에서: 메시지 핸들러, acknowledgement, 룸과 네임스페이스, 메시지 앞뒤의 가드·파이프·인터셉터·필터, 훅, 서비스에서 보내기. Fastify, Redis 어댑터, 애플리케이션이 직접 만든 어댑터 클래스는 아직 안 됩니다([전체 목록](./compatibility#gateways)) |
| 직렬화 | `@Exclude()`, `@Expose()`, `@Transform()`을 쓰는 `ClassSerializerInterceptor`; `node:crypto`의 `randomUUID()` |
| Standard Schema(M21, 0.17.0부터) | zod 4와 valibot 1 스키마를 쓰는 `StandardSchemaValidationPipe`와 `StandardSchemaSerializerInterceptor`: `@Body`/`@Query`/`@Param({ schema })`, `@SerializeOptions({ schema })`, 모든 12.x 릴리스에서 zod와 valibot의 메시지와 Nest의 400과 500 |
| 서버 사이드 뷰(M22, 0.17.0부터) | `app.setBaseViewsDir()`, `app.setViewEngine('hbs')`, `@Render('name')`: Handlebars의 닫힌 부분 집합으로 쓴 템플릿에 대해, 레이아웃을 포함한 Express의 뷰 찾기와 hbs의 렌더링 |
| OpenAPI(M10, 0.4.0부터) | `@nestjs/swagger`의 데코레이터(메타데이터만). 0.5.0(M11)부터: 축약 프로퍼티, 스프레드, 배열 원소, `+`를 거쳐 리터럴 값을 읽는 인자. 0.10.0(M16)부터: 애플리케이션을 빌드할 때 알 수 있는 인자를 쓰는 `DocumentBuilder`, `createDocument()`, `SwaggerModule.setup()`, 그리고 tsc 빌더의 컴파일러 플러그인. 문서, Swagger UI와 그 파일은 빌드할 때 계산해 Nest가 제공하는 그대로 제공 |
| 파일 업로드(M16, 0.10.0부터) | 리터럴 `limits`(multer의 메모리 스토리지)를 쓰는 `FileInterceptor`, `FilesInterceptor`, `FileFieldsInterceptor`, `AnyFilesInterceptor`, `NoFilesInterceptor`, `@UploadedFile()`/`@UploadedFiles()`, `MulterModule.register()`와 `registerAsync()`, `MaxFileSizeValidator`와 `FileTypeValidator`(`skipMagicNumbersValidation: true`; 0.11.0(M16b)부터는 file-type 22.3.0이 파일의 바이트로 감지하는 타입도, 포팅)를 쓰는 `ParseFilePipe`; multer 2.5, busboy 1.6, append-field를 포팅 |
| 인증(M11, 0.5.0부터) | `@nestjs/jwt`(`JwtModule`, `JwtService`, HMAC 비밀 키); passport-jwt·passport-local 전략을 쓰는 `@nestjs/passport`, `AuthGuard('name')`와 그것을 상속하는 가드(`super.canActivate()`를 쓰는 `canActivate`, `handleRequest`), `req.user` |
| JavaScript 표준 라이브러리(M12, 0.6.0부터) | 문자열·숫자·`Math` 메서드; `Date`(로컬 시간은 UTC 시간대에서만); `Map`, `Set`, 그 이터레이터와 실시간 순회, `Array.from`; 콜백을 받는 배열 메서드와 V8의 정렬; `Object.keys`/`values`/`entries`/`fromEntries`/`hasOwn`; `JSON.parse`, replacer와 들여쓰기를 쓰는 `JSON.stringify`; Node의 `createHash`/`createHmac`, `randomBytes`, `Buffer`, `node:path`, `URL`, `URLSearchParams`. 호출 대상의 선언으로 판별하며, 나머지는 위치가 표시된 진단 |
| 예약 작업(M17, 0.12.0부터) | `@nestjs/schedule`: `ScheduleModule.forRoot()`, 시간대와 UTC 오프셋을 쓰는 `@Cron()`(cron 4.4.0의 파서와 DST 규칙, Node의 ICU가 가진 IANA 데이터베이스), `@Interval()`, `@Timeout()`, Nest처럼 로그로 남기는 작업 오류, 데코레이터가 선언한 작업에 대한 `SchedulerRegistry`, 종료 시 작업 정지. 0.14.0(M17b)부터: 실행 중에 만드는 작업(`new CronJob()`, `CronJob.from()`, `new CronTime()`, `addCronJob()`, `addInterval()`, `addTimeout()`), 그 luxon `DateTime`, cron 4.4.0, 4.4.1, 4.4.2, 환경 변수에서 읽는 `@Cron()` 인자 |
| 요청 제한(M17, 0.12.0부터) | `@nestjs/throttler`: `ThrottlerModule.forRoot()`/`forRootAsync()`, 이름 붙은 throttler, 전역·라우트별·상속해 재정의한 `ThrottlerGuard`, `@Throttle()`/`@SkipThrottle()`, Nest의 본문과 `Retry-After`, `X-RateLimit-*` 헤더를 갖춘 429, 메모리 저장소 |
| 데이터베이스(M13, 0.7.0부터) | `@nestjs/typeorm`을 통한 Postgres: postgres 드라이버를 쓰는 `TypeOrmModule.forRoot`/`forRootAsync`, `DataSource.query()`, 메타데이터로서의 엔티티와 그 관계, `forFeature`와 `@InjectRepository`, 연산자를 포함한 find 메서드, `create`/`merge`/`save`/`insert`/`update`/`delete`, 조인과 페이징을 포함한 쿼리 빌더, `migrationsRun`; typeorm 0.3.x와 1.x. 0.8.0(M14)부터: `@prisma/adapter-pg`를 통한 Postgres 위의 Prisma 7.10.1: `PrismaClient`를 상속하는 클래스, 관계와 집계를 포함한 모델 조회, 중첩 쓰기를 포함한 쓰기, raw SQL, `PrismaClientKnownRequestError`, 인터랙티브 트랜잭션(`$transaction(async (tx) => ...)`); Prisma 6 이전은 버전으로 거부 |

## 애플리케이션 구조와 모듈 {#application-shape}

### 컨트롤러와 라우트 {#controllers-and-routes}

- 루트 모듈에 등록한 컨트롤러(`@Module({ controllers: [...] })`). <span class="nu-since">0.1.0(M0)부터</span>
- `@Get`, `@Post`, `@Put`, `@Patch`, `@Delete`를 쓰는 라우트 핸들러. 동기 핸들러와 `async` 핸들러 모두 동작합니다. <span class="nu-since">0.1.0(M0)부터</span>
- 경로 세그먼트 전체로서의 라우트 파라미터(`@Get(':id')`, `@Controller('users/:userId')`), Express처럼 퍼센트 디코딩. <span class="nu-since">0.1.0(M1)부터</span>

### 프로바이더, 모듈, 의존성 주입 {#dependency-injection}

- `@Injectable()` 클래스 프로바이더와 타입(TypeScript가 `design:paramtypes`에 쓰는 토큰)에 의한 생성자 주입, 컨트롤러와 프로바이더 모두에. <span class="nu-since">0.1.0(M2)부터</span>
- `imports`와 `exports`를 가진 여러 모듈, 재내보낸 모듈, Nest의 가시성 규칙. 싱글턴, 선언한 모듈마다 인스턴스 하나. <span class="nu-since">0.1.0(M2)부터</span>
- Nest의 순서대로 실행되는 `onModuleInit`과 `onApplicationBootstrap`. <span class="nu-since">0.1.0(M2)부터</span>
- 해석은 런타임 컨테이너(`di.rs`)가 합니다. 빌드는 같은 컨테이너를 앱의 그래프에 실행하므로, Nest가 시작할 때 거부하는 와이어링(없는 프로바이더, 내보내지 않음, 프로바이더나 모듈의 순환, 알 수 없는 export, ...)은 `NU0009`와 Nest 자체의 메시지로, 그 원인 위치에서 빌드를 실패시킵니다. <span class="nu-since">0.1.0(M2)부터</span>
- 스코프, `forwardRef`, 예외 필터는 아직 없습니다. 이 중 하나라도 쓰면 위치가 표시된 `NUxxxx` 코드와 함께 빌드 오류가 됩니다. <span class="nu-since">0.1.0(M2)부터</span>

### 커스텀 프로바이더, 토큰, 동적 모듈 {#custom-providers}

- 클래스·문자열·심볼 토큰의 커스텀 프로바이더 `{ provide, useValue }`, `{ provide, useFactory, inject }`(동기와 `async` 팩토리, `{ token, optional: true }`), `{ provide, useClass }`, `{ provide, useExisting }`; 토큰으로 내보내기. <span class="nu-since">0.1.0(M4)부터</span>
- 생성자 파라미터와 프로퍼티의 `@Inject(token)`, 그리고 `@Optional()`. <span class="nu-since">0.1.0(M4)부터</span>
- 애플리케이션의 동적 모듈: `{ module, imports, providers, controllers, exports, global }`을 돌려주는 `register(options)` 같은 static 메서드. Nest처럼 호출마다 각자의 인자를 가진 별개의 모듈이 됩니다. `@Global()`과 `global: true` 모듈은 어디서나 보이고 먼저 초기화됩니다. <span class="nu-since">0.1.0(M4)부터</span>
- 파라미터 타입과 다른 클래스를 쓰는 `useClass`는 토큰을 거쳐 호출합니다. 빌드는 해석된 그래프에서 어떤 의존성이 항상 그 타입의 클래스는 아닌지 알아내, 컨테이너가 만든 인스턴스가 무엇이든 그 메서드를 이름으로 호출합니다. [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#how-a-class-holds-a-dependency-static-dynamic-value)를 참고하세요. <span class="nu-since">0.1.0(M4)부터</span>
- 이런 토큰으로 Nest가 거부하는 와이어링(알 수 없거나 내보내지 않은 토큰, 팩토리나 별칭의 없는 의존성, 알 수 없는 프로퍼티 의존성, 알 수 없는 내보낸 토큰)은 Nest의 메시지 그대로 빌드를 실패시킵니다. <span class="nu-since">0.1.0(M4)부터</span>
- **클래스 인스턴스를 받는 팩토리**: `inject: [ConfigService]`(또는 애플리케이션 프로바이더)를 쓰는 `useFactory`가 `JwtModule.registerAsync()`와 애플리케이션 자체의 커스텀 프로바이더에서 인스턴스의 메서드 `config.get('JWT_SECRET')`을 호출합니다. <span class="nu-since">0.5.0(M11)부터</span>
- 지원하는 것 외의 패키지가 만드는 동적 모듈(`TypeOrmModule.forRoot()`, `JwtModule.register()`, ...), `forwardRef()`, `ConfigurableModuleBuilder`, 애플리케이션의 비동기 동적 모듈, 코드가 메서드를 호출하는 곳에 주입된 값(클래스 타입에 `useValue: mockService`)은 위치가 표시된 `NU0005`로 빌드를 실패시킵니다. <span class="nu-since">0.1.0(M4)부터</span>

### 모듈 스코프와 클래스 {#module-scope-and-classes}

- **모듈 스코프와 클래스 구조**(`module-scope`): 시작할 때 Node의 로드 순서대로 한 번 평가하는 모듈 수준 `const`, `enum`, `@nestjs/common`의 enum, 최상위 함수; Nest의 인스턴스 생성 순서대로 실행하는 생성자 본문, getter, static 필드와 메서드, `super(...)`와 `super.method()`를 쓰는 애플리케이션 클래스 사이의 상속. <span class="nu-since">0.4.0(M10)부터</span>

## 라우트와 요청 입력 {#request-input}

### 파라미터, 파싱 파이프, 응답 메타데이터 {#parameters}

- 프로퍼티 이름이 있든 없든 `@Param()`, `@Query()`, `@Body()`, `@Headers()`. 쿼리 문자열은 Express 5처럼(`querystring`), 본문은 Nest의 기본 JSON·urlencoded 파서처럼 파싱하며, 잘못된 JSON에 대한 Nest의 400도 포함합니다. <span class="nu-since">0.1.0(M1)부터</span>
- Nest의 400 본문을 내는 `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`(클래스로도 `new X()`로도). <span class="nu-since">0.1.0(M1)부터</span>
- `@HttpCode(n)`(숫자나 `HttpStatus` 멤버)과 `@Header(name, value)`. <span class="nu-since">0.1.0(M1)부터</span>
- **라우트 파라미터**(`params-custom`): `createParamDecorator((data, ctx) => ...)`로 만든 애플리케이션의 데코레이터. 요청마다 가드와 인터셉터 뒤에 파이프(`validateCustomDecorators`를 쓰는 `ValidationPipe`)와 함께 실행됩니다. `ParseUUIDPipe`(버전 1~8과 `all`), 파싱 파이프의 `errorHttpStatusCode`와 `optional` 옵션([NU0003](./diagnostics#nu0003)). <span class="nu-since">0.4.0(M10)부터</span>

### `@Req()`와 `@Res()` {#req-and-res}

- **`@Req()`와 `@Res()`**(`req-res`): 가드가 받는 요청 객체와 그 `path`, `get(name)`; 응답의 `status`, 헤더, `type`, `cookie`/`clearCookie`, 그리고 핸들러가 응답을 직접 다룰 때의 `json`, `send`, `end`, `redirect`, `sendStatus`(Express 5의 `ETag`, 신선도 판정, `HEAD`, 콘텐츠 협상 포함). <span class="nu-since">0.4.0(M10)부터</span>

## 핸들러 코드: JavaScript 부분 집합 {#handler-code}

### 문장과 표현식 {#statements-and-expressions}

- 정의된 JavaScript 부분 집합으로 쓴 핸들러 본문: `const`, `if`/`else`, `return`, `throw new NotFoundException(...)`(그리고 `HttpException`과 그 밖의 내장 하위 클래스), 리터럴, 템플릿 리터럴, 프로퍼티 읽기, `+`, `===`, `!==`, `&&`, `||`, `??`, `!`, `?:`, `String()`, `Number()`, `JSON.stringify()`. JavaScript의 의미를 그대로 지키는 런타임 값 타입 위의 Rust로 컴파일됩니다. <span class="nu-since">0.1.0(M1)부터</span>
- 상태를 가진 서비스: 초기화식이 있는 클래스 필드, `this.field` 읽기와 쓰기, `this.method()`, `this.provider.method()`, `let`, 대입, `++`/`--`, 산술과 비교, 객체 스프레드, `push`, 화살표 함수를 받는 `find`/`findIndex`/`filter`/`map`. 배열과 객체는 JavaScript처럼 참조로 공유되고, 락이 두 요청의 코드가 절대 섞여 실행되지 않는다는 Node의 보장을 지킵니다. <span class="nu-since">0.1.0(M2)부터</span>
- **일상 문법**(`syntax`): 옵셔널 체이닝, 선언·`for...of`·파라미터의 구조 분해, 파라미터 기본값(라우트 핸들러도), 배열 스프레드, `for`/`while`/`do...while`/`for...of`, `switch`, `typeof`, `instanceof`, `== null`, 모두 V8의 의미대로. <span class="nu-since">0.4.0(M10)부터</span>

### 오류 {#errors}

- **오류**(`exceptions`): `await`를 넘나드는 JavaScript의 완료 규칙을 따르는 `try`/`catch`/`finally`, Nest가 응답하는 그대로 응답하는 `throw new Error(message)`(와 그 밖의 표준 오류 클래스 여섯 개), 그리고 다시 던지거나 `instanceof`로 검사하거나 TypeScript가 `HttpException`임을 아는 곳에서 읽는 잡은 오류. <span class="nu-since">0.4.0(M10)부터</span>
- **잡은 오류**(`caught-errors`): `e.message`, `e.name`, `String(e)`, `` `${e}` ``, `e?.message`, 그리고 `this.logger.error('failed', e)`, `logger.error(msg, e.stack)`, `console.error(e)`. 바이너리가 텍스트를 아는 경우(애플리케이션의 오류, `HttpException`, jsonwebtoken과 passport의 오류)에는 Node의 텍스트를, V8이 쓴 텍스트라면 로그 한 줄과 500을 냅니다. 출력은 `util.inspect`가 출력하는 그대로이며 V8의 스택 프레임은 빠집니다. 모듈까지 읽히는 코퍼스 앱 7개의 `catch` 절 186개 중 129개(69%)가 이제 잡은 오류를 지원되는 방식으로만 씁니다. 전에는 56개(30%)였습니다(`37af86c`에서 정적 TypeScript 스캔). <span class="nu-since">0.5.0(M11)부터</span>
- `any` 타입 값에서 읽는 **`payload.sub`**처럼 내장 프로토타입에도 있는 이름: V8처럼 일반 객체의 프로퍼티를 읽거나, V8이 상속된 함수를 돌려줄 경우 로그 한 줄과 500. <span class="nu-since">0.5.0(M11)부터</span>

### e-invoice-eu의 형태 {#e-invoice-eu-forms}

- **e-invoice-eu 자체의 형태**(`einvoice-nest`, `sample-19-auth-jwt`): 구조 분해하거나 애플리케이션 메서드에 넘긴 요청, 인터셉터의 `response.statusCode`, `array[i] = value`, `providers: [Logger]`와 주입받은 `Logger`, `ConfigService`를 상속하는 클래스, env 옵션이 같은 여러 `ConfigModule.forRoot()`, `res.send(buffer)`. 라이브러리 코드는 이제 진단에서 그 이름이 나옵니다(`` `x()` is code of the package js-yaml: calling it is not supported ``). <span class="nu-since">0.10.0(M16)부터</span>

## 비동기 코드 {#async-code}

### Promise와 `await` {#promises-and-await}

- `async` 핸들러, 서비스 메서드와 라이프사이클 훅, `await`, 반환된 promise(Nest는 핸들러의 결과를 await합니다), `Promise.resolve()`, 배열이나 `array.map(...)`에 대한 `Promise.all()`. Promise는 V8의 작업 순서를 따르는 마이크로태스크 큐에서 실행되므로, `await`에서 엇갈리는 비동기 호출은 Node에서와 똑같이 엇갈립니다(갱신을 잃든 잃지 않든). `await` 전이든 뒤든 거부(rejection)는 Nest의 예외 응답이 됩니다. <span class="nu-since">0.1.0(M3a)부터</span>
- realm lock은 Node의 이벤트 루프가 I/O를 기다리지 않는 코드에 하듯 요청의 실행 전체를, 모든 `await`까지 포함해 감쌉니다. 다른 연결의 요청은 절대 섞여 실행되지 않습니다. [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#the-realm-lock-and-await)를 참고하세요. <span class="nu-since">0.1.0(M3a)부터</span>
- 코어에서: `await new Promise(resolve => setTimeout(resolve, ms))`. Node의 이벤트 루프처럼 그동안 다른 요청이 실행되는 실제 타이머입니다. <span class="nu-since">0.1.0(M5)부터</span>
- Promise는 await하거나, 반환하거나, `Promise.all`/`Promise.resolve`에 넘겨야 합니다. `.then()`, `new Promise()`(M5의 타이머 형태 외), `Promise.race()` 등, 비동기 콜백, `for await`는 `NU0004`로 빌드를 실패시킵니다. (0.6.0, M12부터 `Promise.allSettled()`와 `Promise.race()`는 지원됩니다. [표준 라이브러리](#standard-library)를 참고하세요.) <span class="nu-since">0.1.0(M3a)부터</span>

### Node의 타이머 {#timers}

- **콜백을 받는 `setTimeout()`과 `setInterval()`**(`timers`): 그 자리에 쓴 화살표 함수(`async`도 되고, 매개변수는 많아야 하나이며 `undefined`를 받습니다), 그리고 어느 종류든 받는 `clearTimeout()`/`clearInterval()`(`undefined`나 숫자에는 아무것도 하지 않습니다). 이들이 돌려주는 `Timeout`은 필드나 변수에 두고 `===`, `!==`로 비교할 수 있으며, Node 26처럼 `ref()`, `unref()`, `hasRef()`, `refresh()`, `close()`가 있습니다. Node의 규칙을 따릅니다. 지연 시간은 Node 26의 `Timeout`처럼 바꾸고 `TimeoutOverflowWarning`, `TimeoutNegativeWarning`, `TimeoutNaNWarning`도 씁니다. 타이머는 그 지연 시간을 밀리초 단위로 잘라 기다리며(`1.9`는 1 ms 타이머), 지연 시간마다 먼저 넣은 것이 먼저 나오는 목록에 둡니다. 때가 된 타이머는 만료 순서, 다음으로 만든 순서로 실행됩니다. interval은 한 번 실행한 뒤 자기 콜백이 만든 같은 지연 시간의 타이머 뒤에 다시 예약되고, 자기 콜백에서 clear하면 멈춥니다. `refresh()`는 대기 중인 타이머를 다시 시작하고, 이미 실행된 timeout을 한 번 더 실행합니다. 타이머 전역은 선언으로 찾으므로, `@types/node`가 `timers` 모듈(24.x까지)에 선언하든 `web-globals/timers.d.ts`(25.x, 26.x)에 선언하든 같습니다. <span class="nu-since">0.14.0(M17b)부터</span>
- **콜백은 나중에, 읽는 변수의 복사본 위에서 실행됩니다.** 복사본은 콜백을 만들 때 뜹니다. 콜백은 함수가 다시 대입하지 않는 것(상수, 매개변수, `for...of`의 상수, `this`와 그 필드)만 읽을 수 있고 그런 변수에 대입할 수 없습니다. 필드(`this.count += 1`)는 V8처럼 공유됩니다. 자기 선언이 값을 갖기 전에 콜백이 읽는 변수(`const t = setInterval(() => clearInterval(t), 100)`), 다시 대입하는 지역 변수, `for (let i ...)` 루프 변수는 위치가 표시된 `NU0004`이며, 첫 번째 메시지는 값을 대신 어디에 둘지(필드) 알려 줍니다. <span class="nu-since">0.14.0(M17b)부터</span>
- **타이머 콜백 밖으로 나온 throw나 거부(rejection)는 Node처럼 상태 1로 프로세스를 끝냅니다.** 동기 throw는 곧바로, `async` 콜백의 거부는 그 마이크로태스크가 다 실행된 뒤입니다. 오류는 `util.inspect`가 출력하는 대로 쓰며, Node가 그 앞뒤에 쓰는 소스 줄, 캐럿, V8 프레임은 쓰지 않습니다([알려진 차이](./compatibility#behavior-that-is-not-reproduced)). <span class="nu-since">0.14.0(M17b)부터</span>

계속 거부하며, 각각 쓴 자리에서 알려 줍니다: 지연 시간 뒤의 인자(`setTimeout(fn, ms, arg)`), 그 자리에 쓴 화살표 함수가 아닌 콜백(메서드 참조, 지역 함수, 문자열), `setImmediate()`와 `queueMicrotask()`, 숫자나 문자열로 쓰거나, 객체나 배열 안에 든 채로라도 출력하거나 `JSON.stringify()`에 넘기거나 라우트에서 돌려준 `Timeout`(Node의 async id와 내부 필드). <span class="nu-since">0.14.0(M17b)부터</span>

### Server-sent events {#sse}

- **`@Sse(path)`**(`sse`, `sse-values`, `sample-28-sse`): 핸들러가 RxJS의 `interval(ms)`, `timer(ms)`, `of(...values)`, `from(value)`, `EMPTY`로 만든 Observable을 반환하거나 그것으로 resolve하는 GET 라우트입니다. `map`, `filter`, `take`, `tap`을 `pipe`로 붙일 수 있고(콜백마다 RxJS 7.8처럼 값과 그 연산자 자신의 인덱스를 받습니다), 가드, 파이프, `@HttpCode()`, `@Header()`는 다른 라우트와 같습니다. 스트림은 RxJS의 async 스케줄러처럼 Node의 타이머 위에서 돕니다. 클라이언트마다 `setInterval()` 하나를 Nest가 구독할 때 만들고, 스트림이 끝날 때 지웁니다. <span class="nu-since">0.16.0(M20)부터</span>
- **Nest의 이벤트 스트림을 바이트 단위로**: 상태와 그 전에 설정된 헤더(`X-Powered-By`, `@Header()`)를 Node의 순서로, 이어서 Nest의 `Content-Type: text/event-stream`, `Connection: keep-alive`, `Cache-Control`, `Pragma`, `Expires`, `X-Accel-Buffering`을 첫 이벤트나 0 ms 타이머 중 먼저 오는 쪽에서 보내고, 첫 `\n`이 뒤따릅니다. 값마다 메시지 하나(객체가 아닌 값은 `{ data: value }`, 문자열이 아닌 `data`는 JSON, `event:`, 클라이언트마다 세어 복사본에 붙이는 `id:`, `retry:`, `: comment` 줄, `\r\n`, `\r`, `\n`에서 나눈 여러 줄 `data:`, `event`·`id`·`retry`에서 뺀 CR과 LF)를, 24.22.0과 26.9.0부터 Node의 chunked 인코딩이 보내는 청크 그대로 씁니다. 헤더 이름과 청크 크기의 대소문자는 바이너리의 HTTP 계층이 쓰는 대로이고, 그보다 오래된 Node 릴리스는 같은 바이트를 더 많은 청크로 나눕니다([알려진 차이](./compatibility#behavior-that-is-not-reproduced)). <span class="nu-since">0.16.0(M20)부터</span>
- **스트림이 끝나는 방식**: 완료는 응답을 끝냅니다(이벤트를 하나도 보내지 않은 Observable도 헤더는 받습니다). 헤더가 나가기 전의 오류는 다른 라우트처럼 예외 필터가 응답하고, 나간 뒤의 오류는 끝나기 전에 쓰는 `error` 이벤트(HttpException의 메시지, 그 밖에는 `Internal server error`)가 되며, HttpException이 아닌 오류에는 `RouterResponseController`의 `ERROR` 줄이 남습니다. HEAD 요청은 헤더가 나가면 끝납니다. 떠난 클라이언트는 Observable의 구독을 끊으므로 interval이 지워지고, 닫힌 뒤에는 아무것도 쓰지 않습니다. <span class="nu-since">0.16.0(M20)부터</span>
- **12.x의 모든 릴리스**: `@nestjs/core` 12.1.3 전에는 스트림이 `Expire: 0`을 보내고, 없는 id를 이벤트 객체 자신에 붙이며, 이벤트 없이 완료하는 Observable은 빈 200으로 응답합니다. 12.2.0 전에는 `error` 이벤트가 어떤 오류든 그 `message`를 담고 로그를 남기지 않습니다. 모두 설치된 릴리스를 따릅니다. <span class="nu-since">0.16.0(M20)부터</span>
- **미들웨어와 CORS 뒤에서**(`sse-middleware`, `sse-cors`): 스트림의 헤드와 그 전에 응답한 오류에 `app.use()` 미들웨어(helmet, cookie-parser, 애플리케이션의 함수)와 `app.enableCors()`가 설정한 헤더가 실립니다. 0.17.2까지는 스트림의 헤드에 이 헤더가 없습니다. <span class="nu-since">0.18.0(M23)부터</span>

여전히 거부하며, 쓴 위치마다 표시합니다([진단](./diagnostics#nu0004)): `@Sse()`의 옵션, `@Sse()` 라우트의 `@Res()`, 그런 라우트의 인터셉터(메서드, 컨트롤러, 애플리케이션 수준), 그 밖의 RxJS 함수와 연산자(`Subject`, `new Observable()`, `merge`, `switchMap`, `catchError` 등), 스케줄러, `Date`를 받는 `timer()`, 배열이 아닌 것의 `from()`, 펼침 인수, 그리고 변수에 담거나 핸들러의 반환값이 아닌 곳에 넘긴 Observable. <span class="nu-since">0.16.0(M20)부터</span>

## 파이프, 가드, 인터셉터 {#pipes-guards-interceptors}

### 파이프와 `ValidationPipe` {#pipes}

- 애플리케이션의 파이프 클래스(`PipeTransform`, 동기나 비동기, 의존성 포함), 컨트롤러와 핸들러의 `@UsePipes`, 파라미터의 파이프, `app.useGlobalPipes()`와 `APP_PIPE`. Nest의 순서(전역, 클래스, 메서드, 파라미터)대로, Nest의 `ArgumentMetadata`(`type`, `data`, `metatype`)와 함께 적용됩니다. 0.18.0까지의 릴리스는 일부 파이프에 잘못된 `metatype`을 줍니다([대상과 할 일](./compatibility#pipe-metatype)). <span class="nu-since">0.1.0(M3b)부터</span>
- class-validator DTO를 쓰는 `ValidationPipe`: `IsString`, `IsInt`, `IsNumber`, `IsBoolean`, `IsNotEmpty`, `IsOptional`, `Min`, `Max`, `Length`, 그리고 옵션 `whitelist`, `forbidNonWhitelisted`, `transform`, `disableErrorMessages`, `forbidUnknownValues`, `skipMissingProperties`, `stopAtFirstError`. 400 본문은 메시지 순서까지 Nest와 같습니다. <span class="nu-since">0.1.0(M3b)부터</span>

### 가드 {#guards}

- 컨트롤러와 핸들러의 `@UseGuards`, `app.useGlobalGuards()`, `APP_GUARD`로 쓰는 가드(`CanActivate`, 동기나 비동기); `context.switchToHttp().getRequest()`(그 프로퍼티 읽기와 쓰기, 예: `request.user`); `SetMetadata` 위의 `Reflector` `get`, `getAllAndOverride`, `getAllAndMerge`, `Reflector.createDecorator()`, 샘플의 `@Roles` 같은 데코레이터 헬퍼; Nest의 403 `Forbidden resource`. <span class="nu-since">0.1.0(M3b)부터</span>

### 인터셉터 {#interceptors}

- 모든 수준의 인터셉터(`NestInterceptor`, 동기나 비동기 `intercept()`). RxJS 연산자 `map`과 `tap`을 붙인 `next.handle()`을 돌려주고, 시간 측정에 `Date.now()`를 씁니다. 순서는 Nest와 같습니다. 가드, `next.handle()` 전의 인터셉터, 파이프, 핸들러, 그 뒤의 인터셉터(안쪽부터). [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#guards-interceptors-and-pipes)를 참고하세요. <span class="nu-since">0.1.0(M3b)부터</span>
- 그 밖의 RxJS 연산자(`catchError`, `timeout`, ...), 위에 적은 것 외의 `ExecutionContext` 메서드, 그 밖의 class-validator 데코레이터와 검증 옵션은 위치가 표시된 진단으로 빌드를 실패시킵니다. <span class="nu-since">0.1.0(M3b)부터</span>

### 직렬화 {#serialization}

- class-transformer의 `@Exclude()`, `@Expose()`(필드와 getter), `@Transform()`을 쓰는 애플리케이션 엔티티 위의 `ClassSerializerInterceptor`; 애플리케이션 자체 클래스의 `new`, `Object.assign()`, `node:crypto`의 `randomUUID()`. <span class="nu-since">0.1.0(M4 quick win)부터</span>

### Standard Schema: zod와 valibot {#standard-schema}

- **`StandardSchemaValidationPipe`**: 전역 파이프(`app.useGlobalPipes()`, `APP_PIPE`), 컨트롤러와 핸들러의 `@UsePipes()`, 파라미터의 파이프(`@Body({ schema, pipes: [...] })`)로, 클래스 그대로 또는 `transform`, `validateCustomDecorators`, `errorHttpStatusCode`(`HttpErrorByCode`의 상태), `maxErrorMessagesLength`(숫자나 `Infinity`)를 준 `new StandardSchemaValidationPipe({ ... })`로. `@Body()`, `@Query()`, `@Param()`의 `schema` 옵션(`@Body({ schema })`, `@Body('key', { schema })`); 스키마가 없는 파라미터는 검증하지 않습니다. Nest의 `stripProtoKeys` 다음 스키마의 결과: `transform`이면 검증된 값(모르는 키는 빠짐), 아니면 이슈마다 `path: message` 메시지 하나를 담은 Nest의 400(또는 고른 상태)이고, 메시지는 `maxErrorMessagesLength` 글자 뒤에서 잘리며 `Further validation errors were omitted`로 끝납니다. <span class="nu-since">0.17.0(M21)부터</span>
- **`StandardSchemaSerializerInterceptor`**: 모든 수준에서, 클래스 그대로 또는 `new StandardSchemaSerializerInterceptor(app.get(Reflector), { schema })`로, 핸들러의 `@SerializeOptions({ schema })`, 없으면 컨트롤러의 것, 없으면 인터셉터 자신의 스키마로: null이 아닌 객체는 스키마의 값이 되고, 배열은 항목마다, 그 밖의 값은 그대로 지나갑니다. 스키마가 거부하는 값은 Nest의 500과 그 로그 줄(`Serialization failed: ...`)입니다. <span class="nu-since">0.17.0(M21)부터</span>
- **zod 4**(`>=4.6.7 <5.0.0`, `import { z } from 'zod'`): `z.object()`(모르는 키는 제거), `z.string()`, `z.number()`, `z.boolean()`, `z.array()`, `z.enum([...])`, `z.literal()`, 그리고 `.int()`, `.min(n)`, `.max(n)`(숫자; 문자열과 배열은 길이, 문자열은 코드 포인트 단위), `.optional()`, `.nullable()`, zod의 영어 메시지와 zod 순서의 모든 이슈. **valibot 1**(`>=1.5.0 <2.0.0`): `v.object()`(valibot처럼 배열도 객체로 받음), `v.string()`, `v.number()`, `v.pipe(schema, v.transform((input) => ...), ...)`, 화살표 함수는 애플리케이션 코드로 컴파일, valibot의 메시지(`Invalid key: Expected "id" but received undefined`, valibot이 찍는 대로의 받은 값). <span class="nu-since">0.17.0(M21)부터</span>
- 스키마는 애플리케이션을 빌드할 때, 옵션이 가리키는 최상위 `const`에서 읽습니다(어느 파일이든; shape의 값은 다른 스키마 `const`를 가리킬 수 있음). 그 밖의 것은 위치가 있는 진단입니다([NU0010](./diagnostics#nu0010)): 다른 빌더와 메서드(`z.coerce.string()`, `z.iso.date()`), `?.`, `z['string']()`, 펼친 인수, 패키지 자신의 네임스페이스가 아닌 것에서 부른 함수(`typeof v`로 캐스트한 객체의 `q.string()`), 사용자 메시지, `z.config()`와 valibot의 전역 설정, 코드로 만든 스키마, 모든 객체가 상속하는 키(`toString`), `exceptionFactory`, `validateOptions`, `@SerializeOptions()` 안의 class-transformer 옵션; 핸들러 코드의 `.parse()`와 `.safeParse()`는 라이브러리 호출로서 계속 거부됩니다. 12.x 릴리스 사이의 차이는 설치된 릴리스가 응답하는 대로 재현합니다([버전 하한](#floors)). <span class="nu-since">0.17.0(M21)부터</span>

## 부트스트랩: `main.ts`와 Express {#bootstrap}

### `NestFactory.create()`와 그 옵션 {#create-options}

- `NestFactory.create(AppModule)`과 `app.listen(port)`로 된 부트스트랩. 포트는 숫자나 `process.env.NAME ?? number`(또는 `||`). <span class="nu-since">0.1.0(M0)부터</span>
- `NestFactory.create(AppModule, options)`는 옵션 하나하나를 읽습니다. `instrument`, 그리고 Nest의 기본값으로 준 Nest의 옵션(`abortOnError: true`, `autoFlushLogs: true`, `bodyParser: true`, `bufferLogs: false`, `cors: false`, `forceCloseConnections: false`, `preview: false`, `rawBody: false`, `return503OnClosing: false`, `snapshot: false`)은 아무것도 바꾸지 않습니다. 그 밖의 값, `logger`, `httpsOptions`, 알 수 없는 옵션, 두 번째 인자로 준 HTTP 어댑터는 그 옵션 위치에서 각자의 이유와 함께 `NU0006`입니다([진단 코드](./diagnostics#nu0006)). 0.3.0부터 `abortOnError`, `bufferLogs`, `cors`, `logger`는 더 많은 값을 받습니다(아래). 두 번째 인자로 `new ExpressAdapter()`는 0.9.0(M15)부터, `new FastifyAdapter()`는 0.18.0([M23](#fastify))부터 받습니다. <span class="nu-since">0.2.0(M9)부터</span>
- **create 옵션**: 두 값 모두 받는 `abortOnError`와 `bufferLogs`; 리터럴과 `const`로 빌드할 때 계산하는 전역 접두사. <span class="nu-since">0.3.0(M9)부터</span>
- **`forceCloseConnections: true`**: 애플리케이션이 닫힐 때(`onModuleDestroy()`와 `beforeApplicationShutdown()` 뒤) 서버를 닫기 전에, 바쁘든 아니든 열린 연결을 모두 끊습니다. 그래서 클라이언트가 아직 이벤트 스트림을 읽는 중에도 시그널이 프로세스를 끝냅니다(`difftest/shutdown.mjs`). <span class="nu-since">0.16.0(M20)부터</span>

### `bootstrap()`을 쓰는 방식 {#how-bootstrap-is-written}

- **`bootstrap()`을 쓰고 호출하는 방식**: `async function`이나 async 화살표 함수의 `const`, export하거나 애플리케이션의 다른 파일에서 import한 것; `bootstrap();`, `void bootstrap();`, ES 모듈의 `await bootstrap();`, 그리고 `bootstrap().catch(handler)`. 그 핸들러는 `console` 줄(`console.error`, `console.log`, ...)과 오류를 읽지 않는 `Logger` 줄을 쓸 수 있고(그 메시지와 스택은 Node의 텍스트이므로 읽으면 NU0006), `process.exitCode`를 설정할 수 있으며, `process.exit()`이나 `process.exit(n)`으로 끝납니다. 그러면 실패한 시작(훅이 던짐, 잘못되거나 이미 쓰는 포트, 해석되지 않는 호스트, `listen()` 뒤의 throw)은 Node처럼 그 상태로 종료합니다. <span class="nu-since">0.3.0(M9)부터</span>
- **문장**: 엔트리 파일, 부트스트랩의 파일, 그 함수 안에서 리터럴, `process.env` 읽기, 그것들로 된 표현식, 그것들의 배열을 담은 `const`. <span class="nu-since">0.3.0(M9)부터</span>
- **포트와 호스트**: `app.listen(port, host)`. 포트는 숫자, `process.env.X ?? n`(또는 `||`), 그것의 `Number(...)`나 `parseInt(..., 10)`, 그것을 담은 `const`, `ConfigService`의 값(`get('PORT')`, `get<number>('PORT') || 3000`, `getOrThrow('app.port', { infer: true })`)이며, 문자열과 범위를 벗어난 포트에는 Node의 `server.listen()` 규칙을 따릅니다. 호스트는 문자열, `const`, `process.env.X`(단독, `??`, `||`), `ConfigService` 값. `await app.getUrl()`은 Nest와 같습니다(`0.0.0.0`은 `127.0.0.1`, `::`는 `[::1]`이 됨). <span class="nu-since">0.3.0(M9)부터</span>
- **`app.get()`**: `get`과 `getOrThrow`(중첩 키, 기본값, `{ infer: true }`)를 쓰는 `app.get(ConfigService)`(`app.get<ConfigService<E, true>>(...)`와 `app.get(ConfigService<E>)`도), 그리고 애플리케이션이 제공하는 클래스의 `app.get(SomeProvider)`. 컨트롤러가 받는 인스턴스에서 그 동기 메서드를 호출합니다. <span class="nu-since">0.3.0(M9)부터</span>
- **그 자리에서 부르는 메서드**(`bootstrap-top-level`, `fastify-top-level`): 부트스트랩 어디서든 `app.listen(app.get(ConfigService).get('PORT'))`, `app.get(X).method()`, `(await app.resolve(X)).method()`. `app.get(X)`는 `===`로 비교하거나 조건으로 쓸 수도 있습니다. 인스턴스에서 읽는 속성(`app.get(X).name`, `const { name } = app.get(X)`)이나 다른 곳에 넘기는 인스턴스는 위치가 표시된 `NU0006`입니다. 0.17.2는 그중 일부를 빌드하고 다르게 응답합니다. <span class="nu-since">0.18.0(M23)부터</span>
- **부트스트랩 함수 없이**(`bootstrap-top-level`, `fastify-top-level`): ES 모듈인 엔트리 파일의 최상위에 쓴 `const app = await NestFactory.create(...)`. 뒤따르는 문장은 Node의 순서로 실행됩니다. `app`과 그 뒤에 계산한 값은 그 파일 자신의 문장만 읽을 수 있습니다. <span class="nu-since">0.18.0(M23)부터</span>
- **CORS**: `cors` 미들웨어(2.8.6) 자체의 의미로 동작하는 `app.enableCors()`, `app.enableCors(options)`, `NestFactory.create()`의 `cors` 옵션: `'*'`, 문자열, `true`, 문자열 배열인 `origin`, `methods`, `allowedHeaders`/`headers`, `exposedHeaders`, `credentials`, `maxAge`, `preflightContinue`, `optionsSuccessStatus`. <span class="nu-since">0.3.0(M9)부터</span>
- 부트스트랩에서 `await app.listen()` 뒤의 문장, 예: ``console.log(`Application is running on: ${await app.getUrl()}`)``. <span class="nu-since">0.1.0(M3b)부터</span>

### 전역 접두사, 종료 훅, `module.hot` {#prefix-shutdown-hot}

- Nest의 경로 결합과 제외 규칙(경로와 `{ path, method }`, path-to-regexp 8 문법, 레거시 `*` 변환)을 따르는 `app.setGlobalPrefix(prefix, { exclude })`. 일치하지 않는 요청은 실제 앱처럼 접두사 아래에서는 Nest의 JSON 404를, 그 밖에서는 Express의 HTML 404 페이지를 받습니다. <span class="nu-since">0.1.0(M4 quick win)부터</span>
- **설치된 릴리스의 404**: `@nestjs/platform-express` 12.0.2 전에는 앞에 슬래시 없이 쓴 접두사(`'api'`) 아래에서, `@nestjs/core`와 `@nestjs/platform-express` 12.1.3 전에는 어떤 라우트와도 맞지 않는 제외 경로에서, 실제 앱처럼 Express의 HTML 404를 받습니다([버전 하한](#floors)). <span class="nu-since">0.13.0(M18)부터</span>
- `app.enableShutdownHooks()`: `SIGTERM`, `SIGINT`, ...를 받으면 앱은 `onModuleDestroy`, `beforeApplicationShutdown(signal)`을 실행하고, 서버를 닫고, `onApplicationShutdown(signal)`을 Nest의 순서대로 실행한 뒤 그 시그널로 종료됩니다(Unix). <span class="nu-since">0.1.0(M4 quick win)부터</span>
- **종료하는 동안의 요청**(`shutdown-answers`): `onModuleDestroy`와 `beforeApplicationShutdown`이 실행되는 동안 애플리케이션은 열린 연결과 새 연결에 계속 응답합니다. `@nestjs/platform-express` 12.7.0 이상에서는 이벤트 스트림을 제외하고 시그널 뒤의 모든 응답에 `Connection: close`가 붙고 그 연결이 끝납니다. 그보다 오래된 릴리스에서는 그동안 연결이 열려 있습니다. 모두 설치된 릴리스를 따릅니다([알려진 차이](./compatibility#behavior-that-is-not-reproduced)). <span class="nu-since">0.18.0(M23)부터</span>
- `listen` 뒤의 webpack `if (module.hot) { ... }`는 일반 Node에서와 똑같이 동작합니다. CommonJS에서는 건너뛰고, ES 모듈에서는 프로세스를 끝내는 `ReferenceError`가 됩니다. <span class="nu-since">0.1.0(M4 quick win)부터</span>

### 애플리케이션 코드로서의 부트스트랩 {#bootstrap-as-code}

- **코드로서의 부트스트랩**(`bootstrap-code`): 엔트리 파일의 문장은 하나의 async 함수이고, `bootstrap()`과 그것이 호출하는 함수(어느 파일에 있든)는 보통의 함수이며, `NestFactory.create()`와 `app`의 메서드는 코드가 호출하는 자리에서 실행되는 바이너리의 연산입니다. `app`을 받는 헬퍼(`setupApp(app)`), 그것을 돌려주는 `createApp()`, `try`에서 대입하는 `let app`, `if`, 반복문과 구조 분해, `bootstrap()` 전의 호출, `require.main === module`, `bootstrap().then(() => ...)`, `new ExpressAdapter()`, 어떤 값이든 받는 `app.listen(port, host, callback)`, 시작할 때 계산한 옵션의 `enableCors(options)`. 라우트를 정하는 것(`useGlobal*()`, `setGlobalPrefix()`, `enableShutdownHooks()`)은 여전히 바이너리를 빌드할 때 고정됩니다. 그런 호출은 각각 소스 순서대로 `listen()` 전에 정확히 한 번 실행돼야 하며, 그렇지 않으면 그 호출을 지목하며 시작이 실패합니다. <span class="nu-since">0.9.0(M15)부터</span>

### Express의 계층 {#express-layer}

- **Express의 계층**(`express-settings`, `express-defaults`): `trust proxy`(proxy-addr 2.0.8 포팅), `x-powered-by`, `etag`, `query parser`의 `app.set()`, `enable()`, `disable()`(`app.getHttpAdapter().getInstance()`에서도); `@Ip()`, `req.ip`, `req.ips`, `req.protocol`, `req.secure`, `req.hostname`; `bodyParser: false`, `rawBody: true`, `app.useBodyParser()`, body-parser 2의 옵션을 쓰는 `app.use([path, ]json|urlencoded|text|raw(options))`; `app.useStaticAssets(path, options)`. 호출 순서대로, `init()`이 더하는 것보다 먼저 마운트됩니다. <span class="nu-since">0.9.0(M15)부터</span>

### Fastify 위의 Nest {#fastify}

- **`new FastifyAdapter()`**(`sample-10-fastify`, `fastify-edge`, `fastify-prefix`): 어댑터의 기본값을 쓰는 `NestFactory.create<NestFastifyApplication>(AppModule, new FastifyAdapter())`, Nest 12.6.2부터. 경로는 find-my-way처럼 맞추고(대소문자와 끝의 슬래시를 구분) Fastify 자체의 `400`과 `414`로 응답합니다. JSON, 폼, 텍스트 본문은 1 MiB까지이고 넘으면 `413`, 다른 content type은 `415`입니다. 헤더는 `reply.send()`가 설정하는 것이며 `X-Powered-By`와 `ETag`는 없습니다. 가드, 인터셉터, `@Req()`는 Fastify의 요청을 받습니다. `app.listen(port)`는 `localhost`에서만 listen하므로 컨테이너에는 `app.listen(port, '0.0.0.0')`이 필요합니다. <span class="nu-since">0.18.0(M23)부터</span>
- **정적 파일과 뷰**(`sample-17-mvc-fastify`, `fastify-static`, `fastify-views`, `fastify-views-production`): @fastify/static이 제공하는 그대로의 `app.useStaticAssets({ root, prefix })`, 그리고 @fastify/view가 렌더링하는 그대로의 `app.setViewEngine({ engine: { handlebars }, templates })`와 `@Render('name')`. [템플릿](#views)은 Express에서 지원하는 것과 같고 기본 레이아웃은 없습니다. <span class="nu-since">0.18.0(M23)부터</span>
- **애플리케이션의 나머지**는 Express에서처럼 읽습니다. 모듈, 파이프, 가드, 인터셉터, `@nestjs/config`, `@nestjs/jwt`, `@nestjs/schedule`, TypeORM, Prisma 등입니다([목록과 버전](./packages#nestjs-platform-fastify)). Express가 응답하는 방식으로만 재현한 것은 거기서 위치가 표시된 진단입니다. `@Res()`, `@Sse()`, 미들웨어, CORS, 플러그인, `enableShutdownHooks()`, 업로드, Swagger 설정, 그리고 `@nestjs/throttler`와 `@nestjs/passport` 같은 패키지입니다([진단](./diagnostics#nu0006)). <span class="nu-since">0.18.0(M23)부터</span>

### 서버 사이드 뷰 {#views}

- **`app.setBaseViewsDir(path)`**: 애플리케이션을 빌드할 때 알 수 있는 경로(`join(__dirname, '..', 'views')`, 작업 디렉터리 기준 문자열)나 순서대로 찾는 경로 배열. 없으면 Express의 기본값인 작업 디렉터리의 `views`. **`app.setViewEngine('hbs')`**. 없으면 Express가 뷰 이름의 확장자에서 엔진을 정하고(`@Render('page.hbs')`), 확장자가 없는 이름은 위치가 있는 진단입니다. <span class="nu-since">0.17.0(M22)부터</span>
- 라우트의 **`@Render('name')`**: 동기·비동기 핸들러, 인터셉터, `@HttpCode()`, `@Header()`와 함께. 핸들러가 돌려주는 값이 뷰의 데이터이고, HTML은 Express가 보내는 그대로 나갑니다(`Content-Type`, `ETag`, `304`, `HEAD`). 뷰는 Express처럼 찾습니다(`name.hbs`, `name/index.hbs`, 확장자를 붙인 이름). 없는 뷰는 `Failed to lookup view` 로그 줄과 함께 Nest의 500입니다. 레이아웃은 hbs의 것입니다: 데이터의 `layout`(이름 또는 `false`), 없으면 뷰 디렉터리의 `layout.hbs`이고, 뷰는 <code v-pre>{{{body}}}</code>가 됩니다. <span class="nu-since">0.17.0(M22)부터</span>
- **템플릿**: 텍스트, 주석, <code v-pre>{{path}}</code>(Handlebars가 이스케이프하는 그대로), <code v-pre>{{{path}}}</code>와 <code v-pre>{{&amp;path}}</code>, <code v-pre>{{else}}</code>, <code v-pre>{{else if path}}</code>, <code v-pre>{{^}}</code>를 쓰는 <code v-pre>{{#if path}}</code>, <code v-pre>{{#unless path}}</code>, <code v-pre>{{#each path}}</code>, `@index`, `@key`, `@first`, `@last`, `this`, `../path`, `[아무 이름]`, `~`. 공백 규칙과 모든 값의 출력은 Handlebars와 같습니다. 파셜, 사용자 헬퍼, 헬퍼 인자, <code v-pre>{{#with}}</code>, <code v-pre>{{lookup}}</code>, 블록 파라미터, 데코레이터, raw 블록은 `.hbs` 파일 안의 위치가 있는 진단입니다([NU0010](./diagnostics#nu0010)). 라우트가 가리키는 뷰와 그 기본 레이아웃을 검사합니다. <span class="nu-since">0.17.0(M22)부터</span>
- **뷰는 애플리케이션이 실행되는 동안 읽는 파일**입니다. 정적 파일처럼 뷰 디렉터리를 바이너리 옆에 함께 배포하세요. 빌드 없이 템플릿을 바꿀 수 있고, `NODE_ENV=production`에서는 Express처럼 처음 렌더링한 것을 유지합니다. 부분 집합 밖으로 바뀐 템플릿은 500으로 응답하고 이유를 로그에 씁니다([알려진 차이](./compatibility#requests-the-binary-answers-with-a-500)). <span class="nu-since">0.17.0(M22)부터</span>

### 애플리케이션 미들웨어, helmet, cookie-parser {#middleware}

- **애플리케이션 미들웨어**(`middleware`): 애플리케이션 함수의 `app.use([path, ]fn)`(`(req, res, next)`와 `(err, req, res, next)`, `async`도, `next()`는 마지막에). 라우트가 나중에 받는 요청 객체와, 그 뒤의 모든 응답에 설정하는 헤더를 함께 씁니다. helmet 8은 애플리케이션을 빌드할 때 그 리터럴 옵션으로 실행해 요청마다 재생하고, cookie-parser 1.4는 포팅했으며(쿠키, 서명된 쿠키, `j:` 쿠키) 생성한 헤더 4,000개로 Node와 비교했습니다. <span class="nu-since">0.9.0(M15)부터</span>
- 라우트 뒤의 Express 미들웨어는 Express의 오류 흐름과 Nest의 오류 핸들러를 갖춘 런타임 확장 지점(`middleware.rs`)입니다. 패키지의 서비스, 인터셉터, 데코레이터는 컨테이너의 확장 지점입니다. <span class="nu-since">0.1.0(M5)부터</span>

### Nest의 ExceptionsZone {#exceptions-zone}

- **ExceptionsZone**(`zone-abort`, `zone-rethrow`, `zone-abort-plain`, `zone-rethrow-plain`, `zone-load`): `NestFactory.create()`에서 던지는 생성자나 팩토리, 그리고 던지는 애플리케이션의 동기 메서드(`app.set()`, `useBodyParser()`, ...)는 Nest처럼 시작을 끝냅니다. 기본 `abortOnError`에서는 상태 1로, 버퍼된 로그 줄을 비우고, `create()`를 감싼 `catch`도 `.catch()` 핸들러도 실행하지 않습니다. `abortOnError: false`에서는 오류가 애플리케이션의 `catch`에 도달합니다. 파일을 로드하는 동안의 throw는 1로 종료합니다. `abortOnError: false`에서 바이너리가 시작할 때 거부할 호출을 감싼 `try`는 `NU0006`입니다. <span class="nu-since">0.10.0(M16)부터</span>

### 독립 실행형 애플리케이션 컨텍스트 {#standalone-context}

- **`NestFactory.createApplicationContext(AppModule, options)`**(`sample-18-context`, `context`, `context-rethrow`): 공식 샘플 `18-context`와 실제 앱의 스크립트, 워커가 만드는, HTTP 서버가 없는 Nest 애플리케이션입니다. 빌드는 이를 따로 된 종류의 create로 읽습니다. 모듈, 인스턴스, `onModuleInit`/`onApplicationBootstrap`이 Nest의 `init()`처럼 호출 자리에서 실행되고, 아무것도 listen하지 않습니다. 옵션은 `logger`(레벨, `true`, `false`), `bufferLogs`, `abortOnError`와 Nest의 기본값 `autoFlushLogs: true`, `preview: false`, `snapshot: false`를 받습니다. 프로세스는 Node처럼 끝납니다. 부트스트랩이 끝나고 루프를 살려 두는 타이머가 남지 않으면 종료합니다(`unref()`한 타이머는 살려 두지 않습니다). <span class="nu-since">0.16.0(M19)부터</span>
- **`get()`과 `select()`**: 클래스 프로바이더나 `ConfigService`의 `app.get(Class)`, 프로바이더가 `useValue`나 `useFactory`인 문자열 토큰의 `app.get('TOKEN')`(문자열, 또는 그것을 담은 `const`). 모듈이 가져오는 모듈 클래스, 또는 `imports`가 담는 동적 모듈을 담은 `const`의 `app.select(Module)`(Nest는 동적 모듈을 그 객체로 찾습니다), 그리고 그 반환값에 대한 `get()`/`select()`. 선택된 컨텍스트에서의 `{ strict: true }`, 그리고 루트 컨텍스트에서의 `{ strict: true }`. 루트 컨텍스트의 모듈은 Nest 자신의 `InternalCoreModule`이라, Nest처럼 거기서는 애플리케이션의 프로바이더를 찾지 못합니다. 어느 모듈도 제공하지 않는 토큰은 Nest의 `UnknownElementException`(`Nest could not find X element (this provider does not exist in the current context)`), 컨테이너에 없는 모듈은 `UnknownModuleException`이며, 호출이 실행될 때 던져집니다. 루트 컨텍스트에서는 Nest의 ExceptionsZone 안에서(상태 1, `abortOnError: false`에서는 다시 던짐), 선택된 컨텍스트에서는 그 밖에서(처리되지 않은 rejection). 의존성 트리가 정적인 프로바이더의 `await app.resolve(Class)`. <span class="nu-since">0.16.0(M19)부터</span>
- **`init()`, `close()`, 로거**: `await app.init()`은 컨텍스트를 다시 돌려줍니다(훅은 만들 때 실행되었습니다). `await app.close()`나 `return app.close()`는 `onModuleDestroy()`, `beforeApplicationShutdown()`, `onApplicationShutdown()`을 Nest의 순서로, 시그널 `undefined`로 실행하며, 호출할 때마다 다시 실행합니다. 컨텍스트에서는 `bufferLogs`가 보관한 줄을 비우는 `useLogger()`, 그리고 `flushLogs()`. `init()`에서 훅이 던지면 `createApplicationContext()`가 reject되며, 버퍼된 줄은 릴리스마다 그렇듯 `@nestjs/core` 12.1.3부터는 비우고 그 전에는 버립니다. <span class="nu-since">0.16.0(M19)부터</span>
- **던지거나 reject하는 종료 훅**은 Nest처럼 `Logger.error(error, error.stack)`(오류와 그 스택, V8의 프레임 없이)로 기록하고 종료를 계속합니다. `app.close()`에서도, `enableShutdownHooks()` 뒤의 시그널에서도 같습니다. 전에는 바이너리 자신의 줄을 썼습니다. <span class="nu-since">0.16.0(M19)부터</span>

여전히 쓰인 자리에서 거부합니다([진단](./diagnostics#nu0006)): `select(module, options)`, `get(token, { each: true })`, 그 자리에 쓰지 않은 `get()`의 옵션이나 `true`도 `false`도 아닌 `strict`, 빌드가 어느 컨텍스트에서 실행되는지 알 수 없는 `{ strict: true }`, 모듈 클래스나 프로바이더가 클래스나 별칭인 문자열 토큰의 `get()`, 선택된 컨텍스트에서의 `init()`, `useLogger()`, `flushLogs()`, `close()`, 컨텍스트에서의 `enableShutdownHooks()`, promise를 보관하거나 읽는 `close()`, HTTP 옵션, `instrument`, `forceConsole`, 두 번째 컨텍스트, 루트로 준 모듈 메타데이터나 패키지의 모듈, 그리고 HTTP 애플리케이션인데 `INestApplicationContext` 타입으로 받은 값을 통한 `init()`/`close()`. <span class="nu-since">0.16.0(M19)부터</span>

### 프로젝트와 그 tsconfig {#project}

- **프로젝트**: tsconfig와 엔트리 파일은 `nest build`와 `nest start`가 고르는 방식으로 고릅니다(`tsConfigPath`, 솔루션 형태 tsconfig가 참조하는 프로젝트, 빌드 출력에서 되짚은 엔트리, Nest 모노레포 프로젝트; [NU0008](./diagnostics#nu0008)). TypeScript 5를 설치한 앱은 그 tsconfig를 TypeScript 5의 기본값과 규칙으로 읽습니다([NU0000](./diagnostics#nu0000)). <span class="nu-since">0.3.0(M9)부터</span>

### 여전히 거부하는 것 {#bootstrap-refused}

Express의 것이 아닌 HTTP 어댑터(0.18.0(M23)부터는 [Fastify의 것](#fastify)도 아닌 어댑터), `process.argv`와 `process.on()`, Sentry와 OpenTelemetry 설정, compression, express-rate-limit, pino와 morgan 미들웨어, 시작할 때 계산하는 전역 접두사, `query parser` `'extended'`, `logger` 옵션으로 준 로거 객체, 예외 필터와 버전 관리는 각자의 이유와 함께 위치가 표시된 진단으로 남습니다. <span class="nu-since">0.9.0(M15)부터</span>

## 로깅 {#logging}

### `console`과 Nest의 `Logger` {#console-and-logger}

- Node의 `util.format`과 `util.inspect` 포맷을 따르는 `console.log`/`info`/`debug`(stdout)와 `console.error`/`warn`(stderr). <span class="nu-since">0.1.0(M3a)부터</span>
- **Nest의 `Logger`**: 엔트리 파일이나 부트스트랩의 `new Logger()`와 `new Logger(context)`, 그 `log`/`error`/`warn`/`debug`/`verbose`/`fatal` 줄과 static `Logger.*` 줄. 인자는 `ConsoleLogger`가 읽는 방식대로 읽습니다. `logger` 옵션(레벨 배열, `true`, `false`), `bufferLogs: true`(`init()`, `app.flushLogs()`, `Logger.flush()`가 비움), `app.useLogger(false | levels | new Logger(ctx))`, `NEST_LOG_LEVEL`. 줄은 바이너리의 형식으로 stderr에 나갑니다([알려진 차이](./compatibility#behavior-that-is-not-reproduced)). <span class="nu-since">0.3.0(M9)부터</span>
- **설치된 `@nestjs/common`이 실행하는 대로의 `Logger`**: 12.1.1 전에는 `fatal`을 `log`처럼 읽고, `NEST_LOG_LEVEL`을 무시하며, 각 `Logger`가 첫 호출 때의 레벨을 유지합니다. 12.2.0 전에는 `error(message, stack)`를 예전 규칙으로 읽습니다. `bufferLogs`에서는 시작이 실패할 때 줄을 비우는지 여부도 `@nestjs/core` 12.1.1과 12.1.3 전의 동작을 따릅니다([버전 하한](#floors)). <span class="nu-since">0.13.0(M18)부터</span>
- **프로바이더의 `Logger`**(`logger-providers`, `difftest/logs.mjs`): 프로바이더나 컨트롤러의 필드 `logger = new Logger(X.name)`(또는 리터럴, `const`, 인자 없음, `{ timestamp }`)과, 문자열·숫자·불리언·`null`·`undefined` 타입 인자를 받는 그 `log`/`error`/`warn`/`debug`/`verbose`/`fatal` 줄. 부트스트랩과 같은 로거를 거칩니다. <span class="nu-since">0.4.0(M10)부터</span>
- **애플리케이션 자체의 로거**(`bootstrap-app-logger`, `-routes`): `app.useLogger(app.get(AppLogger))`나 `await app.resolve(AppLogger)`. 그러면 Nest의 `Logger`가 `@nestjs/common`처럼 그 메서드를 호출하며, Nest 자체의 시작 줄(`NestFactory`, `InstanceLoader`, `RoutesResolver`, `RouterExplorer`, `NestApplication`)도 포함되고, 모듈 하나인 애플리케이션에서는 `bufferLogs`에서 재생하는 것도 됩니다. <span class="nu-since">0.9.0(M15)부터</span>

## 설정과 환경 {#configuration}

### `@nestjs/config`와 `process.env` {#nestjs-config}

- `@nestjs/config`: 바이너리가 시작할 때 dotenv의 파서와 `process.env`의 의미로 읽는 env 파일, 그리고 앱의 설정 팩토리 위의 `ConfigService`. <span class="nu-since">0.2.0(M9)부터</span>
- 번역된 코드의 `process.env.NAME`(과 `process.env['NAME']`): 바이너리가 시작할 때의 환경에 `@nestjs/config`가 대입한 것을 더한 것. 쓰기와 계산된 이름은 `NU0004`입니다. <span class="nu-since">0.2.0(M9)부터</span>

`ConfigModule.forRoot()`의 `validate`, multer의 `fileFilter`와 스토리지 엔진, 함수인 Swagger 옵션(`operationIdFactory`)은 위치가 표시된 진단으로 남습니다. <span class="nu-since">0.10.0(M16)부터</span>

## JavaScript 표준 라이브러리 {#standard-library}

### 문자열, 숫자, 날짜, 컬렉션, 배열, Node 내장 기능 {#stdlib-groups}

호출은 이름이 아니라 TypeScript가 호출 대상에 주는 선언으로 판별하며, V8과 Node 26이 실행하는 그대로 실행되거나 그 이름을 지목하는 위치가 표시된 `NU0004`로 빌드를 실패시킵니다(전체 목록과 거부로 남는 것은 [진단 코드](./diagnostics)에, 설계는 [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#standard-library-calls-m12)에 있습니다). 그룹마다 자체 difftest 앱이 있고 두 모드에서 확인합니다.

- **문자열, 숫자, `Math`**(`stdlib-strings`): 로케일 데이터나 정규 표현식이 필요 없는 `String.prototype` 메서드(Unicode 18.0과 final sigma를 따르는 대소문자 변환, `split`, 문자열과 `$` 패턴을 쓰는 `replace`/`replaceAll`, `padStart`, ...), 자릿수 하나하나까지 같은 `toFixed`, `toPrecision`, `toString(radix)`, `Math.round`와 그 이웃, `Number.*`, URI 함수. <span class="nu-since">0.6.0(M12)부터</span>
- **`Date`**(`stdlib-date`): 생성자, `Date.parse`(V8의 ISO 파서 포팅), `Date.UTC`, UTC getter와 setter, `toISOString`, JSON, 산술과 비교. 로컬 시간은 시간대가 UTC일 때만 정확하고, 그 밖에는 로그를 남기는 500. <span class="nu-since">0.6.0(M12)부터</span>
- **`Map`, `Set`과 순회**(`stdlib-collections`): SameValueZero 키, 삽입 순서, 컬렉션이 바뀌는 동안에도 실시간인 순회, 그 위의 `for...of`, 스프레드와 패턴, `Array.from`. <span class="nu-since">0.6.0(M12)부터</span>
- **배열, `Object`, `JSON`**(`stdlib-arrays`): 콜백(화살표나 최상위 함수)을 받는 배열 메서드, V8의 TimSort를 포팅한 `sort`/`toSorted`(비교 함수가 같은 쌍을 같은 순서로 받음), `Object.keys`/`values`/`entries`/`fromEntries`/`hasOwn`, replacer와 들여쓰기를 쓰는 `JSON.stringify`. <span class="nu-since">0.6.0(M12)부터</span>
- **Node의 내장 기능**(`stdlib-node`): `createHash`/`createHmac`(md5부터 sha512까지), `randomBytes`, `timingSafeEqual`, Node의 인코딩을 쓰는 `Buffer`, POSIX `node:path`, `URL`과 `URLSearchParams`, `process.cwd()`, `Promise.allSettled`와 `Promise.race`. <span class="nu-since">0.6.0(M12)부터</span>
- **파일과 모듈 경로**(`stdlib-node`): `fs.readFileSync(path)`(`Buffer`)와 `readFileSync(path, encoding)` 또는 `{ encoding }`(문자열). 상대 경로는 프로세스가 실행되는 디렉터리에서 읽고, 읽을 수 없는 파일은 Node에서처럼 Nest의 500입니다(로그 줄의 문구는 Node와 다릅니다: [알려진 차이](./compatibility#behavior-that-is-not-reproduced)). CommonJS 애플리케이션의 `__dirname`과 `__filename`, ES 모듈 애플리케이션의 `fileURLToPath(import.meta.url)`, `import.meta.dirname`, `import.meta.filename`은 바이너리 옆(`dist/`)에 있는 컴파일된 파일의 경로이므로, `readFileSync(join(__dirname, 'index.html'))`는 `nest build`가 그곳에 복사한 파일을 읽습니다. `@types/node` 25와 26이 선언하는 형태(`namespace path`)의 `node:path` 함수도 받습니다. <span class="nu-since">0.16.0(M20)부터</span>

정규 표현식, `Intl`과 로케일에 따라 달라지는 메서드, V8이 자체 fdlibm 포팅으로 계산하는 `Math` 함수, Node의 I/O(`node:fs`, `fetch`)는 위치가 표시된 진단으로 남습니다. <span class="nu-since">0.6.0(M12)부터</span>

## 데이터베이스 {#databases}

### Postgres와 TypeORM {#typeorm}

바이너리는 node-pg 8이 보내는 것을 보내고 node-pg의 타입 파서처럼 값을 읽는 클라이언트로 Postgres와 직접 통신하며, 런타임은 앱이 설치한 쪽에 따라 TypeORM 1.1.3이나 0.3.31이 만드는 그대로 TypeORM의 SQL을 만듭니다(설계는 [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#nestjstypeorm-and-postgres-m13)에, 전체 목록은 [진단 코드](./diagnostics#nu0010)에 있습니다). 조각마다 difftest 앱이 있어, 두 서버를 Postgres 데이터베이스 하나의 각자 사본에 대고 실행해 응답, 각자 보낸 모든 문장, 그 뒤의 테이블을 비교합니다([검증](./verification#a-database)). 두 모드 모두에서입니다.

- **모듈과 raw SQL**(`orm-typeorm-basic`, `orm-typeorm-root`): `type: 'postgres'`와 URL 또는 호스트·포트·자격 증명(빈 곳은 `PG*` 변수와 node-pg의 기본값이 채움)을 쓰는 `TypeOrmModule.forRoot()`와 `forRootAsync()`, 타입으로나 `@InjectDataSource()`로 주입한 `DataSource`, node-pg의 프로토콜 선택·결과 타입·파라미터 직렬화를 따르는 `dataSource.query(sql, parameters)`, `QueryFailedError` 텍스트, 시작 문장과 종료 시 닫는 풀. <span class="nu-since">0.7.0(M13)부터</span>
- **엔티티와 find**(`orm-typeorm-read`): `@Entity`, `@Column`과 기본 키·생성일·수정일 칼럼, `@JoinColumn`을 쓰는 `@ManyToOne`/`@OneToMany`/`@OneToOne`, `TypeOrmModule.forFeature()`, `@InjectRepository()`, 그리고 `select`, `where`(`In`, `Not`, `IsNull`, `LessThan`, `MoreThan`, `Like`, `ILike`, `Between`, `Equal`, `And`, `Or`, ...), `order`, `skip`, `take`를 쓰는 `find`, `findBy`, `findOne`, `findOneBy`, `findOneOrFail`, `findOneByOrFail`, `count`, `countBy`, `exists`, `existsBy`. <span class="nu-since">0.7.0(M13)부터</span>
- **쓰기와 마이그레이션**(`orm-typeorm-write`, `orm-typeorm-migrate`): `create`, `merge`, `save`(로드, 비교, `START TRANSACTION`, `INSERT`/`UPDATE ... RETURNING`, `COMMIT`), `insert`, `update`, `delete`; 마이그레이션 클래스와 빌드할 때 읽는 `join(__dirname, '<glob>')`을 쓰는 `migrationsRun`. <span class="nu-since">0.7.0(M13)부터</span>
- **쿼리 빌더**(`orm-typeorm-qb`): select, where 문자열과 `:name`/`:...list` 파라미터, 메인 별칭의 관계에 대한 inner·left 조인, 정렬, `skip`/`take`(조인이 있으면 TypeORM의 두 쿼리 형태), `getMany`, `getOne`, `getCount`, `getManyAndCount`, `getRawMany`, `getRawOne`을 쓰는 `createQueryBuilder()`, 그리고 빌더의 insert(`orIgnore()`), update, delete. <span class="nu-since">0.7.0(M13)부터</span>

다른 드라이버, TLS, 엔티티와 함께 로드하는 관계(`relations`, `leftJoinAndSelect`), cascade, `transaction()`, 칼럼 transformer, `DataSource.getRepository()`는 진단이나 로그를 남기는 500으로 남습니다. <span class="nu-since">0.7.0(M13)부터</span>

### Prisma 7 {#prisma}

컴파일러를 둘러싼 클라이언트의 TypeScript(쿼리 직렬화와 파라미터화, 플랜 인터프리터, adapter-pg의 변환, 데이터 매퍼, 오류)는 7.10.1에서 포팅했습니다. 그래서 `@prisma/client`, `prisma`, `@prisma/adapter-pg`는 정확히 7.10.1이어야 하고, 다른 엔진을 쓰는 Prisma 6.x와 5.x는 버전으로 거부합니다(설계와 거부한 대안은 [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#prisma-7-m14)에, 전체 목록은 [진단 코드](./diagnostics#nu0010)에 있습니다). 조각마다 데이터베이스 difftest 앱이 있고 두 모드에서 확인합니다.

- **클라이언트와 모델 조회**(`orm-prisma-read`): `super({ adapter: new PrismaPg(...) })`로 `PrismaClient`를 상속하는 애플리케이션 클래스, `$connect()`와 `$disconnect()`, 그리고 스칼라 필터, `select`, `orderBy`, `take`, `skip`을 쓰는 `findUnique`, `findFirst`(와 그 `OrThrow` 형태), `findMany`, `count`; DateTime, Json, enum, null. <span class="nu-since">0.8.0(M14)부터</span>
- **관계와 그 밖의 조회**(`orm-prisma-relations`): 어떤 깊이에서든 `include`, 중첩 `select`와 `omit`, 관계 필터(`some`, `none`, `every`, `is`), `_count`, `aggregate`, `groupBy`, `cursor`, `distinct`, Decimal과 Bytes 값. 관계는 Prisma의 플랜처럼 실행됩니다. 수준마다 문장 하나, 한 수준의 자식들은 한꺼번에. <span class="nu-since">0.8.0(M14)부터</span>
- **쓰기, 오류, raw SQL**(`orm-prisma-write`): 중첩 쓰기와 클라이언트 내부 트랜잭션을 포함한 `create`, `createMany`, `update`, `upsert`, `delete`와 그 `Many`/`AndReturn` 형태, 그 값 생성기(`now()`, `@updatedAt`, `uuid()`, `cuid()`), `PrismaClientKnownRequestError`(`code`, `meta`, `clientVersion`, `name`), 그리고 `$queryRaw`/`$executeRaw`(태그나 `Prisma.sql`), 그 `Unsafe` 형태, `Prisma.join`과 `Prisma.raw`. <span class="nu-since">0.8.0(M14)부터</span>
- **인터랙티브 트랜잭션**(`orm-prisma-tx`): `tx`를 다른 프로바이더의 메서드에 넘기는 `$transaction(async (tx) => ..., options)`, `isolationLevel`, `maxWait`, `timeout`, 오류가 던져지면 롤백. 콜백은 빌드가 패키지 코드에 넘기는 첫 함수 값입니다. 나중에, 감싸는 메서드의 변수 사본 위에서 실행되므로, 그 메서드가 다시 대입하지 않는 변수만 읽을 수 있습니다([docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#function-values-passed-to-package-code-m14)). <span class="nu-since">0.8.0(M14)부터</span>

`prisma-client`(TypeScript) 제너레이터, 그 밖의 `PrismaClient` 옵션, `$extends`, `$transaction([...])`, `Promise.all([...])` 안의 쿼리, BigInt 결과, Prisma 오류의 텍스트 읽기는 진단이나 로그를 남기는 500으로 남습니다. <span class="nu-since">0.8.0(M14)부터</span>

## 인증 {#authentication}

### `@nestjs/jwt`와 `@nestjs/passport` {#jwt-and-passport}

- **`@nestjs/jwt`**(`jwt`): `JwtModule.register()`와 `registerAsync()`, HS256·HS384·HS512로 `JwtService`의 `sign`, `signAsync`, `verify`, `verifyAsync`, `decode`, jsonwebtoken 9의 옵션과 오류(`instanceof TokenExpiredError`도). 토큰은 가리지 않고 검증해서 비교합니다([JWT 비교](./verification#json-web-tokens)). <span class="nu-since">0.5.0(M11)부터</span>
- **`@nestjs/passport`**(`passport`): passport-jwt(모든 `ExtractJwt` 추출기, HMAC `secretOrKey`)와 passport-local의 `PassportStrategy()`를 상속하는 전략, 그 `validate()`, `AuthGuard('name')`와 그것을 상속하는 가드(`canActivate`와 `handleRequest` 재정의 포함), `req.user`와 `req.authInfo`. <span class="nu-since">0.5.0(M11)부터</span>

## 파일 업로드 {#file-uploads}

### `@nestjs/platform-express`를 통한 multer {#multer}

- **파일 업로드**(`multer`, `sample-29-file-upload`): `@nestjs/platform-express`의 인터셉터, `@UploadedFile(s)`, `MulterModule`, `ParseFilePipe`. multer 2.5.0, busboy 1.6.0, append-field의 포팅 위에서 동작하며, 본문 3,607개와 요청 2,400개로 Node와 비교했습니다. <span class="nu-since">0.10.0(M16)부터</span>
- **업로드에는 `@nestjs/platform-express`와 `@nestjs/common` 12.5.0 이상이 필요합니다**: 그보다 아래에서는 인터셉터, `MulterModule`, `ParseFilePipe`를 두 릴리스를 지목하며 거부합니다. 예전 multer 릴리스와 파일 파이프는 다르게 응답하기 때문입니다. `@UploadedFile()` 단독은 받아들입니다([버전 하한](#floors)). <span class="nu-since">0.13.0(M18)부터</span>
- **`@UploadedFile()`과 `@UploadedFiles()`는 요청을 읽습니다**(`uploaded-file`, `fastify-uploaded-file`): multer, 가드, 미들웨어, 매개변수 데코레이터 중 누가 넣었든 `request.file`과 `request.files`에 있는 것을 핸들러에 주고, `ParseFilePipe`가 그것을 검사합니다. 업로드를 거부하는 Fastify에서는 애플리케이션이 거기에 넣은 것을 줍니다. multer는 Nest에서처럼 가드가 실행된 뒤에 업로드를 읽습니다. <span class="nu-since">0.18.0(M23)부터</span>
- **`skipMagicNumbersValidation` 없는 `FileTypeValidator`**(`multer`, 이제 포트만 바꾼 공식 샘플 그대로인 `sample-29-file-upload`): file-type 22.3.0의 `fileTypeFromBuffer()`가 업로드된 바이트로 감지하는 타입. ZIP 리더까지 런타임으로 포팅했고(아는 모든 형식, 거부하는 형식 없음), 생성한 파일·구조를 갖춘 파일·실제 파일 92,543개로, 그 inflater는 deflate 스트림 150,000개로 Node와 비교했습니다. `fallbackToMimetype`, `overrideMimeType`(핸들러와 뒤의 검증기가 감지된 타입을 봄), `errorMessage`, 감지된 타입·감지 안 됨·폴백에 대한 Nest의 메시지. 설치된 file-type은 지원하는 모든 `@nestjs/common`이 고정하는 버전인 정확히 22.3.0이어야 합니다([이유](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#version-policy)). <span class="nu-since">0.11.0(M16b)부터</span>
- 좁은 형태의 **정규 표현식 `fileType`**: 플래그 없는 리터럴(직접이나 `const`를 거쳐)로, 문자, 숫자, `-`, `_`, 공백, `.`, `\/`, `\.`, `|`로 이루어지고 대안의 양 끝에 `^`나 `$`가 올 수 있는 것(`/^image\//`). 플래그, 그룹, 문자 클래스, 그 밖의 이스케이프는 거부로 남습니다. <span class="nu-since">0.11.0(M16b)부터</span>

## OpenAPI: `@nestjs/swagger` {#swagger}

### 데코레이터와 그 인자 {#swagger-decorators}

- **`@nestjs/swagger`**(`swagger`): 메타데이터만 기록하는 그 데코레이터. 클래스가 정의될 때 인자가 존재하는지 확인한 뒤, 쓰인 자리에서 받아들이고 빌드에서는 뺍니다([지원 패키지](./packages)). <span class="nu-since">0.4.0(M10)부터</span>
- **`@nestjs/swagger`의 인자**: 축약 프로퍼티, 객체 리터럴의 스프레드, 리터럴 인덱스의 배열 원소, 정규 표현식의 `source`, 문자열·숫자·불리언의 `+`, 배열 리터럴 `const`의 스프레드([진단 코드](./diagnostics#nu0010)). <span class="nu-since">0.5.0(M11)부터</span>

### Swagger 설정 {#swagger-setup}

- **Swagger 설정**(`swagger-setup`, `sample-11-swagger`): 하나의 체인으로 쓴 `new DocumentBuilder()....build()`, 애플리케이션을 빌드할 때 알 수 있는 인자를 쓰는 `SwaggerModule.createDocument(app, config, options)`와 `SwaggerModule.setup(path, app, document, options)`(`if` 안에서도), tsc 빌더의 `@nestjs/swagger` 컴파일러 플러그인. 빌드는 애플리케이션의 모듈을 Node에서 실행해 `setup()`이 응답하는 것을 보관합니다. 바이너리는 문서와 그 JSON·YAML, Swagger UI와 swagger-ui-dist의 파일을 Nest의 헤더, 304, 206, `HEAD`와 함께 제공하고, 일반 형태가 아닌 자산 경로에는 `@nestjs/platform-express` 12.7.0 이후가 내는 404를 냅니다(`serveFiles()`, `app.useStaticAssets()`에도 해당: 설치된 릴리스가 정함; `#` 프래그먼트는 [알려진 차이](./compatibility#behavior-that-is-not-reproduced))([방식과 이유](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#swagger-setup-m16)). `app.listen()` 뒤의 `setup()`은 위치가 표시된 `NU0006`입니다. <span class="nu-since">0.10.0(M16)부터</span>

## 예약 작업과 요청 제한 {#scheduling-and-rate-limiting}

### `@nestjs/schedule` {#schedule}

- **데코레이터로 선언한 작업**(`schedule`, `schedule-jobs`, `schedule-shutdown`, `sample-27-scheduling`): `ScheduleModule.forRoot()`(`cronJobs`, `intervals`, `timeouts` 포함), 그리고 프로바이더와 컨트롤러의 메서드에 붙는 `@Cron(expression, options)`(상수 표현식: 문자열, `CronExpression.X`, `const`)과 옵션 `name`, `timeZone`, `utcOffset`, `waitForCompletion`, `disabled`, `threshold`, `initialDelay`, `unrefTimeout`, `@Interval([name,] ms)`, `@Timeout([name,] ms)`. Nest의 순서대로 등록하고, 마운트하고(timeout, interval, cron 작업 순), 종료 시 멈춥니다. `waitForCompletion` 작업은 실행 중에 온 틱을 건너뛰고 종료 시 기다려지며, 작업이 던진 오류는 `ERROR [Scheduler]`로 로그에 남고 아무것도 멈추지 않습니다. <span class="nu-since">0.12.0(M17)부터</span>
- **시간대와 DST**: 오류 메시지까지 같은 cron 4.4.0의 파서, 그리고 DST 변경이 건너뛰거나 반복하는 시각에 대한 luxon 3.7의 규칙을 따르는 다음 실행 시각. 오라클 Node의 ICU가 가진 IANA 시간대 데이터베이스(2026e)를 바이너리에 넣어 씁니다. 생성한 케이스 158,060개(23개 시간대의 2015~2036년 모든 DST 변경 포함)로 Node의 cron, luxon과 비교했습니다([동작 방식](./how-it-works#scheduled-jobs-and-time-zones)). <span class="nu-since">0.12.0(M17)부터</span>
- **선언한 작업에 대한 `SchedulerRegistry`**: `doesExist()`, 작업의 `start()`, `stop()`, `lastDate()`, `fireOnTick()`을 포함한 `getCronJob()`, `getCronJobs()`, `deleteCronJob()`, `getIntervals()`, `getTimeouts()`, `deleteInterval()`, `deleteTimeout()`. 없는 이름에는 Nest의 오류를 냅니다. <span class="nu-since">0.12.0(M17)부터</span>

- **실행 중에 만드는 작업**(`schedule-dynamic`, `schedule-cron-442`): 애플리케이션이 직접 쓰는 `import { CronJob, CronTime } from 'cron'`, `onTick`으로 화살표 함수를 받는 `new CronJob(cronTime, onTick, onComplete, start, timeZone, ...)`와 `CronJob.from({ ... })`([타이머의 콜백](#timers)처럼 나중에, 읽는 변수의 복사본 위에서 실행), cron 표현식의 `new CronTime(source, timeZone, utcOffset)`. 작업의 `start()`, `stop()`, `lastDate()`, `fireOnTick()`, `nextDate()`, `nextDates(n)`, `setTime()`, `isActive`, `isCallbackRunning`, 시간의 `sendAt()`, `getNextDateFrom()`, `getTimeout()`과 cron의 오류. `SchedulerRegistry.addCronJob()`, `addInterval()`, `addTimeout()`(`setInterval()`/`setTimeout()`의 `Timeout`과 함께), `getInterval()`/`getTimeout()`(같은 `Timeout`), 그리고 이 항목들에 대한 조회와 삭제. 한 이름으로 두 번째 항목을 넣으면 Nest의 500입니다(`Cron Job with the given name (a) already exists. Ignored.`). 종료할 때 레지스트리의 실행 중 항목은 `onApplicationShutdown` 전에 멈추고, 레지스트리에 넣지 않은 작업은 Nest처럼 계속 실행됩니다. `onTick`이 던진 것은 Nest의 로거가 아니라 cron이 직접 `[Cron] error in callback`과 오류로 출력합니다. <span class="nu-since">0.14.0(M17b)부터</span>
- **cron이 돌려주는 luxon `DateTime`**(`nextDate()`, `nextDates()`, `sendAt()`, `getNextDateFrom()`): `toISO()`, `toJSDate()`, `toMillis()`, `valueOf()`, `toJSON()`, `toString()`, 템플릿과 JSON에서는 ISO 텍스트, 오프셋은 luxon대로(`Z`는 `UTC` 같은 고정된 0 오프셋에만, `Etc/UTC`는 `+00:00`). <span class="nu-since">0.14.0(M17b)부터</span>
- **cron 4.4.0, 4.4.1, 4.4.2**: DST 변경 앞뒤에서 설치된 복사본이 답하는 대로(4.4.1은 반복되는 시간 뒤로 예약한 작업이 그 시간에도 실행되지 않게 하고, 4.4.2는 남반구의 서머타임 시작 점프에서 매일 작업이 두 번 실행되지 않게 합니다). 빌드는 각 작업의 코드가 불러오는 복사본에서 스위치 두 개를 읽으므로, 데코레이터 작업은 `@nestjs/schedule`이 불러오는 cron을, 애플리케이션의 작업은 자기 cron을 따릅니다. 그 밖의 릴리스는 세 릴리스를 지목하며 거부합니다([패키지](./packages#cron)). <span class="nu-since">0.14.0(M17b)부터</span>
- **환경 변수에서 읽는 `@Cron()` 인자**: 표현식과 `timeZone`을 `process.env.NAME ?? 'text'`나 `process.env.NAME || 'text'`로, 그 자리에 쓰거나 모듈 수준 `const`를 거쳐 쓰면 작업을 마운트할 때 읽습니다. `@nestjs/config`와 함께 쓰면 거부합니다(그때 env 파일이 이미 읽혔는지는 Node가 파일을 불러오는 순서에 달려 있습니다). 데코레이터가 실행될 때 아직 초기화되지 않은 값도 거부합니다. <span class="nu-since">0.14.0(M17b)부터</span>
- **문장으로 홀로 둔 `job.stop()`과 `job.fireOnTick()`**: cron의 promise는 절대 거부되지 않으므로, await하지 않고 두어도 Node에서 아무것도 무너지지 않습니다. <span class="nu-since">0.14.0(M17b)부터</span>

`ScheduleModule.forRootAsync()`, `null`이나 `undefined`가 아닌 `onComplete`, `context`, `errorHandler`, `onTick`인 명령, 작업의 시간인 `Date`나 `DateTime`(한 번만 실행되는 작업), luxon 자체의 함수(`DateTime.now()`, `DateTime.fromISO()`)와 그 밖의 메서드, `CronTime.validateCronExpression()`, 작업의 `cronTime`, 문자열로 쓴 `CronJob`이나 `CronTime`은 위치가 표시된 진단으로 남습니다. ICU는 알지만 IANA 데이터베이스에는 없는 시간대(`PST`, `+09:00`)는 작업을 마운트할 때 거부합니다. <span class="nu-since">0.14.0(M17b)부터</span>

### `@nestjs/throttler` {#throttler}

- **요청 제한**(`throttler`, `throttler-named`, `throttler-guard`): 하나 또는 여러 개의 이름 붙은 throttler(`ttl`, `limit`, `blockDuration`, `setHeaders`), `errorMessage`, `ipv6SubnetPrefix`를 쓰는 `ThrottlerModule.forRoot()`와 `forRootAsync()`. `APP_GUARD`나 `@UseGuards()` 안의 `ThrottlerGuard`. 컨트롤러와 핸들러의 `@Throttle()`, `@SkipThrottle()`, `seconds()`~`weeks()`. Nest의 본문, `Retry-After`, `X-RateLimit-*` 헤더(던지기 전에 설정한 것도)를 갖춘 429, 설치된 릴리스의 기본 tracker(6.7.0부터 IPv6을 /64로 마스킹), `ThrottlerException`. <span class="nu-since">0.12.0(M17)부터</span>
- **`ThrottlerGuard`를 상속하는 가드**: `getTracker`, `generateKey`, `shouldSkip`, `throwThrottlingException`, `getErrorMessage`, `canActivate`를 재정의하고 `super.`로 호출하는 형태. <span class="nu-since">0.12.0(M17)부터</span>

Redis와 애플리케이션 저장소, `@InjectThrottlerStorage()`, 함수 옵션(`skipIf`, `getTracker`, `generateKey`, 함수인 `errorMessage`), `ignoreUserAgents`는 위치가 표시된 진단으로 남습니다. <span class="nu-since">0.12.0(M17)부터</span>

## 패키지와 버전 {#packages-and-versions}

### 패키지 계층 {#package-layer}

공식 패키지, 패키지마다 모듈 하나([docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#packages)).

- 패키지 계층: 지원하는 각 패키지(import 지정자로 식별)는 프론트엔드(어떤 export, 어떤 설치 버전, 옵션을 읽는 방법), 번역기(그 모듈이 기여하는 것), 런타임(그것이 하는 일)에 모듈을 하나씩 가지며, 각 절반의 레지스트리 뒤에 있습니다. 코어는 패키지 이름을 부르지 않습니다. 지원하는 것 외의 버전, 지원하지 않는 메서드, 리터럴이 아닌 옵션은 그 옵션을 지목하는 `NU0010`으로 빌드를 실패시킵니다. <span class="nu-since">0.1.0(M5)부터</span>
- 세 패키지는 [패키지](./packages)에 있습니다. `@nestjs/serve-static`, `@nestjs/cache-manager`, `@nestjs/event-emitter`. <span class="nu-since">0.1.0(M5)부터</span>

### `nest new` 앱과 `@nestjs/observe` {#nest-new-and-observe}

- `nest new`가 생성하는 앱(`@nestjs/cli` 12.0.15)이 코드 변경 없이 빌드됩니다. 이 앱은 `@nestjs/observe`를 연결하고 `NestFactory.create(AppModule, { instrument })`를 호출합니다. Observe는 연결되지 않은 상태로 재현합니다. 시작 알림과, 요청 중에 Nest의 로거 줄에 붙이는 `Trace ID:` 접미사를 `difftest/observe.mjs`가 실제 Nest와 비교합니다. 텔레메트리는 절대 보내지 않으며, 연결하게 만드는 것은 무엇이든 실패합니다([패키지](./packages#nestjs-observe)). <span class="nu-since">0.2.0(M9)부터</span>

### 버전 하한 {#floors}

- **하한**(`bootstrap`, drift의 `floor` 작업): `@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express`는 12.5.0부터(M18부터는 12.0.0부터, 아래), `@nestjs/swagger`는 12.1.2부터(e-invoice-eu가 설치하는 릴리스). 범위 안의 나중 릴리스가 부분 집합의 동작을 바꿨다면 더 새로운 쪽으로 재현하고, 더 오래된 릴리스가 설치돼 있으면 다르게 응답하는 형태마다 두 버전을 지목하며 거부합니다. core 12.6.1 전의 `/`로 끝나는 전역 접두사 `exclude` 항목, swagger 12.1.3 전의 던지는 `getSchemaPath()`/`refs()` 인자. multer의 차이(platform-express 12.6.1과 12.7.0, common 12.7.0)는 설치된 릴리스에 맞춰 재현합니다([표](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix)). <span class="nu-since">0.10.0(M16)부터</span>
- **M17의 하한**: `@nestjs/schedule`은 12.0.0부터, `@nestjs/throttler`는 6.6.0(Nest 12를 받아들이는 첫 릴리스)부터, 같은 규칙으로. throttler의 tracker(6.7.0, 6.8.0)와 차단 순서(6.8.0)는 설치된 릴리스를 따르고, schedule 12.0.2 전의 `initialDelay`, 12.0.3 전의 `waitForCompletion`, 12.0.4 전에 `useExisting` 별칭 뒤에 있는 작업 클래스, 6.7.1 전에 양수가 아닌 throttler 값은 두 버전을 지목하며 거부합니다. drift의 `floor` 작업이 둘 다 고정합니다. <span class="nu-since">0.12.0(M17)부터</span>
- **12.0.0부터의 Nest core**, 테스트한 릴리스 아래의 12.x 메이저 전체(`@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express` `>=12.0.0 <13.0.0`, express `>=5.2.1 <6.0.0`), 같은 규칙으로. 12.0.0과 12.5.0 사이에 바뀐 것 중 부분 집합의 애플리케이션이 만나는 것은 설치된 릴리스가 응답하는 대로 응답합니다. 앞에 슬래시 없는 접두사 아래의 404(platform-express 12.0.2 전)와 제외 경로의 404(12.1.3 전), 예외 본문의 `errorCode`(common과 core 12.0.2 전), `ParseUUIDPipe`의 패턴(common 12.0.2와 12.0.3 전), `Logger`(common 12.1.1 전의 `fatal`, `NEST_LOG_LEVEL`, `Logger`가 유지하는 레벨, 12.2.0 전에 `error()`가 스택을 읽는 방식), falsy `constructor` 키나 배열 본문의 `ValidationPipe`(12.2.0 전), Express 5.2.1의 `redirect()`와 `send()`(platform-express 12.2.0이 가져오는 express 5.3.0 전), Nest의 응답 전에 설정된 `Content-Type` 검사(platform-express 12.1.2와 12.2.0 전), 프로퍼티 주입이 있는 라이프사이클 훅 순서(core 12.4.1 전), 실패하거나 listen하는 시작이 비우는 버퍼 로그 줄(core 12.1.1과 12.1.3 전). 정확히 재현할 수 없는 것은 두 릴리스를 지목하며 거부합니다. platform-express와 common 12.5.0 전의 파일 업로드, common 12.1.2 전의 `ParseUUIDPipe` `version` 1, 2, 6, 8과 `'all'`, 애플리케이션이 로그 레벨을 설정할 때 12.1.1 전에 바이너리가 구별할 수 없는 `Logger`들. drift의 `floor` 작업이 core 12.0.1, common 12.0.0, platform-express 12.0.1(12.0.0의 JavaScript)과 express 5.2.1에서 difftest 전체를 두 모드로 매일 실행합니다([표](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix), [알려진 차이](./compatibility#behavior-that-is-not-reproduced)). <span class="nu-since">0.13.0(M18)부터</span>
- **12.x 전체에서의 Standard Schema 파이프와 직렬화기**: common 12.1.0 전에 `[object Object]`로 찍히는 valibot 경로 조각, 12.5.0 전의 `maxErrorMessagesLength` 없음(모든 메시지), 12.7.0 전에 직렬화기가 배열 항목을 한꺼번에 검증하고(모든 transform이 실행됨) 메시지를 자르지 않는 것을 설치된 릴리스마다 재현합니다. <span class="nu-since">0.17.0(M21)부터</span>
- **12.x 전체에서의 `@Render()`**: platform-express 12.5.0 전에는 Express가 핸들러의 객체 자체를 받아 `_locals`를 남기고, 그 객체를 보관하는 애플리케이션에는 이것이 보입니다. 설치된 릴리스마다 재현합니다. <span class="nu-since">0.17.0(M22)부터</span>
- **`@nestjs/platform-fastify`는 12.6.2부터**이며, `@nestjs/core`와 `@nestjs/common`도 12.6.2부터, fastify는 5.12.8부터입니다. 그보다 오래된 릴리스는 형식이 잘못된 URL, 맞는 라우트가 없는 요청, 폼, `205`에 다르게 응답하므로 설치된 릴리스를 밝히며 거부합니다. 범위 안의 변화 하나는 설치된 릴리스를 따릅니다. fastify 5.12.10부터 매개변수를 파싱할 수 없는 `Content-Type`은 `415`입니다. <span class="nu-since">0.18.0(M23)부터</span>
- **게이트웨이는 Nest 12.5.0부터**: `@nestjs/platform-socket.io`나 `@nestjs/platform-ws`와 함께 쓰는 `@nestjs/websockets`이며, `@nestjs/core`와 버전이 같아야 합니다. 그보다 오래된 릴리스는 설치된 릴리스를 밝히며 거부합니다. 범위 안의 변화(12.6.0, 12.7.0, 12.7.2, ws 8.23.3)는 설치된 릴리스를 따릅니다. <span class="nu-since">`main`에 있음(M24)</span>

## 릴리스별 {#milestone-by-milestone}

만든 순서대로의 마일스톤입니다. 각각 무엇을 가져왔는지, 그 항목이 위의 어디에 있는지 적었습니다. 마일스톤이 더한 모든 형태는 두 빌드 모드에서 실제 Nest 12.6.3과(M16부터는 릴리스마다 다른 경우 하한에서도, M18부터는 부분 집합의 동작을 바꾼 모든 Nest core 릴리스에서도) 비교합니다.

- <span id="m0"></span>**M0, 애플리케이션 구조**(0.1.0으로 배포). 항목: [컨트롤러와 라우트](#controllers-and-routes), [`NestFactory.create()`와 그 옵션](#create-options).
- <span id="m1"></span>**M1, 요청 입력과 핸들러 로직**(0.1.0으로 배포). 항목: [컨트롤러와 라우트](#controllers-and-routes), [파라미터, 파싱 파이프, 응답 메타데이터](#parameters), [문장과 표현식](#statements-and-expressions).
- <span id="m2"></span>**M2, 의존성 주입**(0.1.0으로 배포). 항목: [프로바이더, 모듈, 의존성 주입](#dependency-injection), [문장과 표현식](#statements-and-expressions).
- <span id="m3a"></span>**M3a, 비동기 코드**(0.1.0으로 배포). 항목: [Promise와 `await`](#promises-and-await), [`console`과 Nest의 `Logger`](#console-and-logger).
- <span id="m3b"></span>**M3b, 파이프, 가드, 인터셉터**(0.1.0으로 배포). 항목: [파이프와 `ValidationPipe`](#pipes), [가드](#guards), [인터셉터](#interceptors), [`bootstrap()`을 쓰는 방식](#how-bootstrap-is-written).
- <span id="m4"></span>**M4, 커스텀 프로바이더, 토큰, 동적 모듈**(0.1.0으로 배포). 항목: [커스텀 프로바이더, 토큰, 동적 모듈](#custom-providers).
- <span id="m4-quick-wins"></span>**M4 quick win, 코퍼스가 부딪힌 부트스트랩 호출과 serializer**(0.1.0으로 배포). 항목: [직렬화](#serialization), [전역 접두사, 종료 훅, `module.hot`](#prefix-shutdown-hot).
- <span id="m5"></span>**M5, 공식 패키지, 패키지마다 모듈 하나**(0.1.0으로 배포). 항목: [Promise와 `await`](#promises-and-await), [애플리케이션 미들웨어, helmet, cookie-parser](#middleware), [패키지 계층](#package-layer).
- <span id="m9"></span>**M9(첫 부분), 기본 `nest new` 앱과 `@nestjs/config`**(0.2.0으로 배포). 항목: [`NestFactory.create()`와 그 옵션](#create-options), [`@nestjs/config`와 `process.env`](#nestjs-config), [`nest new` 앱과 `@nestjs/observe`](#nest-new-and-observe).
- <span id="m9-main-ts"></span>**M9: 실제 앱이 쓰는 `main.ts` 형태와 tsconfig**(0.3.0으로 배포). 어떤 것이 필요한지는 [실제 앱 코퍼스](./verification#the-real-app-corpus)가 보여 줬습니다. 각 형태는 차등 테스트의 케이스나 `difftest/startup.mjs`가 두 모드에서 실제 Nest 12.6.3과 비교합니다(아직 진단으로 남는 것은 [진단 코드](./diagnostics#nu0006)에 있습니다). 항목: [`NestFactory.create()`와 그 옵션](#create-options), [`bootstrap()`을 쓰는 방식](#how-bootstrap-is-written), [프로젝트와 그 tsconfig](#project), [`console`과 Nest의 `Logger`](#console-and-logger).
- <span id="m10"></span>**M10: 모듈까지 읽히는 실제 앱 7개의 핵심 블로커, 그리고 `@nestjs/swagger`의 데코레이터**(0.4.0으로 배포). 각 형태는 자체 difftest 앱이 두 모드에서 실제 Nest 12.6.3과 비교합니다. 진단으로 남는 것은 [진단 코드](./diagnostics)에 코드별로 있습니다. 항목: [모듈 스코프와 클래스](#module-scope-and-classes), [파라미터, 파싱 파이프, 응답 메타데이터](#parameters), [`@Req()`와 `@Res()`](#req-and-res), [문장과 표현식](#statements-and-expressions), [오류](#errors), [`console`과 Nest의 `Logger`](#console-and-logger), [데코레이터와 그 인자](#swagger-decorators).
- <span id="m11"></span>**M11: 인증, 잡은 오류, swagger의 과잉 거부**(0.5.0으로 배포). 각 형태는 자체 difftest 앱이 두 모드에서 실제 Nest 12.6.3과 비교합니다(진단으로 남는 것은 [진단 코드](./diagnostics)에 있습니다). 항목: [커스텀 프로바이더, 토큰, 동적 모듈](#custom-providers), [오류](#errors), [`@nestjs/jwt`와 `@nestjs/passport`](#jwt-and-passport), [데코레이터와 그 인자](#swagger-decorators).
- <span id="m12"></span>**M12: JavaScript 표준 라이브러리**(0.6.0으로 배포). 항목: [문자열, 숫자, 날짜, 컬렉션, 배열, Node 내장 기능](#stdlib-groups).
- <span id="m13"></span>**M13: Postgres와 TypeORM**(0.7.0으로 배포). 항목: [Postgres와 TypeORM](#typeorm).
- <span id="m14"></span>**M14: Prisma 7**(0.8.0으로 배포). 소유자는 2026-12-16에 Prisma를 그 자체의 쿼리 컴파일러, 즉 생성된 클라이언트가 WebAssembly로 싣는 Rust 크레이트를 클라이언트의 엔진 해시(`d1b3f37`)로 런타임에 링크해 실행하기로 결정했고, 그 비용을 받아들였습니다. nest-ultrafast를 빌드하는 Rust 버전이 1.88에서 1.89(그 크레이트를 빌드하는 가장 낮은 버전, 측정값)로, 엔진이 4.8MB에서 12.1MB로 올랐습니다([설계와 거부한 대안](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#prisma-7-m14)). 항목: [Prisma 7](#prisma).
- <span id="m15"></span>**M15: 애플리케이션 코드로서의 부트스트랩**(0.9.0으로 배포). M15의 범위 보고서는 실제 앱 코퍼스의 부트스트랩 코드에서 진단 456개를 셌고(보이는 것 317개, 나머지는 TypeScript 오류 뒤에 숨음), 대부분은 0.3.0의 문장 리더가 다루지 않던 코드였습니다. M15는 부트스트랩을 애플리케이션의 다른 코드처럼 컴파일하고, 애플리케이션을 값으로 만듭니다(설계와 거부한 대안은 [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#the-bootstrap-as-application-code-m15)에, 전체 목록은 [진단 코드](./diagnostics#nu0006)에 있습니다). 조각마다 자체 difftest 앱과 `difftest/startup.mjs` 시나리오가 있어 두 모드에서 실제 Nest 12.6.3과 비교합니다. 항목: [애플리케이션 코드로서의 부트스트랩](#bootstrap-as-code), [Express의 계층](#express-layer), [애플리케이션 미들웨어, helmet, cookie-parser](#middleware), [여전히 거부하는 것](#bootstrap-refused), [`console`과 Nest의 `Logger`](#console-and-logger).
- <span id="m16"></span>**M16: e-invoice-eu의 Nest 계층**(0.10.0으로 배포). e-invoice-eu는 가장 가까운 실제 앱이었습니다(진단 32개, 서비스 없음). 그 라우트는 자체 라이브러리와 약 110k줄의 npm JavaScript 위에 얹힌 얇은 Nest 코드이고, 그 부분은 위치가 표시된 거부로 남습니다. 조각마다 두 모드에서, 그리고 릴리스마다 다른 경우 하한에서 실제 Nest 12.6.3과 비교합니다. 항목: [e-invoice-eu의 형태](#e-invoice-eu-forms), [Nest의 ExceptionsZone](#exceptions-zone), [`@nestjs/config`와 `process.env`](#nestjs-config), [`@nestjs/platform-express`를 통한 multer](#multer), [Swagger 설정](#swagger-setup), [버전 하한](#floors).
- <span id="m16b"></span>**M16b: 파일의 바이트를 읽는 `FileTypeValidator`**(0.11.0으로 배포). 항목: [`@nestjs/platform-express`를 통한 multer](#multer).
- <span id="m17"></span>**M17: `@nestjs/schedule`과 `@nestjs/throttler`**(0.12.0으로 배포). 실제 앱 24개와 18개가 가져오는 패키지이고, 공식 샘플 `27-scheduling`을 막던 유일한 것이었습니다. 형태마다 두 모드와 하한에서 실제 Nest와 비교합니다. HTTP 응답은 difftest로, 작업이 쓰는 줄은 `difftest/schedule.mjs`로, cron의 시간 계산은 Node와 비교하는 생성 테스트로. 항목: [`@nestjs/schedule`](#schedule), [`@nestjs/throttler`](#throttler), [버전 하한](#floors).
- <span id="m18"></span>**M18: 12.0.0부터의 Nest core**(0.13.0으로 배포). 2026-12-18 오너의 요청: 테스트한 릴리스 아래의 12.x 메이저 전체를, 범위를 넓히는 대신 M16의 규칙으로. 12.5.0 전의 17개 릴리스(12.0.0~12.4.2)를 diff하고 실제 Nest로 probe했습니다. 부분 집합이 만나는 차이는 설치된 릴리스를 따르고, 나머지는 두 릴리스를 지목하며 거부하며, drift의 `floor` 작업이 12.0.1(12.0.0의 JavaScript)에서 두 모드로 매일 실행합니다. 세 가지 수정은 최신 릴리스에도 적용됩니다. Nest의 응답 전에 설정된 `text/json` `Content-Type`은 이제 Nest의 경고를 받고, JSON 계열(`application/problem+json`)은 바뀌지 않고 유지되며, 미들웨어가 헤더를 설정한 뒤의 Express 404는 `Content-Type`을 하나만 보냅니다. 항목: [버전 하한](#floors), [전역 접두사, shutdown 훅, `module.hot`](#prefix-shutdown-hot), [`console`과 Nest의 `Logger`](#console-and-logger), [`@nestjs/platform-express`를 통한 multer](#multer).
- <span id="m17b"></span>**M17b: 실행 중에 만드는 작업과 Node의 타이머**(0.14.0으로 배포). 2026-12-22 오너의 범위 결정: `@nestjs/schedule`의 실행 중에 만드는 작업과 Node의 타이머 전역. 둘은 같은 장치(호출이 끝난 뒤에도 남아 타이머가 나중에 실행하는 함수)를 씁니다. 결과를 기다리지 않는 promise는 이후의 M17c로 미뤘습니다. 형태마다 두 모드에서 Node 위의 실제 Nest 12와 cron과 비교합니다. HTTP 응답은 difftest로, 작업과 무너지는 타이머가 쓰는 줄은 `difftest/schedule.mjs`로, cron의 세 릴리스는 Node에서 각 복사본과 비교하는 생성 테스트로. 항목: [Node의 타이머](#timers), [`@nestjs/schedule`](#schedule).
- <span id="m19"></span>**M19: 독립 실행형 애플리케이션 컨텍스트**(0.16.0으로 배포). engine-js 스파이크가 no-go로 끝난 뒤(2026-12-24), 기준선을 움직이는 샘플들: 오너가 순서 질문에 답하지 않아 권고대로 `18-context`를 먼저. 형태마다 `difftest/startup.mjs`(`sample-18-context`, `context`, `context-rethrow`)로 두 모드에서 실제 Nest 12.6.3과 비교하고, 같은 시나리오의 probe로 `@nestjs/core` 12.0.1(12.0.0의 JavaScript)과 12.7.6과도 비교합니다. 샘플 자체는 바꾸지 않은 채 샘플 러너의 실행 전체 비교로 일치합니다. 항목: [독립 실행형 애플리케이션 컨텍스트](#standalone-context).
- <span id="m20"></span>**M20: server-sent events**(0.16.0으로 배포). 기준선을 움직이는 두 번째 샘플 `28-sse`: 인덱스 라우트에는 파일과 모듈 경로(`readFileSync`, `fileURLToPath(import.meta.url)`, @types/node 26이 선언하는 `node:path`)가, `main.ts`에는 `forceCloseConnections: true`가, 스트림에는 RxJS와 `@Sse()`가 필요했습니다. 공개된 `@nestjs/core` 12.0.0부터 12.7.6까지 Nest의 이벤트 스트림을 diff했고, 바이트와 그 타이밍의 기록(`difftest/apps/sse`, `sse-values`, `sample-28-sse`)으로 두 모드에서 12.6.3과, 12.0.1부터 12.7.6까지 여섯 릴리스에서 실제 Nest와 비교합니다. 항목: [Server-sent events](#sse), [Node의 내장 기능](#stdlib-groups), [`NestFactory.create()`와 그 옵션](#create-options).
- <span id="m21"></span>**M21: zod와 valibot의 Standard Schema**(0.17.0으로 배포). 공식 샘플 `35-zod-validation`과 `36-valibot-serializer`: Nest의 `StandardSchemaValidationPipe`와 `StandardSchemaSerializerInterceptor`, 스키마는 빌드 때 읽고 zod와 valibot의 의미는 런타임에 이식했습니다. 생성한 테스트로 실제 패키지와, 네 개의 difftest 앱(두 샘플은 포트만 바꾸고 그대로)으로 두 모드에서 12.6.3과 common 12.0.0, 12.4.2, 12.7.6의 실제 Nest와 비교합니다. 항목: [Standard Schema: zod와 valibot](#standard-schema), [버전 하한](#floors).
- <span id="m22"></span>**M22: 서버 사이드 뷰**(0.17.0으로 배포). 공식 샘플 `15-mvc`: `app.setBaseViewsDir()`, `app.setViewEngine('hbs')`, `@Render()`. Express의 뷰 찾기와 Handlebars의 닫힌 부분 집합을 런타임에 이식했습니다. 생성한 템플릿으로 실제 handlebars와, 세 개의 difftest 앱(샘플은 포트만 바꾸고 그대로)으로 두 모드에서 12.6.3과 platform-express 12.0.1, 12.4.2, 12.5.0, 12.7.6의 실제 Nest와 비교합니다. 항목: [서버 사이드 뷰](#views), [버전 하한](#floors).
- <span id="m23"></span>**M23: Fastify 어댑터 위의 Nest**(0.18.0으로 배포). 공식 샘플 `10-fastify`와 `17-mvc-fastify`, 그리고 두 어댑터 아래의 HTTP 서버입니다. 이제 서버가 Node처럼 연결을 검사하고 본문을 읽습니다([Express 애플리케이션에서 바뀌는 것](./roadmap#m23-express)). 새 difftest 앱 16개로 두 모드에서(두 샘플은 포트만 바꾸고 그대로), 그리고 원시 연결을 쓰는 `difftest/wire.mjs`로 실제 Nest와, 생성한 테스트로 설치된 Fastify 패키지와 비교합니다. 라우팅, 정적 파일, 뷰의 앱은 12.6.2와 12.7.6에서도 비교했습니다. 항목: [Fastify 위의 Nest](#fastify), [`bootstrap()`을 쓰는 방식](#how-bootstrap-is-written), [전역 접두사, 종료 훅, `module.hot`](#prefix-shutdown-hot), [Server-sent events](#sse), [`@nestjs/platform-express`를 통한 multer](#multer), [버전 하한](#floors).
