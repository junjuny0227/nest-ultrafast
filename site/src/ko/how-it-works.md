---
title: 동작 원리
description: TypeScript에서 네이티브 바이너리까지 nest-ultrafast의 파이프라인. 프론트엔드, JSON IR, 번역기, 런타임, 의존성 주입, 패키지 계층.
---

# 동작 원리

`nest-ultrafast build --app <dir>`는 세 단계를 실행하며, `crates/nest-ultrafast-cli`는 그 사이를 잇는 접착제일 뿐입니다.

1. **frontend**(`frontend/`, Node.js)는 TypeScript 컴파일러 API로 애플리케이션을 읽고 IR 또는 진단 목록을 JSON으로 출력합니다.
2. **translate**(`crates/nest-ultrafast-translate`)는 IR을 파싱하고 연결(wiring)을 검사한 뒤 Nest의 의미를 한 번 적용해 **LIR**(lowering된 프로그램)로 낮춥니다.
3. **attach**는 인코딩한 LIR을 미리 빌드한 **엔진**의 복사본 뒤에 붙여 `<app>/dist/app`을 만들며, Rust 컴파일러는 관여하지 않습니다. [엔진 모드](#engine-mode)를 참고하세요.

`nest-ultrafast build --native`(M7 이전의 기본값)는 3단계를 대신합니다. 번역기가 LIR을 Rust 소스 파일 하나로 출력하고, cargo가 생성된 크레이트를 `<app>/.nest-ultrafast/`에서 `crates/nest-ultrafast-runtime`과 함께 빌드해 바이너리를 `<app>/dist/app`으로 복사합니다.

```txt
 NestJS app (unchanged TypeScript)
        │
        ▼
 frontend/            Node + TypeScript 6.0.3 compiler API, full type check
        │             records facts: modules, providers, controllers, constructor tokens,
        │             decorators, paths, parameters, Node's load order,
        │             guards/interceptors/pipes, DTO rules, metadata,
        │             method bodies (a JavaScript subset, read into IR statements)
        │             └─ unsupported code ──► NUxxxx diagnostics, build fails
        ▼
 JSON IR              versioned (irVersion 38), crates/nest-ultrafast-translate/src/ir.rs
        │
        ▼
 nest-ultrafast-translate  Nest semantics without JS evaluation:
        │             path joining, status codes, @Header order, exceptions, route order;
        │             DI wiring checked with the runtime's container (NU0009);
        │             everything lowered once (lower.rs): routes, the DI graph, enhancers,
        │             and every method body as stack code over the runtime's operations
        │             └─ nothing to lower it to ──► NU0011, in both modes
        ▼
 LIR                  versioned (lirVersion 32), crates/nest-ultrafast-lir
        │
        ├─► engine backend      lir::encode, appended to a copy of the prebuilt engine
        │   (the default)       (the whole runtime + a bytecode VM), signed again on macOS
        │                       ──► <app>/dist/app: the engine with the app's program
        │
        └─► native backend      codegen.rs prints LIR as Rust (<app>/.nest-ultrafast/),
            (--native)          cargo build links nest-ultrafast-runtime
                                ──► <app>/dist/app: native executable
```

런타임(hyper, Express 5 라우팅·본문 파싱·`res.send`, Nest의 파이프·`ValidationPipe`·가드·인터셉터·예외, DI 컨테이너, JavaScript 값·promise·`console.log`)은 두 방식에서 같습니다. 엔진은 런타임을 담고 있고, 네이티브 바이너리는 런타임을 링크합니다.

각 계층은 한 종류의 지식만 맡습니다. 그래서 동작이 틀렸을 때 고칠 곳이 한 군데입니다.

## 프론트엔드: 프로그램에 대한 사실 {#frontend-facts-about-the-program}

- `nest build`, `nest start`와 같은 방식으로 프로젝트를 읽고(`nest-cli.json`이나 Nest 모노레포 워크스페이스, `tsConfigPath`, 솔루션 형태 tsconfig, `nest start`가 실행하는 엔트리. [`NU0008`](./diagnostics#nu0008)) 자체 TypeScript 6.0.3으로 **전체 타입 검사**를 합니다. `tsc`가 거부하는 프로그램은 `NU0000`으로 보고하고 번역하지 않습니다. 0.3.0부터는 TypeScript 5를 설치한 앱의 tsconfig를 TypeScript 5의 기본값과 규칙으로 읽습니다. 그런 앱에 TypeScript 6이 바꾼 것은 체커가 아니라 주로 그 기본값이기 때문입니다([`NU0000`](./diagnostics#nu0000)). CLI는 프론트엔드를 16 GB 힙 한도로 실행하며, `NEST_ULTRAFAST_NODE_OPTIONS`로 바꿀 수 있습니다.
- 데코레이터와 `NestFactory`를 **심볼 해석**으로, 즉 로컬 이름이 아니라 심볼이 선언된 곳(`@nestjs/common`, `@nestjs/core`)으로 식별합니다. `import { Get as Read }`도 동작하고, `Get`이라는 이름의 로컬 함수를 Nest의 것으로 착각하지 않습니다.
- 각 의존성의 **토큰**을 TypeScript가 `design:paramtypes`에 쓰는 방식 그대로, 또는 `@Inject(token)`이 가리키는 값으로 기록합니다.
- **데코레이터가 실행되는 동안 클래스 참조가 무엇으로 평가되는지** 기록합니다. Node가 로드하는 순서대로 엔트리 파일부터 파일을 따라가며, 아직 로드 중인 파일의 클래스 참조를 `undefined`(CommonJS) 또는 `ReferenceError`(ES 모듈)로 표시합니다. 순환 import가 Nest 앱을 깨뜨리는 방식이 바로 이것이고, Nest의 오류도 이를 보고합니다.
- 각 메서드 본문을 IR 문장으로 읽습니다. JavaScript 부분집합을 충실히 옮겨 적는 것이지 평가하는 것이 아닙니다. M10부터는 구조 분해, 파라미터 기본값, `?.`를 숨은 지역 변수의 평범한 읽기로 바꾸고(평가 순서는 그대로), 애플리케이션의 다른 클래스를 상속한 클래스를 하나의 클래스로 읽으며(각 기반 클래스의 필드와 생성자 본문은 그 `super(...)` 자리에서), 데코레이터와 모듈 수준 값이 읽는 것이 Node가 그것을 실행할 때 이미 있는지 확인합니다.
- 이 사실들을 **해석하지 않습니다**. `@Controller('/items/')`와 `@Put('/one/')`을 결합하지 않고, 어느 `@Header`가 이기는지도 정하지 않습니다. 원래의 사실이 그대로 IR에 들어갑니다.

## IR 경계 {#the-ir-boundary}

프론트엔드와 번역기는 버전이 붙은 JSON 문서(`irVersion`, 현재 40. M10이 13부터 17까지, M11이 18부터 21까지, M12가 모든 표준 라이브러리 호출을 담는 노드 하나인 22를, M14가 23을, M15가 24를, M16이 25부터 29까지를, M16b가 30을, M18이 31을, M17b가 32를, M19가 33을, M21이 34를, M22가 35를, M23이 36부터 38까지를, `main`에 있는 M24가 39와 40을 더했습니다. M17과 M20은 바꾸지 않았습니다)에서 만납니다. Rust 쪽에서는 `crates/nest-ultrafast-translate/src/ir.rs`에 `deny_unknown_fields`로 정의되어 있습니다. 호환되지 않는 변경은 양쪽의 버전을 함께 올리고, 번역기는 버전이 맞지 않으면 거부합니다.

- **각 절반을 교체할 수 있습니다.** TypeScript 리더를 다른 TypeScript 구현으로 옮겨도 Rust 쪽은 건드리지 않습니다.
- **각 절반을 따로 테스트할 수 있습니다.** `tests/codegen.rs`는 손으로 쓴 IR 문서를 코드 생성기에 넣습니다. Node는 관여하지 않습니다.
- **`--emit`이 경계를 보여 줍니다.** IR과 LIR을 출력합니다(`--native`와 함께 쓰면 IR과 생성된 Rust 코드).

프론트엔드는 **TypeScript 6.0.3**에 고정되어 있습니다. 프로그래밍 방식의 컴파일러 API(`ts.createProgram`, 타입 체커, `ts.getDecorators`)가 필요한데, 네이티브 포트인 TypeScript 7에는 이 API가 없습니다.

## 번역기: Nest의 의미 {#translate-nest-semantics}

`nest.rs`에는 JavaScript를 평가하지 않아도 되는 Nest의 규칙이 있습니다. 경로 결합, 기본 상태 코드, `@Header` 순서, 내장 예외, 각 파라미터 데코레이터가 읽는 요청 부분, 전역 접두사와 제외 규칙, 등록 순서입니다. `wiring.rs`는 런타임과 같은 컨테이너로 모듈 그래프를 해석합니다. 그다음 `lower.rs`가 애플리케이션이 *무엇을* 하는지 정하는 모든 것을 한 번에 LIR로 적습니다. Express가 보는 순서대로의 라우트, 의존성 주입 그래프, 라우트마다 Nest의 순서대로 놓인 가드·인터셉터·파이프, 그리고 모든 메서드 본문을 **JavaScript 연산 하나당 명령 하나인 스택 코드**(`load`, `binary`, `template`, `throwBuiltin`, ...)로 적으며, 명령 하나는 런타임 호출 하나입니다.

```ts [difftest/apps/params/src/users.controller.ts, lines 26-33]
@Delete(':id')
@HttpCode(204)
remove(@Param('id', new ParseIntPipe()) id: number) {
  if (id === 0) {
    throw new NotFoundException(`User ${id} not found`);
  }
  return { removed: id };
}
```

```json [nest-ultrafast build --emit (excerpt, formatted)]
{ "name": "UsersController.remove", "params": 1, "locals": 1, "async": false,
  "code": [
    { "op": "load", "slot": 0 },
    { "op": "number", "value": "0.0" },
    { "op": "binary", "operator": "strictEquals" },
    { "op": "if", "then": [
        { "op": "load", "slot": 0 },
        { "op": "template", "quasis": ["User ", " not found"] },
        { "op": "throwBuiltin", "status": 404, "description": "Not Found", "argc": 1 }
      ], "otherwise": [] },
    { "op": "load", "slot": 0 },
    { "op": "object", "entries": [{ "kind": "property", "key": "removed" }] },
    { "op": "return" }
  ] }
```

네이티브 백엔드(`codegen.rs`와 `codegen/body.rs`)는 LIR만 읽습니다. 클래스마다 Rust 구조체 하나, 함수마다 Rust 메서드 하나를 출력하며, 스택 코드를 다시 중첩된 Rust 식으로 바꿉니다. 값을 계산하는 명령은 그 값을 계산하는 식이 되고, Rust는 인자를 왼쪽부터 평가하므로 스택 코드가 값을 쌓은 순서가 그대로 유지됩니다.

```rust [nest-ultrafast build --native --emit (excerpt)]
/// `UsersController.remove()` (src/users.controller.ts:28)
fn remove(self: &Arc<Self>, mut s0: Value) -> Outcome {
    let this = self;
    if (Value::Bool(js::strict_equals(&s0.clone(), &Value::Number(0.0)))).truthy() {
        return Err(Thrown::builtin(404, "Not Found", &[js::template(&["User ", " not found"], &[s0.clone()])?]));
    }
    return Ok(Value::object(vec![("removed", s0.clone())]));
}
```

숫자에 대한 `===`, `String()`을 거치는 `${id}`, `{ removed: id }`의 키 순서는 각각 JavaScript 규칙을 따르는 런타임 `js` 모듈 호출입니다. LIR에는 이름이 아니라 슬롯이 있으므로 파라미터 `id`는 `s0`이 됩니다. 생성된 코드의 주석은 TypeScript 소스의 줄을 가리킵니다. 기본인 엔진 모드에서는 같은 스택 코드(`build --emit`이 출력함)가 엔진의 VM에서 실행되며, 명령어마다 같은 런타임 함수를 한 번 호출합니다. `ParseIntPipe`는 `x`에 Nest의 `{"message":"Validation failed (numeric string is expected)","error":"Bad Request","statusCode":400}`로 응답하고, 204는 Express처럼 본문을 버립니다.

## 엔진 모드 {#engine-mode}

M7부터 기본 빌드인 `nest-ultrafast build`에는 Rust 컴파일러가 필요 없습니다. **엔진**(`crates/nest-ultrafast-engine`)은 런타임에 바이트코드 VM을 더한 것으로, 애플리케이션 없이 플랫폼마다 한 번 빌드합니다. CLI는 위와 같이 앱을 낮추고, LIR을 JSON으로 인코딩해 32바이트 트레일러와 함께 엔진 복사본 뒤에 붙이며, macOS에서는 결과물에 다시 서명합니다. 엔진은 시작할 때 자기 파일을 끝에서부터 읽어 프로그램의 버전과 모든 인덱스를 확인하고, 그것으로 런타임의 컨테이너와 라우트를 조립해 요청을 받습니다. VM 명령 하나는 네이티브 백엔드의 생성 코드가 부르는 것과 같은 런타임 함수 호출 하나이므로, 런타임에 엔진 전용 의미 규칙은 생기지 않았습니다.

```bash
cargo build --release -p nest-ultrafast-engine     # target/release/nest-ultrafast-engine, once
./target/debug/nest-ultrafast build --app difftest/apps/hello-world
```

- **lowering 하나, 백엔드 둘.** 두 백엔드는 같은 LIR에서 빌드하므로, lowering이 표현할 수 없는 것은 어느 빌드에서든 같은 [`NU0011`](./diagnostics#nu0011)로 실패하고, 한쪽이 다른 쪽으로 대신 빌드하는 일은 없습니다. 두 백엔드의 차이는 한쪽 백엔드의 *실행* 버그이지, Nest를 두 가지로 읽은 결과가 아닙니다.
- **버전 확인.** 빌드는 엔진 바이너리에서 LIR 버전을 읽어 다른 버전의 엔진을 거부하고, 엔진은 다른 버전의 프로그램이나 손상된 페이로드를 아무것도 실행하기 전에 거부합니다. 프로그램 없이 실행한 엔진은 그렇다고 말하고 상태 코드 1로 종료합니다.
- **지금 실행하는 것.** 차등 테스트 앱 103개 모두가 엔진 모드에서 실제 Nest와 일치하고(`main`에 있는 M24의 `1c5f27a`에서 6625/6625 케이스, 기본 `nest new` 앱, `@nestjs/config` 앱 세 개, 0.3.0부터의 `main.ts` 앱 여덟 개, 0.4.0부터의 M10 앱 일곱 개, 0.5.0부터의 M11 앱 세 개, 0.6.0부터의 M12 앱 다섯 개, 0.7.0부터의 M13 Postgres·TypeORM 앱 여섯 개, 0.8.0부터의 M14 Prisma 앱 네 개, 0.9.0부터의 M15 부트스트랩 앱 여섯 개, 0.10.0부터의 M16 앱 열한 개, M17 앱 네 개, M18의 `params-uuid`, M17b 앱 세 개, M20 앱 세 개, M21 앱 네 개, M22 앱 네 개, M23 앱 열여섯 개, M24의 `pipe-metadata`, `builder-swc`, `builder-webpack` 포함), 연결 오류 16개, 종료 시나리오 5개, `@nestjs/observe` 로그 줄 검사 6개, 시작 시나리오 116개, 애플리케이션 `Logger` 줄 비교 15개, 스케줄러 시나리오 9개, 원시 연결 1,229행, ws와 Socket.IO의 게이트웨이 429행과 182행도 일치합니다. 코퍼스에서도 `--native`와 똑같이 nestjs/nest 샘플 39개 중 같은 21개가 빌드되고 같은 7개가 일치합니다. [실제 앱 코퍼스](./verification#the-real-app-corpus)의 앱 42개는 아직 여기까지 오지 못합니다. 설치되는 40개는 모두 프론트엔드에서 멈춥니다.
- **비용.** 엔진 빌드는 TypeScript 프론트엔드와 비슷한 시간이 걸리고(`374c06a`에서 [벤치마크](./benchmarks)의 데이터베이스 앱 세 개에 0.64~0.75초, [2026-12-13 실행](./benchmarks#history-the-2026-12-13-run-without-a-database)의 앱 네 개에 0.51~0.57초) Rust 툴체인이 필요 없습니다. 결과물은 M9 전 기준으로 1.4~1.7MB 대신 약 2.8MB로 더 큽니다. 네이티브 빌드는 앱이 쓰는 것만 링크하지만, 엔진은 런타임 전체와 지원하는 모든 패키지를 담고 있기 때문입니다. M14부터는 Prisma의 쿼리 컴파일러도 들어가 엔진이 12,093,904바이트입니다(`9bd2716`에서 측정, 0.7.0은 4,771,552바이트). `8b6ce48`(M16)에서는 12,587,680바이트, `6102550`(M16b)에서는 12,989,408바이트(file-type 포팅이 66,736바이트를 더함), `8edcd0e`(M17)에서는 13,558,512바이트(스케줄러와 시간대 데이터베이스가 `fa56d18`의 12,989,440바이트에 569,072바이트를 더함), `40bf871`(M18)에서는 13,626,096바이트입니다(예전 Nest 릴리스가 0.12.0의 13,558,496바이트에 67,600바이트를 더함). 엔진은 프로그램을 VM에서 해석하므로, 2026-12-13 벤치마크에서 초당 처리한 요청이 네이티브 빌드보다 0~14% 적었고, 요청당 애플리케이션 코드가 가장 많은 라우트에서 차이가 가장 컸습니다.

::: info M6에서는 옵트인, M7부터 기본값
M6은 엔진 모드를 옵트인(`--engine`)으로 추가했습니다. M7에서 기본 빌드가 되었고, cargo 경로는 `--native`로 남으며, `--engine`은 폐기 예정인 별칭으로 계속 받아들입니다. M8부터 미리 빌드한 엔진은 플랫폼마다 하나씩 npm 패키지에 들어 있으므로, 다른 플랫폼용 빌드는 [다른 엔진을 고르는 일](./deployment#build-for-another-platform)입니다. 체크아웃에서는 엔진을 거기서 빌드합니다. [로드맵](./roadmap)을 참고하세요.
:::

## 런타임: Express, Nest, JavaScript {#runtime-express-nest-and-javascript}

`crates/nest-ultrafast-runtime`은 네트워크로 관찰되는 모든 것이며, Node에서 `@nestjs/platform-express`(Express 5) 위에 올린 NestJS 12 앱과 같도록, 0.18.0(M23)부터는 `@nestjs/platform-fastify`(Fastify 5) 위의 앱과도 같도록 작성되어 있습니다. 어댑터는 애플리케이션을 빌드할 때 정해집니다. 두 프레임워크는 라우트 매칭, 파싱, 응답에서 공유하는 것이 없으므로 Fastify는 Express 쪽 옆에 있는 별도의 모듈이고, Nest의 파이프라인, 예외, 로거, 컨테이너는 둘에 같습니다.

| 모듈 | 재현하는 것 |
| --- | --- |
| `server.rs` | tokio 위의 hyper HTTP/1.1 서버. Node처럼 듀얼 스택이거나 `app.listen()`이 지정한 호스트, 헤더 값은 Latin-1로 읽음, 실패한 시작의 종료 상태 |
| `wire.rs` | (M23, 0.18.0부터) hyper 아래의 소켓: 요청 헤드와 본문 프레이밍을 Node의 파서처럼 따라가고, Node가 거부하는 것에는 Node의 바이트로 응답하며, 거부된 요청, 떠난 클라이언트, 연결을 닫는 응답 뒤에 연결을 끝냄(쉬는 연결은 열어 두며, [알려진 차이](./compatibility#behavior-that-is-not-reproduced)) |
| `payload.rs` | (M23, 0.18.0부터) 요청 본문: 파서나 multer가 요구할 때 읽고 그 파서의 제한까지만 보관하며, 아무도 읽지 않는 것은 도착하는 대로 버림 |
| `fastify/` | (M23, 0.18.0부터) Fastify 5: find-my-way의 매칭, content type 파서, fast-querystring, `reply.send()`, `listen()`, @fastify/static, Handlebars를 쓰는 @fastify/view |
| `boot.rs` | (M15, 0.9.0부터) `NestFactory.create()`가 돌려주는 애플리케이션을 값으로, `app`의 메서드는 부트스트랩이 부르는 그 자리에서 실행. `listen()`에서 빌드할 때 고정한 호출이 순서대로 한 번씩 실행됐는지 확인. M16부터 `create()`와 동기 메서드를 감싸는 Nest의 ExceptionsZone. 프로세스를 끝내는 것은 진입점이 그 값으로 종료하는 값 |
| `cors.rs` | `app.enableCors()`와 `cors` 옵션의 `cors` 미들웨어(2.8)(0.3.0부터) |
| `settings.rs` | (M15, 0.9.0부터) Express의 설정: `trust proxy`(proxy-addr, ipaddr.js, forwarded 포팅), `x-powered-by`, `etag`, `query parser`. 애플리케이션 미들웨어가 이후의 모든 응답에 남기는 헤더 |
| `log.rs` | Nest의 `Logger`: `ConsoleLogger`의 인자 해석, 로그 레벨, `bufferLogs`, `useLogger()`(0.3.0부터). M15부터 `@nestjs/common`이 부르듯 부르는 애플리케이션 자체의 로거 |
| `router.rs`, `path_pattern.rs` | Express 5 매칭, `setGlobalPrefix()` 제외 규칙용 path-to-regexp 8 문법 |
| `querystring.rs`, `body.rs`, `request.rs` | `req.query`, Nest 기본 JSON·urlencoded 파서(M15부터 애플리케이션의 파서와 `rawBody`도), `@Param`/`@Query`/`@Body`/`@Headers`가 읽는 값 |
| `pipes.rs`, `pipeline.rs`, `validation.rs` | 파싱 파이프, router execution context(가드, 인터셉터, 파이프), `ValidationPipe` |
| `exception.rs`, `dispatch.rs`, `express.rs` | `BaseExceptionFilter`, 라우트 디스패치와 404, `res.send`(content type, `ETag`, freshness, `HEAD`), M10부터 잡은 오류와 `try`/`catch`/`finally`의 완료 처리, M11부터 정확하거나 거부되는 그 텍스트와 `util.inspect`식 출력 |
| `response.rs` | `@Res()`의 응답 객체(M10): Express 5의 `status`, 헤더, `cookie`, `json`, `send`, `end`, `redirect`(`Accept` 협상 포함), `sendStatus` |
| `scope.rs` | 모듈 수준 값(M10): `const`, enum, static 필드를 시작할 때 Node의 로드 순서대로 한 번 평가 |
| `di.rs`, `realm.rs` | Nest의 DI 컨테이너, realm lock |
| `js/` | JavaScript 값, promise와 마이크로태스크 큐, `console.log`(`util.inspect`), `JSON`, 타이머, `randomUUID()` |
| `serializer.rs` | `ClassSerializerInterceptor`(class-transformer의 `instanceToPlain`) |
| `middleware.rs`, `packages/` | 라우트 뒤의 Express 레이어 스택(M15부터 라우트 앞의 애플리케이션 `app.use()` 미들웨어도), 지원하는 패키지(M11부터 jsonwebtoken의 HMAC 이식과 passport의 전략, `packages::call`로 호출. M15부터 cookie-parser) |
| `signal.rs` | `app.enableShutdownHooks()` |
| `io.rs` | (M13, 0.7.0부터) 서버와 함께 쓰는 프로세스의 tokio 런타임 하나, 번역된 코드가 realm 밖에서 기다리는 I/O |
| `pg/` | (M13, 0.7.0부터) node-pg 8.23.1처럼 동작하는 Postgres 클라이언트: 프로토콜 선택, SCRAM-SHA-256과 MD5, pg-pool, pg-types의 파서와 `prepareValue`. `packages/typeorm/`이 그 위에서 TypeORM의 문장을 만듭니다 |
| `packages/prisma/` | (M14, 0.8.0부터) Prisma 자체의 쿼리 컴파일러 crate를 둘러싼 Prisma 7.10.1 클라이언트: 쿼리 직렬화와 매개변수화, 계획 인터프리터, `pg/` 클라이언트 위의 adapter-pg, 인터랙티브 트랜잭션. 런타임의 `prisma` cargo feature 뒤에 있고, 엔진에는 항상, `--native` 빌드에는 Prisma를 호출하는 앱에만 켜집니다 |

### JavaScript 의미를 런타임에 두는 이유 {#why-javascript-semantics-live-in-the-runtime}

핸들러의 결과는 JavaScript 자체를 거쳐 응답 본문이 됩니다. Nest는 객체에는 `res.json(body)`, 그 밖에는 `res.send(String(body))`를 보내므로, 정확한 바이트는 숫자 포맷(`1e21`은 `1e+21`), 객체 키 순서(정수처럼 보이는 키가 먼저), UTF-16 문자열에 달려 있습니다. 이 규칙들은 다시 구현한 것이고 불일치가 숨어 있을 수 있는 곳이 바로 여기이므로, `tests/js_semantics.rs`는 생성한 수천 개의 값을 실제 Node.js 프로세스에도 넣어 비교합니다.

## 의존성 주입 {#dependency-injection}

컨테이너는 `NestFactory.create()`가 하는 일을 합니다.

1. **스캔.** 루트에서 도달할 수 있는 모듈을 깊이 우선으로, imports는 배열 순서로, 각 모듈은 한 번씩.
2. **해석.** 모든 프로바이더와 컨트롤러가 `Injector.lookupComponent`의 규칙에 따라 토큰으로 생성자 인자를 얻습니다.
3. **인스턴스화.** 의존성이 먼저, 그다음 Nest의 순서로 `onModuleInit`과 `onApplicationBootstrap`.

생성된 코드는 반복 코드만 없앱니다. 토큰, 가시성, 인스턴스 동일성, 순서는 컨테이너가 정합니다. 덕분에 나중에 올 기능(요청 스코프, `ModuleRef.get()`)도 모두 런타임 컨테이너를 확장하는 방식으로 들어갈 수 있습니다. 번역기는 런타임을 링크해 빌드 시점에 같은 `Graph::plan`을 실행하므로, 연결 오류는 Nest의 정확한 메시지를 담은 `NU0009`가 되고, 빌드를 통과한 그래프는 시작할 때도 통과합니다.

## 동시성, promise, realm lock {#concurrency-promises-and-the-realm-lock}

M3부터 `await`은 실제로 실행을 멈춥니다. promise는 마이크로태스크 큐 위에서 ECMAScript의 작업 순서를 따릅니다. `Promise.all` 안의 비동기 호출 세 개는 Node에서처럼 각 `await`에서 교차하고, 그중 둘에서 읽고-await하고-쓰는 코드는 Node와 똑같이 갱신 하나를 잃으며, `return promise`는 `return await promise`보다 두 작업 늦게 settle됩니다.

Node는 이벤트 루프 콜백 하나를 실행한 뒤 다음 콜백 전에 마이크로태스크 큐를 비웁니다. **realm lock**은 이런 콜백 하나 동안 유지됩니다. 디스패처가 잠금을 잡고, 핸들러를 호출하고, 마이크로태스크 큐가 빌 때까지 실행하고, 응답을 직렬화합니다. Node에서처럼 서로 다른 연결의 요청은 끼어들지 않습니다. HTTP 파싱, 본문 파싱, 라우팅, 응답 쓰기는 여전히 tokio 런타임에서 병렬로 실행됩니다.

실제 대기는 타이머(`await new Promise(resolve => setTimeout(resolve, ms))`)와, 0.7.0(M13)부터 데이터베이스 쿼리입니다. 어느 쪽을 기다리는 핸들러도 잠금을 쥐고 있지 않으므로, Node의 이벤트 루프에서처럼 그동안 다른 요청이 실행됩니다. 쿼리의 네트워크 부분은 realm 없이 tokio 런타임에서 돌고, 응답은 realm을 잡고 promise를 settle하고 마이크로태스크 큐를 비우는 이벤트 루프 콜백 하나로 돌아옵니다.

## Swagger 설정 {#swagger-setup}

0.10.0(M16)부터. `SwaggerModule.setup()`이 제공하는 것(OpenAPI 문서, 그 JSON과 YAML, Swagger UI의 페이지, `swagger-ui-init.js`, swagger-ui-dist의 파일)은 요청이 아니라 애플리케이션 코드에 달려 있습니다. 그래서 설치된 `@nestjs/swagger`로 **빌드가 계산하고**, 바이너리는 그 응답을 제공합니다.

1. tsc 빌더의 `nest build`처럼 애플리케이션을 내보냅니다(애플리케이션 자체의 TypeScript, 옵션을 포함한 `@nestjs/swagger`의 컴파일러 플러그인). 그 출력은 `11-swagger`와 e-invoice-eu에서 실제 `nest build`의 것과 같습니다.
2. Node 프로세스가 그것을 불러와 `NestFactory.create(AppModule, { preview: true })`를 부릅니다. Nest는 모듈을 훑지만 프로바이더를 만들지 않고 훅도 실행하지 않습니다. 전역 접두사를 다시 적용하고, 빌드가 읽은 인자(상수)로 애플리케이션 자체의 `DocumentBuilder` 체인, `createDocument()`, `setup()`을 실행한 뒤, `setup()`이 Express에 등록한 것을 기록합니다. 그 라우트와 각 라우트의 응답, swagger-ui-dist 기본 파일의 가드(12.1.2는 거기서 모든 메서드를, 12.1.3은 `GET`과 `HEAD`만 거부함. 찾아보는 것이 아니라 관찰함), 정적 마운트입니다.
3. 실행은 **두 번** 하고, 둘이 다르면 빌드가 거부합니다(데코레이터의 `Date`나 `Math.random()`). 바이너리는 한 실행의 응답을 계속 제공하게 되기 때문입니다.
4. swagger-ui-dist의 파일은 **zstd 프레임 하나**로 프로그램에 들어가고, 첫 요청 때 순수 Rust 디코더로 풀려 런타임의 `send` 포팅으로 제공됩니다(`ETag`, `Last-Modified`, 304, 206, 416, `HEAD`). 엔진 모드에서는 프레임이 페이로드의 프로그램 JSON 뒤에 붙고, `--native`에서는 컴파일되어 들어갑니다.

그래서 그런 애플리케이션을 빌드하면 시작할 때처럼 빌드 머신에서 애플리케이션의 모듈 코드가 실행됩니다(정확한 문서를 위해 받아들인 비용). 두 번 실행은 실행마다 달라지는 것을 잡지만, 빌드 머신과 서버 사이에서 달라지는 것은 잡지 못합니다. 그래서 빌드 시점 실행에는 상수만 들어가고, 문서는 고정됩니다([알려진 차이](./compatibility#behavior-that-is-not-reproduced)). 비용: `setup()` 하나를 넣은 `hello-world`는 엔진 모드에서 1,756,240바이트, `--native`로 2,055,744바이트 커집니다(swagger-ui-dist 5.35.0: 파일 32개 12,467,151바이트, 프레임 1,699,148바이트. `8b6ce48`, Apple M5).

::: info 채택하지 않은 설계
**생성기를 Rust로 포팅하기**: `@nestjs/swagger`의 explorer와 schema factory는 약 5,600줄이고, 12.1.2와 12.1.3 사이에서만 파일 37개가 바뀌었습니다. 포팅은 릴리스마다 따라가야 하지만, 빌드 시점 실행은 하한을 포함한 모든 릴리스를 그대로 얻습니다. **프론트엔드가 데코레이터를 직접 읽어 문서 만들기**: 플러그인의 메타데이터와 스캐너 규칙을 두 번째로 구현하는 일입니다. **압축된 바이트를 `Content-Encoding`으로 보내기**: `send`는 늘 원래 바이트로 응답하므로 헤더와 본문이 Node와 달라집니다. **`.map` 파일 빼기**: 12.2 MB 중 7.4 MB(프레임에서는 1.15 MB)지만 Node는 이를 제공하므로 바이너리는 404로 응답하게 됩니다. **파일을 압축하지 않고 넣기**: 애플리케이션마다 약 12.5 MB.
:::

## 바이트로 읽는 파일 타입 {#file-types-from-the-bytes}

0.11.0(M16b)부터. `skipMagicNumbersValidation`이 없는 `FileTypeValidator`는 업로드된 파일이 무엇인지 npm 패키지 file-type에 그 바이트로 묻고, Nest는 답의 `mime`만 읽습니다. Swagger 설정과 달리 입력은 요청 시점에만 있으므로 **런타임이 그 함수를 포팅합니다**. file-type 22.3.0의 `fileTypeFromBuffer()`를 문장 단위로, 그 순서대로 옮겼고(Rust 약 2,700줄), 답을 정하는 특이 동작도 그대로입니다. 검사는 매번 0으로 채운 4,100바이트 샘플과 비교하므로 파일 끝을 넘는 검사는 0과 비교됩니다. UTF-8 BOM이나 ID3 태그가 있으면 그 뒤에서 감지를 다시 시작합니다. ZIP, TIFF, ISO 9660은 샘플 너머까지 읽으므로 파일 전체가 답에 영향을 줍니다. gzip은 상수 `application/gzip`이며, Nest가 볼 수 있는 것은 그것뿐입니다. file-type이 압축을 푸는 ZIP 항목 두 개는 `miniz_oxide` crate로 풀고, 그 텍스트는 런타임 자체의 `TextDecoder`, `trim()`, `toLowerCase()`로 처리합니다.

포팅은 입력 92,543개(소스의 구문 트리에서 뽑은 모든 시그니처와 그 잘림, 바이트 뒤집기, 꼬리, 형식별 생성기, 무작위 바이트, 실제 파일)로 Node의 file-type과, 압축 해제기는 deflate 스트림 150,000개로 비교했고 Node 26과 22에서 차이가 없습니다. 엔진에는 66,736바이트가 더해집니다. file-type은 지원하는 모든 `@nestjs/common`이 고정하는 버전인 22.3.0만 받아들입니다([이유](./packages#version-policy)).

::: info 채택하지 않은 설계
**처음 4,100바이트로만 감지**: 그 너머를 읽는 ZIP, TIFF, ID3, PNG, EBML, ASF, ISO 9660에서 틀립니다. **Rust crate `infer`나 `tree_magic`**: 시그니처와 순서가 달라 답도 다릅니다. **빌드할 때 계산한 표**: 감지기는 코드이고 입력은 요청과 함께 옵니다. **내장 JavaScript 런타임의 file-type**: 함수 하나를 위해 약 100 MB가 늘고, 모든 것을 Rust로 한다는 목표에 어긋납니다. **ZIP이나 PNG를 500으로 거부**: docx, xlsx, PNG 업로드마다 Nest와 달라집니다.
:::

## 예약 작업과 시간대 {#scheduled-jobs-and-time-zones}

0.12.0(M17)부터. `@nestjs/schedule`은 `@Cron()` 작업을 cron 4.4.0 위에서 실행합니다. cron은 luxon 3.7과 Node의 ICU 시간대로 다음 실행 시각을 계산하고, 그 시각까지 `setTimeout` 하나를 걸며 틱마다 다시 겁니다. **런타임은 이 셋을 포팅합니다.** 오류 메시지까지 같은 cron의 파서와 다음 시각 탐색을 cron처럼, 시작 시각의 벽시계 필드를 하나씩 맞춘 뒤 DST 변경이 건너뛰거나 반복하는 시각에 대한 luxon의 규칙으로 작업의 시간대에서 다시 읽습니다(luxon은 그 시간대의 *지금* 오프셋으로 추정하므로, 시간을 되돌리는 변경 근처에서 이어지는 시각이 Node에서 뒤로 갈 수도 있고 여기서도 그렇습니다). 시간대의 오프셋은 jiff-tzdb가 넣은 IANA 데이터베이스에서 읽으며, Node의 ICU가 가진 릴리스(2026e)로 고정하고 머신의 zoneinfo는 쓰지 않습니다. 그리고 cron의 `CronJob`과 Nest의 explorer, orchestrator를 Node의 타이머 규칙을 따르는 콜백 타이머 위에서. 빌드는 Node가 각 작업을 마운트할 때 물을 것을 애플리케이션 자신의 cron에 빌드할 때 물으므로, cron이 거부하는 표현식이나 시간대는 cron의 메시지를 인용하는 위치가 표시된 진단이 됩니다. M17b(0.14.0으로 배포)는 애플리케이션이 실행 중에 만드는 작업을 더합니다. 그 자신의 `CronJob`과 `CronTime` 객체, 이들이 돌려주는 luxon `DateTime`(luxon의 ISO 텍스트를 쓰는 메서드 여섯 개), 그리고 4.4.0 옆의 cron 4.4.1과 4.4.2를, 빌드가 각 작업의 cron 복사본에서 읽는 스위치 두 개로. 그 `onTick`은 타이머가 나중에, 읽는 변수의 복사본 위에서 실행하는 화살표 함수이며, Node의 [타이머 전역](./features#timers)과 같은 장치입니다.

포팅은 생성한 케이스 158,060개(30분, 45분, 2시간, 음수, 자정 변경이 있는 23개 시간대의 2015~2036년 모든 DST 변경)와 넣은 모든 시간대의 1970~2100년 각 전환 시점 오프셋으로 Node의 cron, luxon과 비교했고, Node 26과 22에서 차이가 없습니다. 시간에 따른 동작 자체는 실제 Nest와 바이너리를 같은 벽시계 순간에 시작해 작업이 쓰는 줄을 비교합니다([검증](./verification#scheduled-jobs)). 엔진에 들어 있으며(throttler와 합쳐 569,072바이트, 그중 약 207 KB가 tz 데이터), `--native` 빌드는 작업을 예약하는 앱에서만 컴파일합니다.

::: info 버린 설계
**바이너리가 가짜로 쓸 수 있는 시계**(차등 테스트에서 DST를 시험하려고): 제품 안의 테스트 전용 경로입니다. 대신 순수 함수를 Node와 비교합니다. **머신의 zoneinfo**: 대부분의 머신에서 Node의 ICU와 다른 tz 릴리스입니다. **내장 엔진 안의 cron JavaScript**: 약 1,800줄의 포팅을 두고 모든 것을 Rust로 한다는 목표에 어긋납니다. **실행 중에 만드는 작업**을 M17에서: cron과 luxon의 객체가 애플리케이션 값이어야 했고, M17b에서 들어왔습니다. **콜백과 그 함수가 함께 쓰는 변수**(M17b): JavaScript와 똑같지만 모든 클로저에 새 프레임 모델이 필요합니다. 대신 콜백은 복사본을 받고, 복사본이 다르게 답할 형태는 거부합니다. **`DateTime`을 위한 luxon 전체**: cron의 결과에는 메서드 여섯 개면 되고, luxon 자체의 함수는 계속 거부합니다.
:::

## 왜 Rust인가? {#why-rust}

바이너리가 Node 위의 Nest와 달라질 수 있는 곳과 그렇지 않은 곳입니다. 수치는 [2026-12-13 벤치마크](./benchmarks#history-the-2026-12-13-run-without-a-database)(데이터베이스 없는 앱)에서 나왔고, [현재 벤치마크](./benchmarks#results)는 PostgreSQL을 쓰는 앱을 측정합니다.

- **시작.** Node 위의 Nest는 listen하기 전에 자신의 모듈과 `node_modules`를 로드·컴파일하고, 모듈 그래프를 훑고, 데코레이터 메타데이터를 읽고, 프로바이더를 해석합니다. 바이너리는 모듈을 로드하지 않고 데코레이터도 읽지 않습니다. 그래프는 데이터(또는 `--native`에서는 생성된 코드)이고, 런타임 컨테이너가 시작할 때마다 그것을 다시 해석한 뒤 인스턴스를 만들고, 라이프사이클 훅을 실행하고, 소켓을 엽니다. 실행부터 첫 정상 응답까지 측정하면 네이티브 6.0~6.9 ms, 엔진 8.3~9.4 ms, Node 160~194 ms입니다.
- **메모리.** V8 힙도, 로드된 `node_modules`도, JIT도 없습니다. 유휴 RSS는 네이티브 3.0~3.3 MiB, 엔진 6.5~7.1 MiB, Node 99~107 MiB입니다. 핸들러 코드가 다루는 값은 여전히 동적인 JavaScript 값(런타임의 `Value`)이므로, 자체 데이터가 메모리를 대부분 차지하는 앱은 이득이 적습니다.
- **산출물 하나.** 결과물은 실행 파일 하나이며, macOS arm64에서 엔진 모드로 약 2.8MB, `--native`로 1.4~1.7MB입니다(M9 전에 있던 difftest 앱 10개: 2,776,288~2,826,448바이트, 엔진 단독 2,788,672바이트; `--native`로 `hello-world` 1,410,592바이트부터 `pipeline` 1,677,536바이트까지; Apple M5에서 `dist/app`의 `stat -f%z`, 2026-12-14). 실행할 때 Node.js도 `node_modules`도 필요 없습니다. 엔진 모드 바이너리가 더 큰 이유는 엔진이 어떤 앱보다 먼저 빌드되기 때문입니다. 엔진은 런타임 전체와 지원하는 모든 패키지를 담지만, 네이티브 빌드는 앱의 코드가 쓰는 것만 링크합니다. 엔진은 그 뒤 패키지와 함께 커졌습니다. 0.7.0에서 4,771,552바이트, Prisma의 쿼리 컴파일러를 링크한 M14의 최종 코드에서 12,093,904바이트입니다(Apple M5에서 깨끗한 상태로 `cargo build --release --locked -p nest-ultrafast-engine`, `9bd2716`). 엔진 모드 바이너리는 엔진에 앱의 프로그램을 붙인 것이므로 같은 7.3 MB만큼 커졌습니다. `--native` 빌드는 Prisma를 호출하는 앱에만 Prisma의 크레이트를 링크합니다. ZIP 리더와 `miniz_oxide` inflater를 포함한 M16b의 file-type 감지기는 66,736바이트를 더했습니다. 링크되기 전(`462cbb8`)에는 12,922,672바이트, `6102550`에서는 12,989,408바이트입니다(같은 명령, Apple M5). M17의 @nestjs/schedule과 @nestjs/throttler, cron 포팅, 넣은 tz 데이터베이스는 569,072바이트를 더했습니다. `fa56d18`에서 12,989,440바이트, `8edcd0e`에서 13,558,512바이트입니다. M18의 예전 Nest 릴리스(스위치, 그 Logger·404·예외 경로, content-type 1.0.5 포팅)는 67,600바이트를 더했습니다. 0.12.0(`b5f812d`)은 13,558,496바이트, `40bf871`에서 13,626,096바이트입니다(빈 target 디렉터리에 `cargo build --release --locked -p nest-ultrafast-engine`, Apple M5).
- **(아직) 도움이 되지 않는 곳.** 핸들러 코드는 realm lock 아래에서 Node처럼 한 번에 한 요청씩 실행되므로, 애플리케이션 코드에 멀티코어 병렬성은 없습니다. 벤치마크에서 바이너리는 코어 10개 중 많아야 2.6개를 썼습니다. 모든 JavaScript 연산은 런타임의 동적 `Value` 타입을, 엔진 모드에서는 VM까지 거칩니다. 핫 루프가 V8의 JIT를 이길 것이라고 기대하지는 않습니다. 요청마다 가드 세 개와 인터셉터 세 개를 거치는 벤치마크 앱에서 바이너리는 Node보다 초당 요청을 더 많이 처리하지 못합니다.

## 패키지 {#packages}

빌드되지 않는 코퍼스 앱 대부분은 Nest 코어가 아니라 패키지 때문에 막혀 있습니다. M5는 이런 패키지가 들어갈 계층을 추가합니다. 지원하는 패키지는 import 지정자로 식별되고, **세 절반(프론트엔드, 번역기, 런타임)마다 모듈 하나**를 레지스트리 뒤에 두며, 코어는 패키지 이름을 직접 언급하지 않습니다. 엔진 모드에서는 번역기의 패키지 모듈이 패키지가 기여하는 것을 LIR 데이터로 적고, 지원하는 모든 패키지를 링크한 엔진에는 같은 지정자의 모듈이 있어 그 데이터를 런타임의 객체로 바꿉니다. 네이티브 백엔드는 같은 데이터에서 Rust를 출력합니다. [패키지](./packages)를 참고하세요.

::: info 채택하지 않은 설계
**코어 안의 특수 처리**(`if (name === 'ServeStaticModule')`)는 패키지마다 코어 파일 전체에 흩어집니다. **패키지의 JavaScript를 번역**하면 `fs`, 스트림, Express 내부까지 닿아 번역 가능한 부분집합을 크게 벗어납니다. **JavaScript 엔진 내장**은 실행 시점에 JavaScript가 없다는 이 프로젝트의 핵심을 잃게 합니다.
:::

모든 규칙과 그 근거를 담은 전체 설계 문서는 저장소의 [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md)입니다.
