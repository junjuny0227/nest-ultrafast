---
title: 예외 필터
description: nest-ultrafast가 Nest의 내장 예외 계층처럼 예외에 응답하는 방식과, 커스텀 예외 필터가 지금은 빌드를 실패시키는 이유.
---

# 예외 필터

Nest의 **내장 예외 계층**은 재현됩니다. 핸들러, 가드, 인터셉터, 파이프에서 빠져나온 모든 예외에 `BaseExceptionFilter`와 똑같이 응답합니다. **커스텀 예외 필터는 아직 번역하지 않으며**, [로드맵](../roadmap#next)에 있습니다. 예외는 WebSocket 게이트웨이입니다. `main`에서는(M24, 아직 배포하지 않음) 메시지에 `@UseFilters()`를 쓸 수 있습니다([게이트웨이](../compatibility#gateways)). 0.4.0(M10)부터 애플리케이션 코드가 `try`/`catch`/`finally`로 오류를 직접 잡을 수 있습니다.

## 내장 예외 계층 {#the-built-in-exception-layer}

`throw new NotFoundException(...)`, `HttpException`과 `@nestjs/common`의 다른 내장 하위 클래스(`BadRequestException`, `ConflictException` 등)는 자기 상태 코드와 기본 설명을 갖습니다(`NotFoundException`은 404, `"Not Found"`). 본문은 Nest의 키 순서를 따르는 `HttpException.createBody`입니다.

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

```txt
DELETE /users/0  →  404
{"message":"User 0 not found","error":"Not Found","statusCode":404}
```

- 응답으로 넘긴 객체는 그대로 보냅니다.
- 그 밖에 던져진 모든 것, 예를 들어 번역된 코드에서 난 `TypeError`(`Cannot read properties of undefined (reading 'x')`)는 Nest의 500 `{"statusCode":500,"message":"Internal server error"}`입니다.
- `await` 전이든 후든 reject된 promise는 동기 throw와 같은 응답이 됩니다.
- `HttpException`의 상태 코드는 200~599 사이의 숫자이거나 `HttpStatus` 멤버여야 합니다.

차등 테스트는 모든 종류의 예외 본문을 다룹니다. 메시지 없음, 메시지, 설명, 객체, 배열, 옵션, `HttpException`, 빈 메시지, 500이 되는 `TypeError`입니다.

## 빌드를 실패시키는 것 {#what-fails-the-build}

| 구문 | 코드 |
| --- | --- |
| 컨트롤러나 핸들러의 `@UseFilters(...)` | [NU0001](../diagnostics#nu0001) |
| `APP_FILTER` 프로바이더 | [NU0005](../diagnostics#nu0005) |
| `app.useGlobalFilters(...)` 등 NU0006에 없는 부트스트랩 호출 | [NU0006](../diagnostics#nu0006) |
| `new <HttpException 클래스>(...)`, `new Error(message)`와 그 표준 하위 클래스 여섯 개, 잡은 오류가 아닌 것의 `throw`(`throw 'text'`, `extends Error`인 애플리케이션 클래스). 잡은 오류의 다른 속성(`err.code`), 함수에 넘기기, 저장하기(0.5.0부터는 `err.message`, `err.name`, `String(err)`, `Logger`나 `console`로 출력하기를 실행 시점에 정확히 읽거나 거부) | [NU0004](../diagnostics#nu0004) |

```txt
error[NU0001]: `@UseFilters` is not supported yet
  --> src/cats.controller.ts:7:1
```

::: tip 힌트
Express 수준의 오류도 Nest를 따릅니다. 잘못된 JSON 본문은 V8 메시지를 담은 본문 파서의 400, 퍼센트 디코딩되지 않는 파라미터는 400, 매칭되는 라우트가 없으면 Nest의 `Cannot GET /x` 404입니다(실제 앱처럼 전역 접두사 밖에서는 Express의 HTML 404 페이지).
:::
