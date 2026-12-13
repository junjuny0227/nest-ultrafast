---
title: 동작 원리
description: TypeScript에서 네이티브 바이너리까지 nest-ultrafast의 파이프라인. 프론트엔드, JSON IR, 번역기, 런타임, 의존성 주입, 패키지 계층.
---

# 동작 원리

`nest-ultrafast build --app <dir>`는 세 단계를 실행하며, `crates/nest-ultrafast-cli`는 그 사이를 잇는 접착제일 뿐입니다.

1. **frontend**(`frontend/`, Node.js)는 TypeScript 컴파일러 API로 애플리케이션을 읽고 IR 또는 진단 목록을 JSON으로 출력합니다.
2. **translate**(`crates/nest-ultrafast-translate`)는 IR을 파싱하고 Nest의 의미를 적용해 Rust 소스 파일 하나를 출력합니다.
3. **cargo**는 생성된 크레이트를 `<app>/.nest-ultrafast/`에서 `crates/nest-ultrafast-runtime`과 함께 빌드하고 바이너리를 `<app>/dist/app`으로 복사합니다.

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
 JSON IR              versioned (irVersion 10), crates/nest-ultrafast-translate/src/ir.rs
        │
        ▼
 nest-ultrafast-translate  Nest semantics without JS evaluation:
        │             path joining, status codes, @Header order, exceptions, route order;
        │             DI wiring checked with the runtime's container (NU0009);
        │             method bodies lowered to Rust over the runtime's JS value type,
        │             async ones to async blocks resumed by the microtask queue
        ▼
 <app>/.nest-ultrafast/    generated Rust crate (src/main.rs + Cargo.toml)
        │
        ▼
 cargo build          links nest-ultrafast-runtime (hyper; Express 5 routing, body parsing
        │             and res.send; Nest pipes, ValidationPipe, guards, interceptors
        │             and exceptions; the DI container;
        │             JavaScript values, promises and console.log)
        ▼
 <app>/dist/app       native executable
