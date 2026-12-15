---
title: 컨트롤러
description: nest-ultrafast가 번역하는 NestJS 컨트롤러 기능과 빌드를 실패시키는 기능.
---

# 컨트롤러

컨트롤러의 라우트는 Nest 애플리케이션에서 네트워크로 관찰되는 부분입니다. 그래서 Express 5와 Nest가 등록하고 응답하는 방식 그대로 번역합니다. 같은 경로, 같은 순서, 같은 상태 코드, 헤더, 본문을 냅니다.

## 라우팅 {#routing}

경로 접두사를 선택적으로 받는 `@Controller()`, 그리고 경로가 있거나 없는 라우트 데코레이터 `@Get`, `@Post`, `@Put`, `@Patch`, `@Delete`를 지원합니다. 동기 핸들러와 `async` 핸들러 모두 동작합니다.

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

번역기는 JavaScript를 평가하지 않아도 되는 Nest의 규칙을 적용합니다.

- **경로 결합**: Nest의 route path factory와 같습니다. 각 부분에 앞 슬래시를 붙이고, 빈 세그먼트는 없애며, 결과는 절대 비어 있지 않습니다(`'/items/' + '/one/'`은 `/items/one`).
- **매칭**: Express 5와 같습니다. 대소문자를 구분하지 않고, 끝 슬래시 하나를 허용하며, 원래 경로를 비교하고 파라미터는 `decodeURIComponent`로 퍼센트 디코딩합니다. 디코딩되지 않는 파라미터는 Express처럼 다른 메서드의 라우트라도 400입니다.
- **등록 순서**: 모듈별, 컨트롤러별(`controllers` 배열 순서), 메서드별로 등록합니다. Express는 처음 매칭되는 라우트를 쓰므로 이 순서는 관찰됩니다. hello-world 앱에서 두 번째 `@Get('count')`는 Node에서처럼 도달할 수 없습니다.

::: tip 힌트
라우트 경로는 문자열 리터럴 하나입니다. `/`로 나눈 각 세그먼트는 리터럴 텍스트이거나 `:id` 같은 세그먼트 전체 파라미터입니다. 테스트한 애플리케이션들이 쓰는 범위는 이것으로 충분하며, 와일드카드와 선택적 그룹은 다음 단계입니다(아래 참고).
:::

## 요청 입력 {#request-input}

| 데코레이터 | 읽는 것 | 비고 |
| --- | --- | --- |
| `@Param()` / `@Param('id')` | 라우트 파라미터 | Express처럼 퍼센트 디코딩 |
| `@Query()` / `@Query('page')` | 쿼리 문자열 | Express 5(`querystring`)처럼 파싱: 반복된 키는 배열, `+`는 공백 |
| `@Body()` / `@Body('name')` | 요청 본문 | Nest 기본 JSON·urlencoded 파서, 잘못된 JSON의 400과 100kb 제한 포함 |
| `@Headers()` / `@Headers('x-token')` | 요청 헤더 | 대소문자 무시, 반복 헤더는 Node의 규칙대로 |
| `@Req()` / `@Request()`(M10) | 요청 객체 | `method`, `url`, `originalUrl`, `path`, `headers`, `params`, `query`, `body`, `get(name)`, 그리고 가드가 설정한 값(`req.user`) |
| `@Res()` / `@Response()`(M10) | 응답 객체 | `{ passthrough: true }`면 상태 코드, 헤더, 쿠키를 정하고, 없으면 핸들러가 Express 5의 의미대로 직접 보냄(`json`, `send`, `end`, `redirect`, `sendStatus`) |
| `createParamDecorator()`로 만든 데코레이터(M10) | 팩토리가 반환하는 값 | 요청마다 가드와 인터셉터 다음에 실행, 파이프 가능 |

`@Param`, `@Query`, `@Body`에는 `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`, `ParseUUIDPipe`(M10), `ValidationPipe` 또는 애플리케이션의 파이프 클래스를 붙일 수 있고, 파라미터에 기본값이나 구조 분해 패턴을 쓸 수 있습니다(M10). M10의 형태는 `main`에 있고 아직 배포하지 않았습니다. [파이프](./pipes)를 참고하세요.

