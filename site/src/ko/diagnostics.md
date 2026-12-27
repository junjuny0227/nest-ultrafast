---
title: 진단 코드
description: nest-ultrafast의 NUxxxx 진단 코드, 각 코드의 의미, 그리고 실제 컴파일러 출력 예시.
---

# 진단 코드

애플리케이션이 nest-ultrafast가 번역할 수 없는 것을 사용하면 `nest-ultrafast build`는 바이너리를 만들지 않습니다. 문제마다 rustc 형식의 진단을 하나씩 출력하고 상태 코드 1로 종료합니다.

```txt
error[NU0003]: `@Next` is not supported yet
  --> src/cats.controller.ts:20:9
   = help: nest-ultrafast translates `@Param`, `@Query`, `@Body`, `@Headers`, `@Req`, `@Res`, `@UploadedFile`, `@UploadedFiles` and decorators made with `createParamDecorator()`, with ParseIntPipe, ParseFloatPipe, ParseBoolPipe, ParseUUIDPipe, ParseFilePipe, ValidationPipe or a pipe class of the application
error: could not translate /path/to/app (9 errors)
```

- 위치는 애플리케이션 루트(`--app`) 기준의 상대 경로이며, 1부터 세는 `file:line:column`입니다.
- `= help:` 줄은 진단에 도움말이 있을 때만 나옵니다. 여러 줄짜리 도움말(Nest 자신의 메시지, `NU0009`)은 첫 줄 아래에 들여 씁니다.
- 프론트엔드는 첫 문제에서 멈추지 않으므로 한 번의 실행으로 최대한 많은 문제를 보고합니다. 다만 TypeScript 오류(`NU0000`)와 프로젝트 오류(`NU0008`)는 나머지를 모두 멈춥니다. 타입 검사를 통과하지 않는 프로그램에서는 아무것도 번역하지 않기 때문입니다.
- 요약 줄 다음에는 nest-ultrafast가 아직 지원하지 않는 것을 미리 채워진 이슈로 여는 링크와 함께 `note:`가 나옵니다([진단 보고하기](#reporting-a-diagnostic)).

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

타입 검사는 애플리케이션의 TypeScript가 아니라 nest-ultrafast 자체의 TypeScript(6.0.3)로 합니다(TypeScript 7에는 불러올 컴파일러 API가 없습니다). 메이저 버전 사이에서 달라지는 것은 주로 tsconfig를 읽는 방식이므로, 0.3.0부터는 애플리케이션이 설치한 TypeScript의 규칙으로 tsconfig를 읽습니다.

- **TypeScript 5.x 설치.** tsconfig(`extends` 포함)가 정하지 않은 옵션 중 TypeScript 6이 바꾼 것은 TypeScript 5의 기본값을 씁니다. `strict`(와 `alwaysStrict`)는 false, `esModuleInterop`과 `allowSyntheticDefaultImports`는 TypeScript 5가 유도한 대로, `node_modules/@types` 패키지는 모두 포함, `target`/`module`/`moduleResolution`은 TypeScript 5가 유도한 대로, `noUncheckedSideEffectImports`는 false, `rootDir`은 TypeScript 5가 추론한 값입니다. `ignoreDeprecations`는 `"6.0"`입니다. TypeScript 5는 TypeScript 6의 폐기 예정 경고(`baseUrl`, `moduleResolution: node`)를 하나도 보고하지 않기 때문입니다.
- **TypeScript 6이나 7 설치, 또는 설치 안 함**: TypeScript 6이 읽는 대로 읽습니다(설치 안 함이면 각 오류의 도움말이 그렇게 말합니다).
- **TypeScript 4 설치**: TypeScript 6이 읽는 대로 읽습니다. 실제 앱 코퍼스에 TypeScript 4를 설치한 앱이 없고, 그런 표를 증명할 TypeScript 4 컴파일러도 없으며, 그 기본 target인 ES3는 TypeScript 6에서 설정할 수 없습니다.

메모리 안에서 출력하려고 `composite`는 끄지만, 그것이 함께 켜던 것(`declaration`, tsconfig 디렉터리의 `rootDir`)은 남깁니다. 그래서 `declarationMap`을 쓰는 composite 프로젝트도 더 이상 `TS5069`를 받지 않습니다(0.2.1의 nest-ultrafast 버그).

어떤 컴파일러 옵션으로도 끌 수 없는 것, 즉 5와 6 사이에 바뀐 TypeScript 체커의 차이는 오류로 남고, 도움말이 그 출처를 알려 줍니다.

```txt
error[NU0000]: TS2339: Property 'toUpperCase' does not exist on type 'never'.
  --> src/app/deploy/deploy.mapper.ts:627:38
   = help: the application installs TypeScript 5.9.3: nest-ultrafast type-checks with TypeScript 6.0.3, reading the tsconfig with TypeScript 5's defaults and rules; if the application's own `tsc` does not report this error, it comes from a TypeScript 5 -> 6 difference no compiler option turns off
```

[실제 앱 코퍼스](./verification#the-real-app-corpus)에서 앱 자체의 `tsc`는 통과하지만 여기서 멈추던 13개 중 12개가 이제 `NU0000`을 지납니다. 13번째가 위의 오류입니다. `NU0000`은 다른 무엇보다 먼저 프론트엔드를 멈추므로, 이 오류가 난 앱에는 그 뒤에 진단이 더 있을 수 있습니다.

## NU0001: 지원하지 않는 데코레이터 {#nu0001}

nest-ultrafast가 번역하지 않는 데코레이터, 사용했지만 호출하지 않은 데코레이터, `@Controller()` 없이 모듈에 등록한 컨트롤러, 또는 한 핸들러에 붙은 둘 이상의 라우트 데코레이터입니다. 번역하는 것은 `@Module`, 옵션 없는 `@Injectable()`, `@Controller`, 라우트 데코레이터, `@HttpCode`, `@Header`, NU0003의 파라미터 데코레이터, `@UseGuards`/`@UseInterceptors`/`@UsePipes`, 메타데이터 데코레이터, `ClassSerializerInterceptor`, 엔티티의 class-transformer `@Exclude`/`@Expose`/`@Transform`, 그리고 (M10, 0.4.0부터) 컨트롤러, 라우트 핸들러, DTO, 엔티티에 붙은 [`@nestjs/swagger`](./packages#nestjs-swagger) 데코레이터입니다. 프로바이더나 모듈에 붙으면 여전히 `NU0001`입니다.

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

모든 핸들러 파라미터에는 `@Param()`, `@Query()`, `@Body()`, `@Headers()` 중 정확히 하나가 필요하며 파이프(`ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`, `ValidationPipe`, 애플리케이션의 파이프 클래스, 그리고 M10부터 `ParseUUIDPipe`와 `errorHttpStatusCode`, `optional` 옵션)를 붙일 수 있습니다. 0.4.0(M10)부터 다음도 됩니다.

- **`@Req()` / `@Request()`**: 가드가 `getRequest()`로 받는 요청 객체. `method`, `url`, `originalUrl`, `path`, `headers`, `params`, `query`, `body`, 리터럴 이름의 `get(name)`/`header(name)`, 그리고 애플리케이션이 설정한 값(`req.user`)을 읽습니다.
- **`@Res()` / `@Response()`**: `{ passthrough: true }`이면 핸들러가 상태 코드, 헤더, 쿠키를 정하고 Nest가 반환값을 보냅니다. 없으면 핸들러가 `json`, `send`, `end`, `redirect`, `sendStatus`로 직접 응답을 보내며, Express 5의 `ETag`, freshness, `HEAD`, 콘텐츠 협상이 그대로입니다. 호출할 수 있는 것은 [`NU0004`](#nu0004)에 있습니다.
- **`createParamDecorator()`로 만든 애플리케이션의 데코레이터**: 선택적인 문자열 `data`와 파이프를 받습니다. 팩토리는 가드의 메서드처럼 읽고, 요청마다 가드와 인터셉터 다음에 실행합니다.
- 핸들러 파라미터의 **기본값과 구조 분해**(`@Query('page') page = '1'`, `@Body() { title }: Dto`).

`ValidationPipe`가 적용되는 DTO는 지원하는 class-validator 규칙만 사용해야 합니다.

```txt
error[NU0003]: `ParseArrayPipe` is not supported yet
  --> src/cats.controller.ts:14:24
error[NU0003]: `@Next` is not supported yet
  --> src/cats.controller.ts:20:9
error[NU0003]: `ValidationPipe` cannot validate `CreateCatDto` yet: it has `@IsEmail`
  --> src/cats.dto.ts:7:3
   = help: a DTO class has only fields without initializers, decorated with IsString, IsInt, IsNumber, IsBoolean, IsNotEmpty, IsOptional, Min, Max or Length of class-validator (without validation options)
```

## NU0004: 지원하지 않는 메서드 본문 {#nu0004}

라우트 핸들러, 프로바이더와 컨트롤러의 메서드, 라이프사이클 훅, 필드 초기화식은 정해진 JavaScript 부분집합을 쓸 수 있으며, 런타임의 JavaScript 값 타입 위의 Rust 코드로 컴파일됩니다.

- **문장:** 초기화식이 있는 `const`와 `let`, `if`/`else`, 블록, `return`, 표현식 문장, `X`가 `HttpException`이나 그 내장 하위 클래스인 `throw new X(...)`
- **표현식:** 리터럴, `undefined`, `NaN`, `Infinity`, 템플릿 리터럴, 파라미터와 지역 변수, `process.env.NAME`(M9부터: 바이너리가 시작할 때의 환경과 [`@nestjs/config`](./packages#nestjs-config)가 할당한 값. 쓰기와 계산된 이름은 보고됨), 상수 키로 읽는 프로퍼티, 대입(`=`, `+=`, `-=`), `++`/`--`, 산술, 비교, `===`, `!==`, `&&`, `||`, `??`, `!`, `?:`, 배열·객체 리터럴(스프레드 포함), `String()`, `Number()`, `JSON.stringify()`, `Promise.resolve()`, `Promise.all()`, `console.log`/`info`/`debug`/`error`/`warn`, `Object.assign()`, `node:crypto`의 `randomUUID()`
- **클래스:** `this.field`, `this.method()`, `this.provider.method()`, 그리고 애플리케이션 자신의 프로바이더가 아닌 클래스(엔티티, DTO)의 `new X(...)`
- **배열:** `push`, 그리고 화살표 함수를 받는 `find`, `findIndex`, `filter`, `map`
- **비동기:** `async` 메서드와 `await`. promise는 await하거나, 반환하거나, `Promise.resolve()`/`Promise.all()`에 넘기는 것만 가능합니다. 다른 곳에서는 reject된 채 버려질 수 있는데, 이는 Node를 크래시시키고 nest-ultrafast는 이를 재현하지 않습니다.
- **가드, 인터셉터, 파이프:** 추가로 `context.switchToHttp().getRequest()`, `Reflector` 조회, `map`/`tap`을 쓰는 `next.handle()`, `Date.now()`, `parseInt(s, 10)`, `isNaN(x)`, 배열의 `some`

0.4.0(M10)부터 다음도 됩니다. 모두 두 빌드 모드에서 V8의 의미 그대로입니다.

- **일상 문법:** 옵셔널 체이닝(`a?.b`, `a?.[k]`, `a?.m()`), `const`/`let`, `for...of`, 파라미터의 구조 분해(기본값과 rest 포함), 파라미터 기본값, 배열 spread, `for`, `while`, `do...while`, 배열과 문자열에 대한 `for...of`와 `break`/`continue`, `switch`, `typeof`, `instanceof`, `== null`
- **오류:** `await`를 지나도 JavaScript 순서를 지키는 `try`/`catch`/`finally`, 그리고 Nest의 500으로 응답하는 `throw new Error(message)`(`TypeError`, `RangeError` 등도). 잡은 오류는 다시 throw하고, `instanceof`로 검사하고, TypeScript가 `HttpException`이라고 아는 곳에서 읽을(`getStatus()`, `getResponse()`, `message`, `name`) 수 있습니다.
- **모듈 스코프:** 모듈 수준 `const`(시작할 때 Node의 로드 순서대로 한 번 평가), `enum`, `@nestjs/common`의 enum, 최상위 함수
- **클래스 모양:** 프로바이더와 컨트롤러의 생성자 본문, getter, static 필드와 메서드, 애플리케이션 클래스 사이의 상속(`super(...)`, `super.method()`)
- **Nest의 `Logger`:** 프로바이더나 컨트롤러의 필드 `logger = new Logger(X.name)`와 그 `log`/`error`/`warn`/`debug`/`verbose`/`fatal` 줄. 인자는 문자열, 숫자, 불리언, `null`, `undefined` 타입이어야 합니다.
- **`@Req()`와 `@Res()`의 요청과 응답**([`NU0003`](#nu0003) 참고): 응답 객체는 문장으로 호출하는 메서드의 수신자로만 씁니다(`res.status(201).json(value);`).

0.5.0(M11)부터:

- **잡은 오류, 정확하거나 거부:** 어떤 `catch` 바인딩이든 `e.message`, `e.name`, `String(e)`, `` `${e}` ``, `e.toString()`, `e?.message`, 그리고 `Logger` 줄(`this.logger.error('failed', e)`, `this.logger.error(e)`, 두 인자 중 두 번째인 `error()`의 `e.stack`)이나 `console`의 인자로 쓰는 바인딩. 실행 시점의 텍스트는 `HttpException`, 애플리케이션이 만든 오류, 이식한 패키지의 오류(jsonwebtoken, passport, `ConfigService.getOrThrow()`)에 대해 Node의 것입니다. V8이 텍스트를 만드는 오류면 요청이 500으로 답하고 로그 줄이 그렇게 알립니다([알려진 차이](./compatibility#behavior-that-is-not-reproduced)). 다른 속성(`e.code`), 바인딩을 함수에 넘기기, 저장하기, `typeof e`는 여전히 진단합니다.
- **내장 프로토타입의 이름**을 `any` 타입 값에서 읽기(`payload.sub`, `.at`, `.includes`): V8처럼 평범한 객체의 속성이거나, V8이 프로토타입의 함수를 줄 곳에서는 로그를 남기는 500입니다. `Object.prototype`의 이름(`toString`, `constructor`)은 여전히 진단합니다.
- **클래스 인스턴스를 받는 팩토리 파라미터:** `useFactory: (config: ConfigService) => ...`는 `inject`가 주는 것의 메서드를 부릅니다([`NU0005`](#nu0005)).

```txt
error[NU0004]: `e.code` of a caught error is not supported: it can be thrown again (`throw e`), tested with `instanceof`, read with `message`, `name`, `String(e)`, `` `${e}` `` and `toString()` (and `getStatus()`, `getResponse()` where it is an HttpException), and printed by `console` and `Logger`; other uses (other properties, passing it to a function or storing it) are not supported yet
  --> src/errors.controller.ts:17:14
```

(테스트 픽스처 `unsupported-exceptions`, `6ddc6c5`에서.)

```txt
error[NU0004]: the `**` operator is not supported yet
  --> src/cats.controller.ts:27:21
error[NU0004]: `work` is async: its promise must be awaited or returned here
  --> src/jobs.service.ts:13:5
   = help: a promise can be awaited, returned (from an async method, a method typed to return a promise, or a route handler), or passed to `Promise.all([...])`/`Promise.resolve()`; a promise left alone may reject unhandled, which crashes Node and which nest-ultrafast does not reproduce (cron's `job.stop()` and `job.fireOnTick()`, whose promises never reject, may stand alone as a statement)
```

(help 줄은 `5216f6b`의 프론트엔드가 쓰는 대로입니다. M17b부터 cron의 `stop()`과 `fireOnTick()`을 언급합니다.)

JavaScript 프로토타입이 제공하는 프로퍼티 이름(`toString`, `constructor`, `map`, `then` 등, `length`는 허용)은 거부합니다. 런타임은 자기 자신의 프로퍼티만 모델링하기 때문입니다.

**진입 파일이 아닌 파일의 최상위 코드**(0.15.0부터). Node는 로드하는 모든 파일의 최상위 문장을 모두 실행합니다. 바이너리는 진입 파일의 최상위를 코드로 실행하고, 다른 파일에서는 번역된 코드가 읽는 모듈 수준 값만 계산합니다. 나머지는 전에는 알리지 않고 실행하지 않았고, 이제는 문장이나 호출 위치의 `NU0004`입니다: 선언, import, export, 타입, 효과 없는 식이 아닌 모든 최상위 문장(`console.log()`, `process.env.X = ...`, 애플리케이션 함수 호출, `Logger.log()`, IIFE, `if`/`for`/`try`, `Object.assign()`이나 `list.push()` 같은 변경, `dayjs.extend()` 같은 패키지 호출, 최상위 `await`, `throw`), 계산이 애플리케이션 코드나 `console`, Nest의 `Logger`, `process`(`cwd()` 같은 읽기는 제외)를 호출하거나, 쓰인 자리에서 함수를 호출하거나, 대입하는 읽지 않는 `const`, `let`, `var`(`export default` 값과 CommonJS의 `module.exports = ...`도 같은 규칙이라 `export default registerAs(...)`는 그대로 됩니다), 그리고 모듈 수준 값 안의 `await`(전에는 위치 없는 lowering 오류로 `check`가 끝났습니다). 클래스도 같은 규칙이고 진입 파일의 클래스도 포함합니다. Node는 클래스가 정의될 때 static 부분을 실행하기 때문입니다: 번역된 코드가 읽지 않는 static 필드 중 초기화식에 그런 효과가 있는 것(`` `Plain.noted` is not supported yet: Node computes this static field when the class is defined, which calls `note()` of the application, ... ``)과, 효과가 있는 문장을 가진 `static { }` 블록(`` the static block of `Plain` is not supported yet ``)은 거부합니다. 순수한 static 필드(`static readonly X = 'x'`, `Reflector.createDecorator()`)와 번역된 코드가 읽는 static 필드(모듈 수준 값처럼 계산)는 동작합니다. 클래스의 static 부분 안에 있는 클래스 식(`static Inner = class { static { ... } }`)도 검사합니다. 내장 함수 호출은 반환하는 값 밖의 아무것도 바꾸지 않을 때만 효과가 아닙니다. `String()`, `Math.max()`, `JSON.parse()`, `Object.keys()`, `map()`/`filter()`/`slice()`, `new Map()`, `path.join()`, `fileURLToPath()` 같은 것은 통과하고, `push()`, `sort()`, `Object.assign()`, `map.set()`은 같은 계산이 만든 값에 쓸 때(`Object.assign({}, defaults)`, `[3, 1, 2].sort()`) 통과합니다. `list.push(4)`, `Object.assign(defaults, ...)`, `Object.assign(process.env, ...)`, `Reflect.set()`, `promise.then()`은 거부하고, `map()`/`forEach()`/`reduce()`의 콜백은 로드 시점 코드로 봅니다. 애플리케이션 함수의 태그된 템플릿(`` tag`x` ``)은 그 함수의 호출입니다. 객체 리터럴의 메서드, getter, setter는 호출될 때 실행되므로 `export const helpers = { hello() { console.log('hello') } }`는 통과합니다. 클래스나 `enum`이 정의될 때 실행되는 것도 효과가 있으면 같은 방식으로 거부합니다: 애플리케이션의 데코레이터(`` `@Handler()` is not supported yet: Node calls this decorator when `OnCreated` is defined, which calls `registry.push()`, ... ``), `extends` 식, 계산된 멤버 이름, `enum` 멤버. 패키지의 데코레이터와, 그것을 반환하거나 적용하기만 하는 애플리케이션의 데코레이터(`SetMetadata()`, `applyDecorators()`)는 동작합니다. `31fb6a2`부터 이 규칙은 애플리케이션 자신의 코드에 대한 최선의 노력(best-effort) 기본 거부(default-deny)입니다: 그런 코드는 모든 부분이 효과가 없는 형태의 명시적 목록(리터럴, 읽기, 대입이 아닌 연산자, 정의만 되는 함수와 클래스, 순수한 내장 함수, 패키지의 호출, 그리고 클래스나 `enum`이 정의되는 곳에서는 자기 코드에 효과가 없는 애플리케이션의 함수와 생성자)에 있을 때만 통과하도록 되어 있고, 호출이나 데코레이터가 닿는 함수는 TypeScript의 심볼로(별칭, 구조 분해, 객체 리터럴, 콜백의 원소를 거쳐) 찾습니다. 나머지는 모두 거부하며, 이유가 있으면 그것을 이름 붙이고 없으면 `` (the binary cannot tell that this has no effect) ``라고 씁니다. 그래서 전에는 통과하던 모든 대입 연산자(`*=`, `??=`), 별칭이나 구조 분해나 콜백의 매개변수로 닿는 `console.log`와 `Object.assign`, 별칭으로 닿거나 `applyDecorators()`가 적용하는 애플리케이션의 데코레이터, 효과가 있는 패키지 데코레이터의 인자, 최상위 `using`도 거부합니다. `51807df`부터는 후보의 세 번째 검증이 찾은, 문법이 순수하다고 보던 일곱 형태도 거부합니다: 기존 객체의 `Object(x)`, 지역 객체의 멤버를 거친 쓰기(`o = { s: shared }`일 때 `o.s.a = 7`), 다시 대입한 `let`, `any` 타입의 콜백, 나중에 함수를 부르는 내장 함수(`randomBytes(4, cb)`), 쓰기 플래그를 준 `readFileSync()`, 점으로 이은 `namespace A.B { }`. 출처를 알 수 없는 데코레이터(`@(decorators.get('c')!)`)는 패키지의 것이 아니라 그대로(`` the binary cannot tell where this decorator comes from ``) 보고합니다. `61d7f90`부터는 Node가 꾸미는 대상 자리에 넣는 값을 돌려줄 수 있는 애플리케이션의 데코레이터도 거부합니다(`` `@Wrap()` is not supported yet: Node defines the method `greet` of `Util` with the property descriptor this decorator can return (`({ ...d, value: () => 'wrapped' })`), and the binary does not run the application's decorators ``, 그리고 서브클래스를 돌려주는 클래스 데코레이터. `applyDecorators()`는 @nestjs/common 12.6.1부터 그런 결과를 넘겨주며, `af8ffbf`부터는 애플리케이션이 `applyDecorators`를 `const`, 구조 분해, 조건식에 담아도 마찬가지입니다). 효과가 있는, 읽지 않는 값의 구조 분해 패턴의 기본값과 계산된 키도 마찬가지입니다(`` `{ z = make() }` is not supported yet: Node destructures it when its file loads, running the default `make()` of its pattern when that member is `undefined`, ... ``). 아무것도 돌려주지 않거나 `undefined`, `null`(reflect-metadata의 `Reflect.decorate`는 둘 다 무시합니다), `void`로 선언된 `Reflect.defineMetadata()` 같은 호출, 또는 (`af8ffbf`부터) 아무것도 돌려주지 않는 애플리케이션 함수의 호출을 돌려주는 데코레이터와 매개변수 데코레이터는 동작합니다. 다른 검사가 이미 거부한 문장(dotenv의 `NU0006`, 패키지의 `NU0010`)은 한 번만 보고하고, 다른 진단이 있는 애플리케이션에서는 코드가 이름을 부르는 읽지 않는 값을 그 코드가 컴파일될 때까지 보고하지 않습니다(그 값을 읽는 코드가 거부된 코드일 수 있기 때문입니다). 그 문장들을 Node의 순서대로 정확히 실행하는 것은 이후 마일스톤입니다. 그때까지 이 규칙이 보지 못하는 것(패키지의 코드, getter, 변환, 이터레이터처럼 JavaScript가 암묵적으로 부르는 애플리케이션 코드, 그리고 최선의 노력 검사가 아직 순수하다고 보는 형태)은 [알려진 차이](./compatibility#behavior-that-is-not-reproduced)입니다. 테스트 `module_statements.rs`에서, `22a6fca` 기준(다음 두 개는 `193ec39`, 마지막 두 개는 `31fb6a2` 기준):

```txt
error[NU0004]: the assignment to `process.env.MODE` at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet
  --> src/startup.ts:7:1
error[NU0004]: `counter` is not supported yet: Node computes it when its file loads, which creates `Counter` of the application, and the binary computes only the module-level values that translated code reads, which `counter` is not
  --> src/values.ts:10:17
error[NU0004]: `n` is not supported yet: Node computes it when its file loads, which calls `list.push()`, and the binary computes only the module-level values that translated code reads, which `n` is not
  --> src/values.ts:6:11
error[NU0004]: `@Handler()` is not supported yet: Node calls this decorator when `OnCreated` is defined, which calls `registry.push()`, and the binary does not run the code of the application's decorators: it reads the metadata of Nest's decorators and of those made with `SetMetadata()`, `applyDecorators()`, `createParamDecorator()` or `Reflector.createDecorator()`
  --> src/decorators.ts:43:1
error[NU0004]: `e` is not supported yet: Node computes it when its file loads, which can assign `process.env.MODE` (`??=`), and the binary computes only the module-level values that translated code reads, which `e` is not
  --> src/side.ts:6:12
error[NU0004]: `@Combo()` is not supported yet: Node calls this decorator when `F` is defined, which calls `registry.push()`, and the binary does not run the code of the application's decorators: it reads the metadata of Nest's decorators and of those made with `SetMetadata()`, `applyDecorators()`, `createParamDecorator()` or `Reflector.createDecorator()`
  --> src/handlers.ts:18:1
```

**Server-sent events**(M20, 0.16.0부터). `@Sse()` 핸들러는 RxJS의 `interval(ms)`, `timer(ms)`, `of(...values)`, `from(array)`, `EMPTY`로 만들고 `map`, `filter`, `take`, `tap`을 붙인 Observable을 반환합니다([기능](./features#sse)). 그 밖의 형태는 쓴 위치의 진단입니다. 다른 RxJS 함수나 연산자, 스케줄러나 `interval()`/`timer()`의 두 번째 인수, `Date`를 받는 `timer()`, 배열이 아닌 것의 `from()`, 펼침 인수, 변수에 담거나 핸들러의 반환값이 아닌 곳에 쓴 Observable(NU0004); `@Sse()`의 옵션(읽기를 멈춘 클라이언트에만 작동하는 `maxPendingDataLength`)과 `@Sse()` 라우트의 메서드, 컨트롤러, 애플리케이션 수준 인터셉터(NU0001); 그런 라우트의 `@Res()`(NU0003). `crates/nest-ultrafast-cli/tests/sse.rs`의 결과입니다.
각각 같은 도움말이 붙습니다(여기서는 한 번만 보입니다).

```txt
error[NU0001]: the options of `@Sse()` are not supported yet
  --> src/app.module.ts:14:13
   = help: an `@Sse()` handler returns an Observable of RxJS built from `interval(ms)`, `timer(ms)`, `of(...values)`, `from(array)` or `EMPTY`, optionally with `.pipe(...)` and the operators `map`, `filter`, `take` and `tap`
error[NU0004]: only the RxJS operators `map(callback)`, `filter(callback)`, `take(count)` and `tap(callback)` are supported in an `@Sse()` handler yet
  --> src/app.module.ts:17:60
error[NU0004]: `interval()` takes one number of milliseconds here
  --> src/app.module.ts:19:55
error[NU0004]: `from()` takes one array here
  --> src/app.module.ts:23:47
error[NU0004]: an Observable is supported here only as the value the `@Sse()` handler returns
  --> src/app.module.ts:27:50
error[NU0003]: `@Res()` on an `@Sse()` route is not supported yet
  --> src/app.module.ts:29:5
error[NU0001]: an `@Sse()` route with `@UseInterceptors()` is not supported yet
  --> src/app.module.ts:30:3
```


## NU0005: 지원하지 않는 모듈 메타데이터나 프로바이더 {#nu0005}

모듈은 `imports`, `providers`, `controllers`, `exports`를 가진 `@Module()` 클래스이고, 프로바이더는 `@Injectable()` 클래스, `APP_*` enhancer, 커스텀 프로바이더이며, imports는 모듈이나 애플리케이션의 동적 모듈입니다([모듈](./overview/modules) 참고).

```txt
error[NU0005]: dynamic modules of packages are not supported yet (`ScheduleModule.forRoot()`)
  --> src/app.module.ts:108:5
error[NU0005]: `durable` in a custom provider is not supported yet
  --> src/app.module.ts:7:62
```

(첫 줄은 nest-ultrafast가 아직 지원하지 않는 `@nestjs/schedule`을 쓰는 실제 앱 idenplane의 `check` 결과이고, 둘째 줄은 `crates/nest-ultrafast-cli/tests`의 `unsupported` 픽스처에서 나온 것입니다.)

모듈을 해석한 뒤에는 해석 결과만 알 수 있는 것도 보고합니다. 예를 들어 메서드를 호출하는 곳에 주입된 값(클래스 타입에 `useValue: mockService`)입니다. M11부터 팩토리는 클래스 인스턴스를 받을 수 있습니다. 클래스로 타입을 붙인 파라미터(`(config: ConfigService) => ...`)는 `inject`가 지정한 인스턴스를 받아 그 메서드를 부를 수 있습니다. 팩토리가 값으로 읽는 파라미터에 인스턴스가 오거나, 메서드를 부르는 파라미터에 값이 오면 여기서 보고합니다.

## NU0006: 지원하지 않는 부트스트랩 {#nu0006}

엔트리 파일(`nest start`가 찾는 방식으로 찾음, [`NU0008`](#nu0008) 참고)은 부트스트랩 함수를 선언하고 한 번 호출해야 합니다. 그 안에는 `const app = await NestFactory.create(RootModule);`, 선택적으로 `app.useGlobalPipes/Guards/Interceptors(new X())`, `app.setGlobalPrefix(prefix, { exclude })`, `app.enableShutdownHooks()`, 그리고 `[await] app.listen(port)`가 옵니다. `await app.listen()` 뒤의 문장은 서버가 listen을 시작한 뒤 실행됩니다.

0.3.0부터는 실제 앱이 쓰는 형태도 지원하며, 각각 차등 테스트와 `difftest/startup.mjs`가 두 빌드 모드에서 실제 Nest 12.6.3과 비교합니다([검증](./verification#current-result)).

- **함수와 호출**: `async function bootstrap()`이나 async 화살표 함수의 `const`, export하거나 앱의 다른 파일에서 import한 것. `bootstrap();`, `void bootstrap();`, ES 모듈의 `await bootstrap();`, 또는 `bootstrap().catch(handler)`. 핸들러는 `console` 줄(`console.error`, `console.log` 등, Node가 쓰는 그대로)과 `Logger` 줄을 쓸 수 있지만, 오류는 읽을 수 없습니다. 오류의 메시지와 스택은 Node의 텍스트이므로 `console.error(err)`나 `err.message`는 `NU0006`입니다. 핸들러는 `process.exitCode`를 정할 수 있으며, `process.exit()`이나 `process.exit(n)`으로 끝나야 합니다. 그러면 실패한 시작(훅이 throw, 잘못됐거나 사용 중인 포트, 해석되지 않는 호스트, `listen()` 뒤의 throw)은 Node처럼 그 상태 코드로 종료합니다.
- **`const`**: 리터럴, `process.env` 읽기, 그것들로 만든 식, 그것들의 배열. 엔트리 파일, 부트스트랩이 있는 파일, 함수 안에서.
- **포트**: 숫자, `process.env.NAME`(단독, 또는 `??`나 `||` 기본값), 그것을 감싼 `Number(...)`나 `parseInt(..., 10)`, 그런 값을 담은 `const`, 또는 `ConfigService`의 값(아래). Node의 `server.listen()` 규칙을 따릅니다. **호스트**, `app.listen(port, host)`: 문자열, `const`, `process.env.NAME`(단독, `??`, `||`), 또는 `ConfigService`의 값. `await app.getUrl()`은 Nest와 같습니다(`0.0.0.0`은 `127.0.0.1`, `::`는 `[::1]`).
- **`app.get()`**(`listen()` 전): `get`과 `getOrThrow`(중첩 키, 기본값, `{ infer: true }`)를 쓰는 `app.get(ConfigService)`(타입 인자가 있어도 됨), 그리고 앱이 제공하는 클래스의 `app.get(SomeService)`. 그 동기 메서드는 컨트롤러가 받는 것과 같은 인스턴스에서 실행됩니다.
- **Nest의 `Logger`**: 엔트리 파일이나 부트스트랩의 `new Logger()`, `new Logger(context)`, 그 `log`/`error`/`warn`/`debug`/`verbose`/`fatal` 줄과 정적 `Logger.*` 줄. `logger` 옵션(레벨 배열, `true`, `false`), `bufferLogs`, `app.useLogger(false | levels | new Logger(ctx))`, `app.flushLogs()`, `NEST_LOG_LEVEL`. 줄은 바이너리 고유의 형태로 stderr에 갑니다([알려진 차이](./compatibility#behavior-that-is-not-reproduced)).
- **CORS**: `app.enableCors()`, `app.enableCors(options)`, `NestFactory.create()`의 `cors` 옵션. `cors` 미들웨어(2.8.6) 자체의 의미를 따릅니다. `origin`은 `'*'`, 문자열, `true`, 문자열 배열이고, `methods`, `allowedHeaders`/`headers`, `exposedHeaders`, `credentials`, `maxAge`, `preflightContinue`, `optionsSuccessStatus`이며, 각각 빌드 시점에 알 수 있어야 합니다.
- **생성 옵션**: `abortOnError`와 `bufferLogs`는 어느 값이든 받습니다(0.10.0(M16)부터, `abortOnError`는 Nest의 ExceptionsZone처럼 동작합니다. `create()`나 애플리케이션의 동기 메서드에서 throw하면 버퍼의 줄을 출력하고 `.catch()` 핸들러 없이 상태 1로 시작을 끝내거나, `false`에서는 애플리케이션에 닿습니다. `false`에서 바이너리가 시작할 때 거부할 호출을 감싼 `try`는 `NU0006`입니다). 전역 접두사는 리터럴과 `const`로 빌드 시점에 계산할 수 있습니다.
- **`main`에서는(M23) 부트스트랩 함수가 없는 `main.ts`도 됩니다**: 엔트리 파일의 최상위에 쓴 `const app = await NestFactory.create(...)`. 그 파일 자신의 문장만 `app`을 읽을 수 있습니다. `app.get(X)`가 돌려주는 것의 메서드를 그 자리에서 부를 수도 있습니다: `app.listen(app.get(ConfigService).get('PORT'))`. 컨테이너가 만든 인스턴스에서는 메서드만 부를 수 있고, 속성을 읽거나 구조 분해하거나 다른 곳에 넘기면 `NU0006`입니다(`` `name` of what `app.get(Svc)` returns is not supported yet: of an instance the container made, only methods can be called (`app.get(Svc).method()`) ``).

**0.9.0(M15)부터 부트스트랩은 애플리케이션 코드입니다.** 위의 형태로 설명되지 않는 부트스트랩은 애플리케이션의 다른 코드처럼 번역되고([`NU0004`](#nu0004)의 부분 집합), `app`은 값입니다. 진입 파일의 문장은 async 함수 하나가 되고, `bootstrap()`과 그것이 부르는 함수는 평범한 함수이며, `NestFactory.create()`와 애플리케이션의 메서드는 코드가 부르는 그 자리에서 실행됩니다. 그래서 `app`을 받는 헬퍼, 그것을 돌려주는 `createApp()`, `try` 안에서 대입하는 `let app`, `if`, 반복문, `bootstrap().then(() => ...)`, 어떤 값이든 받는 `app.listen(port, host, callback)`, 시작할 때 계산한 CORS 옵션이 동작합니다. `useGlobal*()`, `setGlobalPrefix()`, `enableShutdownHooks()`는 빌드할 때 고정되며, 그런 호출은 소스 순서대로 정확히 한 번 실행되어야 하고 아니면 그 호출을 짚어 시작이 실패합니다. Express의 설정, 바디 파서, `rawBody`, `useStaticAssets()`, 애플리케이션 자체의 로거, helmet과 cookie-parser를 포함한 `app.use()` 미들웨어도 지원합니다. [전체 목록](./compatibility#bootstrap)을 참고하세요. 부트스트랩 코드의 진단은 문장마다 보고됩니다.

아직 지원하지 않는 것은 이유와 함께 진단이 됩니다. 프로브 앱(`difftest/apps/bootstrap-config`를 복사하고 `main.ts`를 아래처럼 바꾼 것, `4582fe2` 기준, 도움말 줄은 생략)의 결과입니다.

```ts [src/main.ts]
import { ConfigService } from '@nestjs/config';
import { NestFactory } from '@nestjs/core';
import type { NestExpressApplication } from '@nestjs/platform-express';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule, { rawBody: true });
  const config = app.get(ConfigService);
  app.enableCors({ origin: (origin, done) => done(null, true) });
  app.setGlobalPrefix(config.get('PREFIX') ?? 'api');
  app.enableVersioning();
  app.set('query parser', 'extended');
  process.on('SIGTERM', () => void app.close());
  await app.listen(process.argv[2] ?? 3000);
}

bootstrap().then((value) => console.log('started', value));
```

```txt
error[NU0006]: `.then()` is supported here as `.then(() => { ... })` without parameters and `.catch(handler)` last
  --> src/main.ts:17:13
error[NU0006]: the global prefix must be known when the application is built here: a string, or an expression of literals and `const`s of them (not `process.env` or a value of `ConfigService`, read when the binary starts: the prefix is part of every route's path, which nest-ultrafast fixes when it builds)
  --> src/main.ts:10:23
error[NU0006]: an `origin` function of the CORS options is not supported yet: the `cors` middleware calls it per request with a callback
  --> src/main.ts:9:20
error[NU0006]: `app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet
  --> src/main.ts:11:3
error[NU0006]: `query parser` 'extended' is not supported yet: Express then parses `req.query` with qs (nested objects and arrays), which is not reproduced; its default 'simple' and `false` are
  --> src/main.ts:12:27
error[NU0006]: `process.on()` is not supported: the binary has no `process` events (`unhandledRejection`, `uncaughtException`, `warning`, signals other than `app.enableShutdownHooks()`'s), so the handler would never run
  --> src/main.ts:13:3
error[NU0006]: `process.argv` is not supported: the binary is started with its own command line, not `node dist/main.js ...`, so a dispatch on the arguments would see other values
  --> src/main.ts:14:20
```


`rawBody: true`는 M15부터 받아들입니다. 그 밖에도 이유와 함께 진단하는 것: `process.exit()`로 끝나지 않는 `.catch()` 핸들러, Express의 것이 아닌 HTTP 어댑터(`main`에서는(M23) Fastify의 어댑터도 지원, 아래), 두 번째 `NestFactory.create()`, Sentry와 OpenTelemetry 설정, undici의 `setGlobalDispatcher()`, worker thread와 cluster, `app.get(Logger)`(실제 Nest도 거기서 throw), 다른 패키지의 로거(`useLogger(app.get(PinoLogger))`), `logger` 옵션의 로거 객체와 모듈이 여럿인 `bufferLogs`의 애플리케이션 로거(Nest의 `InstanceLoader` 순서), `ConsoleLogger` 하위 클래스, `useGlobalFilters()`, 다른 Express 설정, 다른 패키지의 미들웨어(compression, express-rate-limit, morgan, pino), 미들웨어가 마지막에 하지 않는 `next()`, 호출이 돌려주는 미들웨어, `httpsOptions`(바이너리는 HTTP만 제공), 그리고 M16부터는 빌드가 계산할 수 없는 Swagger 설정 형태(시작할 때 계산한 인자, 읽거나 바꾸는 문서, 함수 옵션. [Swagger 설정](./packages#swagger-setup) 자체는 M16부터 지원하며, 0.10.0으로 배포).

**Fastify 위의 애플리케이션**(M23, `main`에 있고 아직 배포하지 않음. 0.17.2는 어댑터 자체를 거부합니다). [`@nestjs/platform-fastify`](./packages#nestjs-platform-fastify)의 `NestFactory.create(AppModule, new FastifyAdapter())`는 Nest 12.6.2부터 지원하며, Express가 응답하는 방식으로만 재현한 것은 거기서 거부합니다. 요청 제한을 건 `@Res()` 라우트와 `@Sse()` 라우트가 있고 `main.ts`가 `app.enableCors()`와 `app.enableShutdownHooks()`를 부르는 프로브 앱입니다(`f15279f` 기준, 도움말 줄은 생략).

```txt
error[NU0010]: `@nestjs/throttler` is not supported in an application on Fastify: its guard is reproduced on Express's request and response
  --> src/app.module.ts:2:49
error[NU0006]: `app.enableCors()` is not supported on Fastify: CORS is reproduced as the `cors` package of Express answers, not as @fastify/cors does
  --> src/main.ts:6:1
error[NU0006]: `app.enableShutdownHooks()` is not supported on Fastify: how Fastify closes its connections is not reproduced
  --> src/main.ts:7:1
error[NU0003]: `@Res()` is not supported on Fastify yet: what a handler does with Fastify's reply is not reproduced
  --> src/app.module.ts:10:7
error[NU0001]: `@Sse()` is not supported on Fastify yet
  --> src/app.module.ts:14:3
```

Fastify에서 이유와 함께 거부하는 것은 더 있습니다. 어댑터의 옵션(``the option `logger` of `new FastifyAdapter()` is not supported yet: Fastify's defaults are reproduced``)과 시작할 때 고르는 어댑터, `app.use()`, `app.register()`, `app.inject()`, `app.useBodyParser()`, `app.getHttpAdapter()`, `NestFactory.create()`의 `cors`, `rawBody: true`, `bodyParser: false`, `forceCloseConnections: true`, `instrument` 옵션, 그 자리에 쓰지 않은 `app.listen()`의 호스트, `SwaggerModule`과 파일 업로드, 그리고 어떻게 import하거나 다시 내보내든 Express에서 재현한 다른 패키지입니다. 메시지까지 포함한 전체 목록: [Applications on Fastify](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#applications-on-fastify).

**`ConfigModule.forRoot()` 밖의 env 파일**(0.15.0부터). 바이너리의 `process.env`는 env 파일을 [`@nestjs/config`](./packages#nestjs-config)의 `ConfigModule.forRoot()`에서만 받으며, 이것은 애플리케이션의 어떤 코드보다 먼저 파일을 읽습니다. Node가 실행하는 파일에서 그 밖의 방법으로 읽는 것은 어느 파일이든, 어디에 있든(최상위, 부트스트랩, 생성자, 필드 초기화, 메서드) import나 호출 위치의 `NU0006`입니다: `import 'dotenv/config'`와 그 `require()`나 `import()`, 어떤 import 형태나 별칭, 다시 내보내기로든 부르는 dotenv의 `config()`, `configDotenv()`, `populate()`, `require('dotenv')`(타입이 없어 그 값으로 무엇을 하는지 따라갈 수 없음), 그리고 dotenv-expand, dotenv-flow, @dotenvx/dotenvx의 같은 읽기. 전에는 부트스트랩 안의 `dotenv.config()`만 거부했고, 나머지는 알리지 않고 실행하지 않았습니다. Node의 `process.env`가 바뀌지 않으므로 그대로 두는 것: `import 'dotenv'`, 타입 import, 문자열의 `parse()`, 그리고 `node dist/main.js`가 로드하지 않는 파일(TypeORM CLI 데이터 소스, 시드, 테스트). 프로브 앱(`import 'dotenv/config'`가 있는 `main.ts`, `dotenv.config()`를 부르는 설정 파일, `loadEnv`로 import한 `config`를 생성자에서 부르는 프로바이더. `cd85c83`에서):

```txt
error[NU0006]: `loadEnv()` (`config()` of dotenv) is not supported yet: it loads env files into `process.env`, and the binary does not run dotenv; env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application
  --> src/app.module.ts:8:5
error[NU0006]: `dotenv.config()` is not supported yet: it loads env files into `process.env`, and the binary does not run dotenv; env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application
  --> src/database.config.ts:3:1
error[NU0006]: `import 'dotenv/config'` is not supported yet: it loads env files into `process.env` when its file loads, and the binary does not run dotenv; env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application
  --> src/main.ts:1:1
```

**독립 실행형 애플리케이션 컨텍스트**(M19, 0.16.0부터). `NestFactory.createApplicationContext()`를 `get()`, `select()`, `resolve()`, `init()`, `close()`, `useLogger()`, `flushLogs()`와 함께 지원합니다([기능](./features#standalone-context)). 바이너리가 재현하지 않는 것은 호출이나 옵션 자리의 `NU0006`이며, 저마다 이유가 붙습니다. 어느 모듈도 제공하지 않는 토큰이나 모듈 클래스는 컨텍스트에서는 빌드 오류가 아닙니다. Nest가 호출이 실행될 때 `UnknownElementException`이나 `UnknownModuleException`을 던지듯 바이너리도 그렇게 합니다(빌드가 `get()`을 해석하는 HTTP 애플리케이션에서는, 제공되지 않는 클래스가 여전히 위치가 표시된 [`NU0009`](#nu0009)입니다). probe 앱(`ctx.module.ts`에 동적 모듈의 `const`를 가져오는 `CtxModule`, `loose.module.ts`에 아무도 가져오지 않는 동적 모듈. 테스트 `standalone_context.rs`, `82e1cab`에서. help 줄은 생략):

```ts [src/main.ts]
import { NestFactory } from '@nestjs/core';
import { CtxModule, CtxService } from './ctx.module';
import { LOOSE, LooseModule } from './loose.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(CtxModule);
  app.get(CtxService, { each: true });
  app.get(CtxService, { strict: Boolean(process.env.STRICT) });
  app.get(CtxModule);
  app.select(CtxModule, { abortOnError: false });
  app.select(LooseModule.register());
  app.select(LOOSE);
  await app.select(CtxModule).init();
  app.enableShutdownHooks();
  await app.close();
}
bootstrap();
```

```txt
error[NU0006]: `{ each: true }` of `app.get()` is not supported yet: Nest then returns every instance of the token, as an array
  --> src/main.ts:7:25
error[NU0006]: `strict` of `app.get()` must be `true` or `false` written here
  --> src/main.ts:8:33
error[NU0006]: `app.get(CtxModule)` of a module class is not supported: Nest returns the module's own instance, which nest-ultrafast does not make
  --> src/main.ts:9:11
error[NU0006]: the options of `app.select(module, options)` are not supported yet: `{ abortOnError }` there exists from @nestjs/core 12.3.0 on (before, Nest ignores it) and wraps the selected context in its own `ExceptionsZone`
  --> src/main.ts:10:25
error[NU0006]: `app.select()` takes a module class or the `const` holding a dynamic module the modules import (`imports: [dynamicModule]`) here: Nest finds a dynamic module by the object the `imports` hold, so one made in the call is never found
  --> src/main.ts:11:14
error[NU0006]: `init()` of a context `app.select()` returned is not supported yet: Nest's selected context is a context of its own (its `init()` runs the hooks again, its `useLogger()` flushes nothing); call it on the context `NestFactory.createApplicationContext()` returned
  --> src/main.ts:13:9
error[NU0006]: `app.enableShutdownHooks()` on a standalone application context is not supported yet: the binary listens for shutdown signals while an HTTP application serves
  --> src/main.ts:14:3
error[NU0006]: `app.select(LOOSE)` selects a dynamic module that no module of the application imports: Nest throws its `UnknownModuleException` there, naming the dynamic module's class, which nest-ultrafast does not work out
  --> src/main.ts:12:3
```

그 밖에도 진단합니다: `createApplicationContext()`의 HTTP 옵션, `instrument`, `forceConsole`, 두 번째 컨텍스트, 루트로 준 모듈 메타데이터나 패키지의 모듈, 그 자리에 쓰지 않은 `get()`의 옵션, 빌드가 어느 컨텍스트에서 실행되는지 알 수 없는 `{ strict: true }`, 프로바이더가 클래스나 별칭인 문자열 토큰의 `get()`, 선택된 컨텍스트에서의 `useLogger()`, `flushLogs()`, `close()`, promise를 보관하거나 읽는 `close()`, 그리고 HTTP 애플리케이션인데 `INestApplicationContext` 타입으로 받은 값을 통한 `init()`/`close()`.

`NestFactory.create(RootModule, options)`는 옵션을 하나씩 읽습니다. [`@nestjs/observe`](./packages#nestjs-observe)의 `instrument: ObserveInstrument`(`nest new`가 쓰는 형태), 위의 옵션들, M15부터 어느 값이든 받는 `bodyParser`와 `rawBody`, M20부터 어느 값이든 받는 `forceCloseConnections`, 그리고 Nest 기본값으로 준 Nest 옵션은 아무것도 바꾸지 않으므로 받아들입니다(`autoFlushLogs: true`, `preview: false`, `return503OnClosing: false`, `snapshot: false`). 그 밖의 옵션이나 값은 이유와 함께 그 옵션 위치의 진단이 됩니다. 테스트 픽스처 `crates/nest-ultrafast-cli/tests/fixtures/unsupported-create-options`의 결과입니다(`4582fe2` 기준).

```txt
error[NU0006]: `ObserveModule` of @nestjs/observe is not an instrument
  --> src/main.ts:6:17
error[NU0006]: a logger object as the `logger` option of `NestFactory.create()` is not supported: Nest then writes its `InstanceLoader` lines through it, one per module in the order its injector settles each module's promises, which nest-ultrafast does not reproduce; the option takes an array of log levels, `true` or `false` written here, and the application's own logger is supported from `app.useLogger(app.get(AppLogger))` on, after `NestFactory.create()`
  --> src/main.ts:9:5
error[NU0006]: `snapshot` of `NestFactory.create()` must be `true` or `false` here
  --> src/main.ts:10:15
error[NU0006]: `unknownOption` is not an option of `NestFactory.create()` that nest-ultrafast supports
  --> src/main.ts:11:5
```

## NU0007: 지원하지 않는 클래스 멤버 {#nu0007}

프로바이더나 컨트롤러에는 필드, 메서드, `@Inject()` 프로퍼티, 그리고 파라미터를 주입받는 생성자가 올 수 있습니다. 0.4.0(M10)부터 생성자 본문, getter, static 필드와 메서드도 되고, 애플리케이션의 클래스를 상속할 수 있습니다. 모듈 클래스에는 static 메서드(동적 모듈)만 올 수 있습니다.

```txt
error[NU0007]: setters are not supported yet
  --> src/cats.service.ts:12:3
```

그 밖에 [`@nestjs/passport`](./packages#nestjs-passport)의 `PassportStrategy()`와 `AuthGuard()`가 아닌 패키지 클래스나 믹스인 상속(`only a class of this application can be extended here`), `AuthGuard()`의 `getRequest()`, `getResponse()`, `getAuthenticateOptions()`, `logIn()`, `options` 바꾸기, 기반 클래스의 데코레이터가 붙은 메서드, 패키지의 주입 데코레이터(`@InjectRepository`), 지원하지 않는 패키지의 서비스도 해당합니다.

## NU0008: 프로젝트 설정 {#nu0008}

애플리케이션 루트를 Nest 프로젝트로 읽을 수 없습니다. 0.3.0부터 프론트엔드는 tsconfig와 엔트리 파일을 `nest build`, `nest start`와 같은 방식으로 읽습니다.

- **nest-cli.json**: 애플리케이션 디렉터리의 `nest-cli.json`이나 `.nest-cli.json`. 없으면, 그 디렉터리를 `root`로 하는 `projects`가 있는 상위의 [Nest 모노레포](https://docs.nestjs.com/cli/monorepo) 워크스페이스(`--app apps/admin`은 `nest build admin`처럼 `admin` 프로젝트를 읽음).
- **tsconfig**: `compilerOptions.tsConfigPath`, 없으면 tsc 빌더의 `configPath`, 없으면 `tsconfig.build.json`, 없으면 `tsconfig.json`. 솔루션 형태 tsconfig(Nx가 쓰는 `files: []`와 `references`)는 프로그램이 아닙니다. 엔트리 파일을 담은 첫 번째 참조 프로젝트가 프로그램이며, 그것만 타입 검사합니다.
- **엔트리 파일**: `entryFile`과 `sourceRoot`는 빌드 출력의 파일을 가리킵니다(`nest start`는 `<outDir>/<sourceRoot>/<entryFile>.js`, 없으면 `<outDir>/<entryFile>.js`를 실행). 엔트리는 TypeScript가 그 파일로 컴파일하는 소스 파일입니다. 그런 출력이 없으면(outDir 없음, 다른 빌더) `<sourceRoot>/<entryFile>.ts`입니다.

```txt
error[NU0008]: entry file src/backend/src/server.ts is not part of the TypeScript program
  --> src/backend/src/server.ts:1:1
   = help: check `sourceRoot`/`entryFile` in nest-cli.json and `include` in tsconfig; `nest start` runs dist/src/backend/src/server.js, else dist/backend/src/server.js, and no source file compiles to either
```

그 밖의 메시지: `no tsconfig.json in the application root`, 솔루션 tsconfig가 참조하는 어느 프로젝트의 프로그램에도 없는 엔트리, 존재하지 않는 `tsConfigPath`, `cannot parse nest-cli.json`. [실제 앱 코퍼스](./verification#the-real-app-corpus)에서 여기서 멈추던 앱 3개는 이제 지나갑니다.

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

`@nestjs/swagger`(M10, 0.4.0부터)의 데코레이터는 클래스를 정의할 때 인자를 실행하므로 그 인자를 확인하고, `nest-cli.json`의 컴파일러 플러그인도 확인합니다. 테스트 픽스처 `crates/nest-ultrafast-cli/tests/fixtures/unsupported-swagger`의 결과입니다(`56d7118` 기준, 11개 중 3개, `help` 줄은 생략. M16부터 그 `@nestjs/swagger` 플러그인 항목은 받아들입니다).

```txt
error[NU0010]: the compiler plugin `@nestjs/graphql` is not supported: with the tsc builder it rewrites the JavaScript that `nest build` emits, which the build does not reproduce
  --> nest-cli.json:7:17
error[NU0010]: `@ApiProperty()`: `CONFIG.docs!` could be `null` or `undefined` when this decorator runs: nest-ultrafast reads properties of enums, classes, namespace imports and object literal `const`s here
  --> src/cat.dto.ts:18:31
error[NU0010]: `@ApiTags()` takes tag names (strings) here: for an object, @nestjs/swagger reads `name` and warns about `parent` and `kind` when the class is defined
  --> src/cats.controller.ts:13:10
```

`@nestjs/swagger`의 것을 뺀 컴파일러 플러그인은 tsc나 webpack 빌더에서 모두 진단합니다. 이 빌더들은 플러그인 코드를 출력 JavaScript에 넣기 때문입니다. M16부터 빌드는 tsc 빌더에서 `nest build`처럼 `@nestjs/swagger` 플러그인으로 애플리케이션을 내보냅니다(webpack이나 tsconfig `paths`에서는 여전히 `NU0010`). swc 빌더에서는 플러그인이 `metadata.ts`만 만들므로 빌드가 받아들입니다.

0.5.0(M11)부터 swagger 인자는 축약 속성, 객체 리터럴 spread, 리터럴 인덱스의 배열 요소, 정규식의 `source`와 `flags`, 원시값의 `+`, 배열 리터럴 `const`의 spread를 거쳐 리터럴 값을 읽어도 됩니다([패키지](./packages#nestjs-swagger)). 그 이웃 형태는 위치와 함께 남습니다. 픽스처 `crates/nest-ultrafast-cli/tests/fixtures/swagger-values`에서(`6ddc6c5`, 열 개 중 세 개, `help` 줄 생략):

```txt
error[NU0010]: `@ApiProperty()`: `OPTIONS` is not a string, number or boolean: `+` takes only those here (it converts other values by calling their methods, or throws)
  --> src/rejected.dto.ts:20:45
error[NU0010]: `@ApiProperty()`: `...ROLE_SET` iterates a value that is not known to be an array when this decorator runs: nest-ultrafast spreads array literal `const`s here
  --> src/rejected.dto.ts:23:25
error[NU0010]: `@ApiProperty()`: `REGEX.UK_POSTCODE.global`: nest-ultrafast reads only `source` and `flags` of a regular expression here
  --> src/rejected.dto.ts:32:27
```

[`@nestjs/passport`](./packages#nestjs-passport)(M11)는 픽스처 `crates/nest-ultrafast-cli/tests/fixtures/unsupported-passport`에서(`6ddc6c5`, 여덟 개 중 네 개, `help` 줄 생략):

```txt
error[NU0010]: `AuthGuard()` without a strategy name is not supported yet: name the strategy (`AuthGuard('jwt')`); the default strategy of `PassportModule.register()` is read per module when the guard is created
  --> src/app.module.ts:54:14
error[NU0010]: `AuthGuard([...])` with several strategies is not supported yet
  --> src/app.module.ts:60:24
error[NU0010]: `BaseStrategy` is not a strategy nest-ultrafast supports: it reads `Strategy` of passport-jwt and passport-local (other strategies, such as OAuth ones, are not supported yet)
  --> src/app.module.ts:7:54
error[NU0010]: `secretOrKeyProvider` is not supported yet: nest-ultrafast verifies tokens with `secretOrKey` (HMAC: HS256, HS384, HS512)
  --> src/app.module.ts:18:7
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

`@nestjs/schedule`과 `@nestjs/throttler`(M17)의 경우: 차등 테스트 앱 `schedule`(오지 않는 날짜, cron이 모르는 시간대)과 `throttler`(저장소와 `skipIf`)의 사본을 `8edcd0e`에서 실행한 것이며, help 줄은 뺐습니다. cron이 거부하는 것은 Node의 시작이 그 메시지로 끝나므로 cron 자신의 메시지를 인용합니다.

```txt
error[NU0010]: `@Cron("0 0 30 2 *")` fails when Nest mounts the job, which ends its start: CronError: Something went wrong. No execution date was found in the next 8 years. ...
  --> src/jobs.service.ts:28:9
error[NU0010]: `@Cron("* * * * *")` fails when Nest mounts the job, which ends its start: CronError: Invalid timezone.
  --> src/jobs.service.ts:31:9
error[NU0010]: `storage` replaces ThrottlerModule's in-memory `ThrottlerStorageService`: nest-ultrafast reproduces the in-memory storage only (a Redis storage keeps its counts in a server it does not reach)
  --> src/app.module.ts:13:61
error[NU0010]: `skipIf` is not supported yet: it is a function the guard calls with the `ExecutionContext`; override `shouldSkip()` in a class that extends `ThrottlerGuard`
  --> src/app.module.ts:13:81
```

실행 중에 만드는 작업과 Node의 타이머(M17b, 0.14.0부터)의 경우: 컨트롤러 하나를 더한 차등 테스트 앱 `schedule-dynamic`의 사본(`onComplete`인 함수, luxon의 `toFormat()`, 타이머 지연 시간 뒤의 인자, 대입되는 중인 변수를 거쳐 스스로를 clear하는 interval)을 `5216f6b`에서 실행한 것이며, help 줄은 뺐습니다. 다른 cron 릴리스는 `cron 4.3.5 is installed; nest-ultrafast supports 4.4.0, 4.4.1, 4.4.2`로 거부합니다.

```txt
error[NU0010]: `onComplete` of `new CronJob()` is not supported yet: write `null` or `undefined` there, or leave it out
  --> src/probe.controller.ts:11:54
error[NU0010]: `toFormat()` of `DateTime` (luxon) is not supported yet
  --> src/probe.controller.ts:17:53
error[NU0004]: arguments of `setTimeout()` after the delay (passed on to the callback) are not supported yet: read those values in the arrow function instead
  --> src/probe.controller.ts:22:31
error[NU0004]: `t` is read by a function made while its own declaration is computed: the function copies the variables it reads when it is made, and `t` has no value yet then (V8 reads it when the function runs); store it where the function reads it when it runs, such as a field (`this.timer = setTimeout(...)`)
  --> src/probe.controller.ts:28:47
```

Nest의 Standard Schema 파이프와 직렬화기에 쓰는 zod와 valibot 스키마(M21, 0.17.0부터): 테스트 `crates/nest-ultrafast-cli/tests/standard_schema.rs`에서(거부 넷, `help` 줄은 생략). 스키마는 `schema` 옵션이 가리키는 최상위 `const`에서 빌드 때 읽으므로, 부분 집합 밖의 빌더나 메서드는 그 호출에서, 그런 `const`가 아닌 스키마는 옵션에서(`NU0003`) 거부합니다. `transform`, `validateCustomDecorators`, `errorHttpStatusCode`, `maxErrorMessagesLength` 외의 `StandardSchemaValidationPipe` 옵션과 `schema` 외의 `@SerializeOptions()` 옵션은 `NU0001`입니다:

```txt
error[NU0010]: `.email()` of a zod schema is not supported yet (supported: .int(), .min(n), .max(n) of z.number(); .min(n), .max(n) of z.string() and z.array(); .optional(), .nullable())
  --> src/app.module.ts:3:22
error[NU0010]: `z.config` of zod changes how every schema answers (its messages, its locale): it is not supported
  --> src/app.module.ts:3:1
error[NU0010]: `v.minLength(2)` in `v.pipe()` is not supported yet (supported: `v.transform(arrow function)`)
  --> src/app.module.ts:7:30
error[NU0003]: `L` must name a top-level `const` initialized with the schema (read at build time): a `let`, a destructured or a nested declaration is not supported
  --> src/app.module.ts:14:21
```

서버 사이드 뷰(M22, 0.17.0부터): 테스트 `crates/nest-ultrafast-cli/tests/views.rs`에서(거부 넷, `help` 줄은 생략). 빌드는 `@Render()` 라우트가 가리키는 뷰와 기본 레이아웃을 애플리케이션 자신의 handlebars로 파싱하고, 부분 집합 밖의 것을 템플릿 안의 위치로 보고합니다. 부트스트랩의 호출은 `NU0006`, 문자열 리터럴이 아닌 이름을 쓰거나 `@Res()`와 함께 쓰거나 뷰 엔진이 없는 `@Render()`는 `NU0001`입니다:

```txt
error[NU0010]: not supported in a view yet: a partial (`{{> header}}`)
  --> views/partial.hbs:2:3
error[NU0010]: not supported in a view yet: a call of the helper `format` with arguments
  --> views/helper.hbs:1:3
error[NU0010]: not supported in a view yet: a block of `with` (only `if`, `unless` and `each` are supported)
  --> views/with.hbs:2:1
error[NU0006]: `app.setViewEngine()` takes 'hbs' here: the view engine `ejs` is not supported
  --> src/main.ts:7:21
```

**설치된 버전.** 지원하는 각 패키지, 그 패키지가 실행하는 패키지, 그리고 Nest 코어는 차등 테스트한 버전부터 다음 메이저 전까지(0.x 패키지는 다음 마이너 전까지) 받아들입니다. 그 범위 안의 새 버전은 [drift 워크플로](./verification#the-drift-workflow)가 매일 차등 테스트합니다. 더 낮은 버전, 다음 메이저, 프리릴리스는 사용하는 곳에서 실패합니다. 패키지는 그 호출에서, Nest 코어(`@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express`, `express`, `rxjs`)는 `NestFactory.create()`에서, class-validator와 class-transformer는 `new ValidationPipe()`에서(class-transformer는 `ClassSerializerInterceptor`에서도) 실패합니다. 범위는 [패키지](./packages#version-policy)와 [Nest 코어](./compatibility#what-the-behavior-is-compared-against)에 있습니다. 설치된 `package.json` 하나를 바꾼 테스트 앱들에서 나온 진단이며, 각각 그 앱의 유일한 오류입니다(`help` 줄은 생략, `@nestjs/core`와 express 줄은 M18인 `5a21bc4`의 범위).

```txt
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0
  --> src/app.module.ts:4:21
error[NU0010]: @nestjs/core 13.0.0 is installed; nest-ultrafast supports >=12.0.0 <13.0.0
  --> src/main.ts:5:21
error[NU0010]: @nestjs/core runs express 6.0.0, which nest-ultrafast does not reproduce: it supports express >=5.2.1 <6.0.0
  --> src/main.ts:5:21
error[NU0010]: @nestjs/common runs class-validator 0.14.1, which nest-ultrafast does not reproduce: it supports class-validator >=0.15.1 <0.16.0
  --> src/main.ts:7:22
```

**수정 전 릴리스.** 범위 안에서, 더 오래된 설치 릴리스가 다르게 응답하고 바이너리가 그 릴리스에 맞춰 재현하지 않는 형태는 두 릴리스와 수정을 지목하며 거부합니다(M16부터. 12.5.0 아래의 Nest 코어는 0.13.0(M18)부터): `@nestjs/platform-express 12.4.2, before 12.5.0,` 같은 식입니다. 테스트 `crates/nest-ultrafast-cli/tests/floor_refusals.rs`에서 나온 진단입니다(패키지 버전을 12.4.2로 꾸밈).

```txt
error[NU0010]: `FileInterceptor()` of @nestjs/platform-express 12.4.2, before 12.5.0, answers file uploads with other error messages and limits (Nest's multer interceptors changed up to 12.5.0, and it runs multer 2.2.0 to 2.4.0 before 12.3.0), which nest-ultrafast does not reproduce: update @nestjs/platform-express to 12.5.0 or later
```

그런 릴리스 전부와 각각 바뀐 것: [표](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix).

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

## 진단 보고하기 {#reporting-a-diagnostic}

진단은 nest-ultrafast의 빈 곳을 가리키고, 보고는 실제 애플리케이션이 어떤 빈 곳에 먼저 부딪히는지 알려 줍니다. 0.11.1부터 실패한 `check`나 `build`는 요약 줄 다음에 [Unsupported API or construct](https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml) 이슈 양식으로 가는 링크를 출력하며, 양식의 필드는 이미 채워져 있습니다. 테스트 픽스처 `unsupported-packages`를 복사해 모듈 한 줄만 남긴 앱의 실제 출력입니다(애플리케이션 경로는 줄였습니다).

```txt
error[NU0010]: `ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet
  --> src/app.module.ts:7:5
   = help: nest-ultrafast supports `ServeStaticModule.forRoot()` of @nestjs/serve-static
error: could not translate /path/to/app (1 error)
note: report what nest-ultrafast does not support yet in one click: each link opens a prefilled issue form with the diagnostic and its source line (review it before you submit)
  NU0010 src/app.module.ts:7:5: https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml&code=NU0010&location=src%2Fapp.module.ts%3A7%3A5&package=%40nestjs%2Fserve-static%2012.1.1&environment=nest-ultrafast%3A%200.17.0%0A%40nestjs%2Fcore%3A%2012.6.3%0ANode.js%3A%20v26.13.0%0AOS%3A%20macos%20aarch64&message=%60ServeStaticModule.forRootAsync%28%29%60%20of%20%40nestjs%2Fserve-static%20is%20not%20supported%20yet&title=NU0010%3A%20%60ServeStaticModule.forRootAsync%28%29%60%20of%20%40nestjs%2Fserve-static%20is%20not%20supported%20yet&snippet=ServeStaticModule.forRootAsync%28%7B%20useFactory%3A%20%28%29%20%3D%3E%20%5B%5D%20%7D%29%2C
```

| 필드 | 채우는 곳 |
| --- | --- |
| 진단 코드, 위치, 메시지 | 진단(이슈 제목은 코드와 메시지) |
| 패키지와 버전 | 메시지가 이름을 댄 패키지와 그 설치 버전. 메시지에 패키지 이름이 없으면 비워 둡니다 |
| 예제 코드 | 위치가 가리키는 줄을 애플리케이션 파일에서 읽어 앞뒤 공백을 뺀 것. 링크가 약 8 KB를 넘으면 `…`로 자릅니다 |
| 환경 | nest-ultrafast, 애플리케이션의 `@nestjs/core`, `node`의 버전과 운영체제 |

- **어떤 진단인가.** `NU0000`과 `NU0009`를 뺀 모든 코드입니다. TypeScript 오류는 `tsc`도 보고하고, 와이어링 오류는 실제 Nest가 시작할 때 멈추는 바로 그 오류이므로 둘 다 애플리케이션이 고칠 문제입니다. 애플리케이션 자신의 `tsc`는 통과하는데 nest-ultrafast가 `NU0000`을 보고한다면 양식을 직접 여세요.
- **몇 개인가.** 서로 다른 코드와 메시지마다 링크 하나, 출력 순서대로 최대 세 개이며, 나머지는 개수를 세는 한 줄로 나옵니다. 진단이 많은 애플리케이션이라면 `npx nest-ultrafast check --json`의 출력(소스 줄 없이 모든 진단)을 이슈에 붙이세요.
- **무엇이 내 컴퓨터를 떠나는가.** 양식을 제출하기 전에는 아무것도 없습니다. 링크에는 소스 한 줄과 메시지가 들어 있으니, 제출하기 전에 양식을 검토하고 비밀 값과 공개하면 안 되는 코드를 지우세요. `check --json`은 링크를 출력하지 않습니다.

빌드는 되지만 바이너리가 요청에 Nest와 다르게 응답한다면 그것은 다른, 더 심각한 버그입니다. [Different from NestJS](https://github.com/junjuny0227/nest-ultrafast/issues/new?template=difference.yml) 양식으로 보고해 주세요. 질문은 [Discussions](https://github.com/junjuny0227/nest-ultrafast/discussions/categories/q-a)에 남겨 주세요. [기여하기: 문제 보고하기](./contributing#reporting-a-problem)도 참고하세요.

## 기계가 읽는 출력: `check --json` {#machine-readable-output}

0.3.0부터 `nest-ultrafast check --json`은 결과를 stderr의 텍스트 대신 stdout에 JSON 문서 하나로 출력하며, 종료 상태는 같고 stderr에는 아무것도 쓰지 않습니다. 지원하는 앱은 `"status":"supported"`와 개수, 그리고 쓰는 지원 패키지를 줍니다. 지원하지 않는 앱은 `"status":"unsupported"`, 문제를 보고한 `stage`(`frontend`, `wiring`, `lowering`), 그리고 모든 진단을 `code`, `message`, `file`, `line`, `column`, 도움말이 있으면 `help`와 함께 줍니다. 사용법이나 환경 문제는 `"status":"error"`와 메시지를 줍니다. 다음은 `main`의 `4582fe2`에서 빌드한 CLI의 실제 출력입니다(M15, macOS arm64, 2026-12-17). 지원하지 않는 앱의 줄에는 테스트 픽스처의 진단 9개가 모두 들어 있지만 여기서는 두 개만 보이고 도움말은 잘랐습니다.

```bash
$ nest-ultrafast check --json --app difftest/apps/bootstrap          # exit 0
{"status":"supported","modules":3,"controllers":8,"providers":3,"routes":26,"packages":[]}
$ nest-ultrafast check --json --app crates/nest-ultrafast-cli/tests/fixtures/unsupported   # exit 1
{"status":"unsupported","stage":"frontend","diagnostics":[{"code":"NU0006","message":"`app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet","file":"src/main.ts","line":6,"column":3,"help":"the application `NestFactory.create()` returns is a value: ..."},{"code":"NU0004","message":"`this.cats` is an injected provider: only its methods can be called (`this.cats.method()`)","file":"src/cats.controller.ts","line":10,"column":12,"help":"..."}, ...]}
$ nest-ultrafast check --json --app /nonexistent-dir                  # exit 2
{"status":"error","error":"no application at /nonexistent-dir: No such file or directory (os error 2)"}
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