```

각 계층은 한 종류의 지식만 맡습니다. 그래서 동작이 틀렸을 때 고칠 곳이 한 군데입니다.

## 프론트엔드: 프로그램에 대한 사실 {#frontend-facts-about-the-program}

- `nest build`와 같은 방식으로 프로젝트를 읽고 **전체 타입 검사**를 합니다. `tsc`가 거부하는 프로그램은 `NU0000`으로 보고하고 번역하지 않습니다.
- 데코레이터와 `NestFactory`를 **심볼 해석**으로, 즉 로컬 이름이 아니라 심볼이 선언된 곳(`@nestjs/common`, `@nestjs/core`)으로 식별합니다. `import { Get as Read }`도 동작하고, `Get`이라는 이름의 로컬 함수를 Nest의 것으로 착각하지 않습니다.
- 각 의존성의 **토큰**을 TypeScript가 `design:paramtypes`에 쓰는 방식 그대로, 또는 `@Inject(token)`이 가리키는 값으로 기록합니다.
- **데코레이터가 실행되는 동안 클래스 참조가 무엇으로 평가되는지** 기록합니다. Node가 로드하는 순서대로 엔트리 파일부터 파일을 따라가며, 아직 로드 중인 파일의 클래스 참조를 `undefined`(CommonJS) 또는 `ReferenceError`(ES 모듈)로 표시합니다. 순환 import가 Nest 앱을 깨뜨리는 방식이 바로 이것이고, Nest의 오류도 이를 보고합니다.
- 각 메서드 본문을 IR 문장으로 읽습니다. JavaScript 부분집합을 충실히 옮겨 적는 것이지 평가하는 것이 아닙니다.
- 이 사실들을 **해석하지 않습니다**. `@Controller('/items/')`와 `@Put('/one/')`을 결합하지 않고, 어느 `@Header`가 이기는지도 정하지 않습니다. 원래의 사실이 그대로 IR에 들어갑니다.

## IR 경계 {#the-ir-boundary}

프론트엔드와 번역기는 버전이 붙은 JSON 문서(`irVersion`, 현재 10)에서 만납니다. Rust 쪽에서는 `crates/nest-ultrafast-translate/src/ir.rs`에 `deny_unknown_fields`로 정의되어 있습니다. 호환되지 않는 변경은 양쪽의 버전을 함께 올리고, 번역기는 버전이 맞지 않으면 거부합니다.

- **각 절반을 교체할 수 있습니다.** TypeScript 리더를 다른 TypeScript 구현으로 옮겨도 Rust 쪽은 건드리지 않습니다.
- **각 절반을 따로 테스트할 수 있습니다.** `tests/codegen.rs`는 손으로 쓴 IR 문서를 코드 생성기에 넣습니다. Node는 관여하지 않습니다.
- **`--emit`이 경계를 보여 줍니다.** IR과 생성된 Rust 코드를 출력합니다.

프론트엔드는 **TypeScript 6.0.3**에 고정되어 있습니다. 프로그래밍 방식의 컴파일러 API(`ts.createProgram`, 타입 체커, `ts.getDecorators`)가 필요한데, 네이티브 포트인 TypeScript 7에는 이 API가 없습니다.

## 번역기: Nest의 의미 {#translate-nest-semantics}

`nest.rs`에는 JavaScript를 평가하지 않아도 되는 Nest의 규칙이 있습니다. 경로 결합, 기본 상태 코드, `@Header` 순서, 내장 예외, 각 파라미터 데코레이터가 읽는 요청 부분, 전역 접두사와 제외 규칙, 등록 순서입니다. `wiring.rs`는 런타임과 같은 컨테이너로 모듈 그래프를 해석합니다. `codegen.rs`는 프로바이더와 컨트롤러마다 Rust 구조체 하나, TypeScript 메서드마다 Rust 메서드 하나를 출력하고, `handler.rs`는 각 본문을 **JavaScript 연산 하나당 런타임 호출 하나**로 낮춥니다.

```ts [difftest/apps/params/src/users.controller.ts]
@Delete(':id')
@HttpCode(204)
remove(@Param('id', new ParseIntPipe()) id: number) {
  if (id === 0) {
    throw new NotFoundException(`User ${id} not found`);
  }
  return { removed: id };
}
```

```rust [nest-ultrafast build --emit (excerpt)]
/// `@Delete(":id")` remove (src/users.controller.ts:28)
fn remove(self: &Arc<Self>, mut v_id: Value) -> Outcome {
    let this = self;
    if (Value::Bool(js::strict_equals(&v_id.clone(), &Value::Number(0.0)))).truthy() {
        return Err(Thrown::builtin(404, "Not Found", &[js::template(&["User ", " not found"], &[v_id.clone()])?]));
    }
    return Ok(Value::object(vec![("removed", v_id.clone())]));
    Ok(Value::Undefined)
}
```

숫자에 대한 `===`, `String()`을 거치는 `${id}`, `{ removed: id }`의 키 순서는 각각 JavaScript 규칙을 따르는 런타임 `js` 모듈 호출입니다. 생성된 코드의 주석은 TypeScript 소스의 줄을 가리킵니다.

## 런타임: Express, Nest, JavaScript {#runtime-express-nest-and-javascript}

`crates/nest-ultrafast-runtime`은 네트워크로 관찰되는 모든 것이며, Node에서 `@nestjs/platform-express`(Express 5) 위에 올린 NestJS 12 앱과 같도록 작성되어 있습니다.

| 모듈 | 재현하는 것 |
| --- | --- |
| `server.rs` | tokio 위의 hyper HTTP/1.1 서버. Node처럼 듀얼 스택, 헤더 값은 Latin-1로 읽음 |
| `router.rs`, `path_pattern.rs` | Express 5 매칭, `setGlobalPrefix()` 제외 규칙용 path-to-regexp 8 문법 |
| `querystring.rs`, `body.rs`, `request.rs` | `req.query`, Nest 기본 JSON·urlencoded 파서, `@Param`/`@Query`/`@Body`/`@Headers`가 읽는 값 |
| `pipes.rs`, `pipeline.rs`, `validation.rs` | 파싱 파이프, router execution context(가드, 인터셉터, 파이프), `ValidationPipe` |
| `exception.rs`, `dispatch.rs`, `express.rs` | `BaseExceptionFilter`, 라우트 디스패치와 404, `res.send`(content type, `ETag`, freshness, `HEAD`) |
| `di.rs`, `realm.rs` | Nest의 DI 컨테이너, realm lock |
| `js/` | JavaScript 값, promise와 마이크로태스크 큐, `console.log`(`util.inspect`), `JSON`, 타이머, `randomUUID()` |
| `serializer.rs` | `ClassSerializerInterceptor`(class-transformer의 `instanceToPlain`) |
| `middleware.rs`, `packages/` | 라우트 뒤의 Express 레이어 스택, 지원하는 패키지 |
| `signal.rs` | `app.enableShutdownHooks()` |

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

Node는 이벤트 루프 콜백 하나를 실행한 뒤 다음 콜백 전에 마이크로태스크 큐를 비웁니다. 번역된 핸들러가 await하는 것 중 I/O를 기다리는 것은 없으므로, **realm lock**은 이런 콜백 하나 동안 유지됩니다. 디스패처가 잠금을 잡고, 핸들러를 호출하고, 마이크로태스크 큐가 빌 때까지 실행하고, 응답을 직렬화합니다. Node에서처럼 서로 다른 연결의 요청은 끼어들지 않습니다. HTTP 파싱, 본문 파싱, 라우팅, 응답 쓰기는 여전히 tokio 런타임에서 병렬로 실행됩니다.

지금까지 유일한 실제 대기는 타이머 `await new Promise(resolve => setTimeout(resolve, ms))`입니다. 타이머를 기다리는 핸들러는 잠금을 쥐고 있지 않으므로, Node의 이벤트 루프에서처럼 그동안 다른 요청이 실행됩니다.

## 패키지 {#packages}

빌드되지 않는 코퍼스 앱 대부분은 Nest 코어가 아니라 패키지 때문에 막혀 있습니다. M5는 이런 패키지가 들어갈 계층을 추가합니다. 지원하는 패키지는 import 지정자로 식별되고, **세 절반(프론트엔드, 번역기, 런타임)마다 모듈 하나**를 레지스트리 뒤에 두며, 코어는 패키지 이름을 직접 언급하지 않습니다. [패키지](./packages)를 참고하세요.

::: info 채택하지 않은 설계
**코어 안의 특수 처리**(`if (name === 'ServeStaticModule')`)는 패키지마다 코어 파일 전체에 흩어집니다. **패키지의 JavaScript를 번역**하면 `fs`, 스트림, Express 내부까지 닿아 번역 가능한 부분집합을 크게 벗어납니다. **JavaScript 엔진 내장**은 실행 시점에 JavaScript가 없다는 이 프로젝트의 핵심을 잃게 합니다.
:::

모든 규칙과 그 근거를 담은 전체 설계 문서는 저장소의 [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md)입니다.
