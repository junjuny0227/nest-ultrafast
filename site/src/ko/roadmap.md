---
title: 로드맵
description: nest-ultrafast의 마일스톤. 끝난 것, 진행 중인 것, 다음에 올 것.
---

# 로드맵

nest-ultrafast는 마일스톤 단위로 자랍니다. 마일스톤은 그 기능들이 빌드되고, [차등 테스트](./verification)에서 실제 Nest와 일치하고, 범위 밖의 모든 것이 위치가 표시된 진단으로 빌드를 실패시킬 때 끝납니다.

## 완료 {#done}

1. **M0**, 애플리케이션의 뼈대: 루트 모듈의 컨트롤러, 라우트 데코레이터, `NestFactory.create(AppModule)`과 `app.listen(port)`.
2. **M1**, 요청 입력과 핸들러 로직: `@Param`, `@Query`, `@Body`, `@Headers`, 파싱 파이프, `@HttpCode`, `@Header`, 그리고 정해진 JavaScript 부분집합으로 쓴 핸들러 본문.
3. **M2**, 의존성 주입: 프로바이더, 생성자 주입, 모듈 imports와 exports, 라이프사이클 훅, 빌드 오류가 되는 연결 오류(`NU0009`).
4. **M3**, 비동기 핸들러·서비스와 `console.log`(M3a), 파이프, `ValidationPipe`, 가드, 인터셉터(M3b).
5. **nestjs/nest의 `sample/01-cats-app`과 일치**: 코퍼스 케이스 20/20.
6. **M4**, 커스텀 프로바이더, `@Inject` 토큰, 애플리케이션의 동적 모듈.
7. **부트스트랩 quick win**: `setGlobalPrefix`, `enableShutdownHooks`, `module.hot`, `ClassSerializerInterceptor`, `randomUUID()`(코퍼스 39개 중 5개 빌드, 3개 일치).
8. **M6**, [엔진 모드](./how-it-works#engine-mode), 당시에는 `build --engine`(옵트인): 미리 빌드한 엔진(런타임과 바이트코드 VM)에 앱의 lowering된 프로그램(LIR)을 붙이며, Rust 툴체인이 필요 없습니다. 차등 테스트 앱 열 개 모두가 엔진 모드에서 일치하고(531/531), 연결 오류 14개와 종료 시그널 3개도 일치하며, 네이티브 백엔드도 같은 lowering에서 Rust를 출력합니다(새 진단 [`NU0011`](./diagnostics#nu0011)).
9. **M7**, 엔진 모드가 기본 빌드: `nest-ultrafast build`에 Rust 툴체인이 필요 없고, cargo 빌드는 `--native`로 남으며, `--engine`은 폐기 예정인 별칭으로 받아들입니다. 차등 테스트(531/531), 연결(14/14)·종료(3/3) 검사, 코퍼스(39개 중 8개 빌드, 6개 일치)를 CI에서도 두 모드로 실행하고, [벤치마크](./benchmarks)가 같은 앱으로 Node, 네이티브, 엔진을 비교합니다.
10. **M8**, devDependency로 쓰는 [npm 배포](./deployment): 런처와 프론트엔드를 담은 `nest-ultrafast` 패키지, 여섯 플랫폼(macOS와 Linux, glibc와 musl)용 미리 빌드한 CLI·엔진 패키지, [`nest-ultrafast check`](./deployment#check-without-building), [`build --target`](./deployment#build-for-another-platform), 배포 전에 모든 플랫폼을 빌드·패킹·설치·테스트하는 릴리스 워크플로, 그리고 [Docker 예제](./deployment#docker). 2026-12-14에 0.1.0을 npm에 배포했습니다. Windows는 M8에 포함되지 않으니 WSL2나 Docker를 쓰세요.

## 진행 중 {#in-progress}

11. **M5**, 공식 패키지를 하나씩 지원. 패키지 계층, `@nestjs/serve-static`, `@nestjs/cache-manager`, `@nestjs/event-emitter`는 완료(코퍼스 39개 중 8개 빌드, 6개 일치). 아직 남은 것: `forRootAsync()`/`registerAsync()`, `renderPath`, `setHeaders`, `transformIndexHtml`, `exclude`의 정규식, 캐시 스토어, 와일드카드·비동기 리스너, 그리고 그 밖의 모든 패키지.
12. **M9**, 실제 애플리케이션. 첫 부분은 완료해 0.2.0으로 배포했습니다.
    - 기본 `nest new` 앱이 코드 변경 없이 빌드되고 두 모드에서 실제 Nest와 일치합니다. [`@nestjs/observe`](./packages#nestjs-observe)는 연결되지 않은 상태로 재현하고(텔레메트리는 보내지 않으며, 연결을 일으킬 것은 빌드나 시작 시점에 실패), `NestFactory.create()` 옵션은 하나씩 읽습니다([`NU0006`](./diagnostics#nu0006)).
    - 실제 `.env` 파일과 `process.env` 의미를 따르는 [`@nestjs/config`](./packages#nestjs-config)(12.1.1로 차등 테스트), 그리고 번역된 코드의 `process.env.NAME`.
    - 차등 테스트는 앱 15개, 두 모드 모두 656/656이 됐고, `difftest/observe.mjs`가 Observe의 로그 줄을 비교하며(6/6), CI 워크플로가 push마다·매일 최신 `@nestjs/cli` 12.x로 새 앱을 만들어 확인합니다.

    코퍼스는 39개 중 8개 빌드, 6개 일치 그대로입니다. `@nestjs/config`를 쓰는 유일한 샘플(`39-file-storage`)은 여전히 `@nestjs/storage` 등이 필요하고, `nest new` 앱은 샘플이 아니기 때문입니다. M9의 다음 일: 코퍼스 데이터가 가장 많이 풀어 준다고 말하는 것, 그리고 실제 앱이 다음으로 쓰는 `@nestjs/config` 옵션(`expandVariables`, `KEY`로 네임스페이스 주입).

    0.2.1로 배포: [테스트한 범위 버전 정책](./packages#version-policy). 지원하는 모든 패키지, 그 패키지가 실행하는 패키지, Nest 코어가 정확한 버전 하나 대신 테스트한 버전부터 다음 메이저 전까지(0.x는 다음 마이너 전까지) 받아들이며, Nest 코어는 `>=12.6.2 <13.0.0`입니다([알려진 차이](./compatibility#what-the-behavior-is-compared-against)). [매일 실행하는 drift 워크플로](./verification#the-drift-workflow)가 범위 안의 최신 버전을 두 모드로 차등 테스트합니다.

    0.2.1 이후 `main`에 추가: [실제 앱 코퍼스](./verification#the-real-app-corpus), 즉 커밋으로 고정한 GitHub의 NestJS 앱 42개와, 이를 위한 `nest-ultrafast check --json`. **42개 중 아직 빌드되는 앱은 없으며**, 순위를 매긴 차단 요인이 다음 일을 정했습니다.

## 다음 {#next}

2026-12-14, 실제 앱 코퍼스를 보고 소유자가 다음 단계를 정했습니다.

13. **값싼 수정을 먼저 하고, 실제 앱 코퍼스를 다시 측정합니다.** TypeScript 5용으로 쓴 tsconfig와의 호환(그대로 두면 24개 앱이 `NU0000`에서 멈추고, 그중 13개는 앱 자체의 `tsc`가 통과), 실제 앱이 쓰는 `main.ts`/부트스트랩 형태(가장 많은 앱을 막는 코어 요인: `bootstrap()` 옆의 문장 13개 앱, 다른 형태로 부르는 `bootstrap()` 11개, 설정에서 읽는 listen 포트 11개), 그리고 `TS5069` 버그(`composite: false`인데 `declarationMap`을 남겨 둠, 2개 앱)입니다. 이것이 먼저인 이유: 알려진 차단 요인은 하한입니다. TypeScript 오류나 프론트엔드가 읽지 못하는 `main.ts`가 그 뒤의 모든 것을 가리기 때문입니다. 이 수정들은 값싸고, 다음 측정이 그 뒤에 무엇이 있는지 보여 줍니다.
14. **병행해서 JavaScript 인터롭 스파이크**: 실제 npm 패키지 코드를 실행하는 JavaScript 엔진을 바이너리에 넣는 실험입니다. 데이터가 그쪽을 가리킵니다. 막는 앱 수 순서대로 패키지를 하나씩 지원하면 76번째 수정 전에는 알려진 차단 요인이 0인 앱이 하나도 없지만, 임의의 npm 호출을 허용하면 11번째 수정 뒤에 1개, 20번째 뒤에 6개 앱이 0이 됩니다. 스파이크는 약속이 아니라 실험이며, 그 결과가 인터롭을 다음 마일스톤으로 삼을지 정합니다.
15. **다음이 아닌 것: 패키지별 지원**(Swagger부터). `@nestjs/swagger`가 가장 많은 앱(41개 중 32개)을 막지만, 그것만 지원해서는 빌드되는 앱이 하나도 생기지 않습니다.

그 뒤: **예외 필터**와 남은 코어 부트스트랩 호출(Nest 기본값이 아닌 `NestFactory.create()` 옵션, 예를 들어 `cors: true`와 `logger`, server-sent events, 독립 실행 애플리케이션 컨텍스트), 빌드되고 통과하는 nestjs/nest 샘플 앱 **코퍼스** 늘리기, nestjs/nest 자체 테스트의 **호환성 원장(compat ledger)**.

## 호환성 원장 {#the-compatibility-ledger}

차등 테스트는 그 테스트를 위해 작성한 앱을 확인합니다. 원장은 nest-ultrafast를 **nestjs/nest 자체의 테스트 스위트**(`packages/*/test`와 `integration/*`)에 대해, 코퍼스와 같은 고정 커밋에서 확인할 것입니다. 아직 아무것도 옮기지 않았고 테스트 수도 세지 않았으므로 합계는 없습니다. 계획은 다음과 같습니다.

1. **목록 작성**: 고정 커밋에서 테스트 파일과 케이스를 실제 개수로 나열합니다.
2. **분류**: 각 케이스를 범위 안(번역된 앱이 HTTP로 보여 주는 동작) 또는 범위 밖(Node 전용 내부 구현)으로 나누고, 각각 이유를 적습니다.
3. **이식**: 범위 안의 케이스를 옮깁니다. 통합 테스트는 차등 테스트 앱과 케이스가 되고, 단위 테스트는 원래 파일과 테스트 이름을 인용하는 Rust 테스트가 됩니다.
4. **원장**: 패키지나 스위트마다 파일 하나, 각 항목에는 상태(`not_ported`, `ported_pass`, `ported_fail`, `out_of_scope`)를 두고, 요약은 손으로 쓰지 않고 이 파일들에서 계산합니다.

기능의 테스트는 그 기능을 만들 때 옮기므로, 원장은 끝난 것뿐 아니라 빠진 것도 보여 줍니다.