## 상태 코드와 헤더 {#status-code-and-headers}

- 상태 코드는 `@HttpCode()`의 인자(숫자 또는 `HttpStatus` 멤버)이고, 없으면 `POST`는 201, 나머지는 200입니다.
- `@Header(name, value)`는 문자열 리터럴 두 개를 받습니다. 데코레이터는 아래에서 위로 적용되므로 같은 이름의 `@Header`가 두 개면 맨 위의 것이 이깁니다. Nest는 파이프가 실행되기 전에 상태 코드와 이 헤더들을 설정하므로, 파이프가 낸 400에도 남아 있습니다.
- 응답은 Express의 `res.send` 규칙으로 보냅니다. `X-Powered-By: Express`, 텍스트는 `text/html; charset=utf-8`, JSON은 `application/json; charset=utf-8`, `Content-Length`, weak `ETag`, 일치하는 `If-None-Match`에 대한 `304`, `GET` 라우트로 처리하는 `HEAD`, `204`의 빈 본문까지 같습니다.

## 핸들러 본문 {#handler-bodies}

핸들러 본문은 JavaScript의 의미를 그대로 지키는 런타임 값 타입 위의 Rust 코드로 컴파일됩니다. 지원하는 부분집합은 `const`/`let`, `if`/`else`, `return`, `throw new NotFoundException(...)`(그리고 `HttpException`과 다른 내장 하위 클래스), 리터럴과 템플릿 리터럴, 프로퍼티 읽기와 대입, 산술과 비교, `===`, `!==`, `&&`, `||`, `??`, `!`, `?:`, 객체 스프레드, `this.field`, `this.method()`, `this.provider.method()`, `async`/`await`, 화살표 함수를 쓰는 `push`/`find`/`findIndex`/`filter`/`map`, `String()`, `Number()`, `JSON.stringify()`, `Promise.resolve()`, `Promise.all()`, `console.log()`이고, M10부터(`main`) 옵셔널 체이닝, 구조 분해, 반복문, `switch`, `typeof`/`instanceof`, `try`/`catch`/`finally`, `throw new Error()`, 모듈 수준 `const`·enum·함수, `this.logger` 줄도 됩니다. 전체 목록은 [NU0004](../diagnostics#nu0004)에 있습니다.

## 빌드를 실패시키는 것 {#what-fails-the-build}

| 구문 | 코드 |
| --- | --- |
| `@Next()`, 데코레이터가 없는 핸들러 파라미터, rest 파라미터 | [NU0003](../diagnostics#nu0003) |
| `@Redirect()` 등 위에 없는 데코레이터, 한 핸들러에 라우트 데코레이터 둘 이상 | [NU0001](../diagnostics#nu0001) |
| `@Header('Content-Type', ...)` 등 Express가 직접 설정하는 헤더 | [NU0001](../diagnostics#nu0001) |
| 와일드카드(`*rest`), 선택적 부분(`{/:id}`), 세그먼트 안의 파라미터(`:id.json`), 경로 배열 | [NU0002](../diagnostics#nu0002) |
| `.then()`, `new Promise()`(`setTimeout` 지연 제외), `for...in`, 레이블, 정규식 리터럴, 문자열·배열(`push`/`find`/`findIndex`/`filter`/`map` 외)·`Map`/`Set`·`Date`의 메서드, `res.sendFile()`/`render()`와 값으로 쓴 응답 객체 | [NU0004](../diagnostics#nu0004) |

::: warning 빌드가 볼 수 없는 요청
몇 가지 *요청*은 아직 파싱하지 않습니다. 대괄호 키가 있는 urlencoded 본문(`a[b]=c`), 압축된 요청 본문(`Content-Encoding: gzip` 등), UTF-16이나 UTF-32 charset의 JSON입니다. 바이너리는 추측하지 않고 `500`으로 응답하며 이유를 stderr에 씁니다. 실제 Nest는 이런 요청에 정상 응답합니다. [알려진 차이](../compatibility)를 참고하세요.
:::
