---
title: 로드맵
description: nest-ultrafast의 마일스톤. 끝난 것과 다음에 올 것.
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

11. **M5**, 공식 패키지를 하나씩 지원. 2026-12-15에 닫았습니다. 패키지 계층, `@nestjs/serve-static`, `@nestjs/cache-manager`, `@nestjs/event-emitter`(코퍼스 39개 중 8개 빌드, 6개 일치). 그 뒤의 패키지는 실제 앱 코퍼스가 고른 실행에서 왔습니다. M10의 `@nestjs/swagger`, M11의 `@nestjs/jwt`와 `@nestjs/passport`. M5가 남긴 것은 [다음](#next)에 있습니다.
12. **M9**, 실제 애플리케이션. 세 번의 배포 뒤 2026-12-15에 닫았습니다. 첫 부분은 0.2.0으로 배포했습니다.
    - 기본 `nest new` 앱이 코드 변경 없이 빌드되고 두 모드에서 실제 Nest와 일치합니다. [`@nestjs/observe`](./packages#nestjs-observe)는 연결되지 않은 상태로 재현하고(텔레메트리는 보내지 않으며, 연결을 일으킬 것은 빌드나 시작 시점에 실패), `NestFactory.create()` 옵션은 하나씩 읽습니다([`NU0006`](./diagnostics#nu0006)).
    - 실제 `.env` 파일과 `process.env` 의미를 따르는 [`@nestjs/config`](./packages#nestjs-config)(12.1.1로 차등 테스트), 그리고 번역된 코드의 `process.env.NAME`.
    - 차등 테스트는 앱 15개, 두 모드 모두 656/656이 됐고, `difftest/observe.mjs`가 Observe의 로그 줄을 비교하며(6/6), CI 워크플로가 push마다·매일 최신 `@nestjs/cli` 12.x로 새 앱을 만들어 확인합니다.

    코퍼스는 39개 중 8개 빌드, 6개 일치 그대로입니다. `@nestjs/config`를 쓰는 유일한 샘플(`39-file-storage`)은 여전히 `@nestjs/storage` 등이 필요하고, `nest new` 앱은 샘플이 아니기 때문입니다.

    0.2.1로 배포: [테스트한 범위 버전 정책](./packages#version-policy). 지원하는 모든 패키지, 그 패키지가 실행하는 패키지, Nest 코어가 정확한 버전 하나 대신 테스트한 버전부터 다음 메이저 전까지(0.x는 다음 마이너 전까지) 받아들이며, Nest 코어는 `>=12.6.2 <13.0.0`입니다([알려진 차이](./compatibility#what-the-behavior-is-compared-against)). [매일 실행하는 drift 워크플로](./verification#the-drift-workflow)가 범위 안의 최신 버전을 두 모드로 차등 테스트합니다.

    0.3.0으로 배포: [실제 앱 코퍼스](./verification#the-real-app-corpus), 즉 커밋으로 고정한 GitHub의 NestJS 앱 42개, 이를 위한 `nest-ultrafast check --json`, 그리고 [이번 라운드](#this-round). **42개 중 아직 빌드되는 앱은 없습니다.** 이를 빌드되게 하는 일은 M10, M11, [다음](#next)이 이어 갑니다.

## 0.3.0 라운드 {#this-round}

2026-12-14, 실제 앱 코퍼스를 보고 소유자가 이번 라운드를 정했습니다. 완료해 0.3.0으로 배포했습니다.

13. **값싼 수정을 먼저 하고, 실제 앱 코퍼스를 다시 측정합니다.**
    - TypeScript 5를 설치한 앱은 tsconfig를 TypeScript 5의 기본값과 규칙으로 읽고, `TS5069` 버그(`composite: false`인데 `declarationMap`을 남겨 둠)를 고쳤습니다([`NU0000`](./diagnostics#nu0000)).
    - tsconfig와 엔트리 파일을 `nest build`, `nest start`와 같은 방식으로 고릅니다. `tsConfigPath`, 솔루션 형태 tsconfig, 빌드 출력에서 거꾸로 찾는 엔트리, Nest 모노레포 프로젝트입니다([`NU0008`](./diagnostics#nu0008)). 프론트엔드는 16 GB 힙 한도로 실행합니다.
    - 실제 앱이 쓰는 `main.ts` 형태([목록](./diagnostics#nu0006)): CORS, `process.env`나 `ConfigService`에서 읽는 포트와 호스트, `app.get()`, Nest의 `Logger`와 `useLogger()`, `bootstrap().catch()`, `const` 화살표 함수이거나 import한 부트스트랩. 차등 테스트는 앱 23개, 두 모드 모두 752/752가 됐고, `difftest/startup.mjs`가 시작 과정 자체를 비교합니다(49/49).
    - `1012db9`에서 다시 측정한 코퍼스: 앱 자체의 `tsc`가 통과하는 13개 중 12개가 `NU0000`을 지나고, `NU0008`에서 멈추는 앱은 없으며, 7개가 `main.ts`를 지나 모듈까지 읽히고, 여전히 42개 중 0개가 빌드됩니다([수치](./verification#the-real-app-corpus)).
14. **JavaScript 인터롭 스파이크**: 바이너리 안의 JavaScript 엔진이 실제 npm 패키지 코드를 실행할 수 있는지, 비용은 얼마인지. Apple M5에서 Node 26.13.0과 비교해 측정했고 [docs/design/js-interop-spike.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/design/js-interop-spike.md)에 정리했습니다.
    - Rust 호스트에 넣은 QuickJS, Boa, V8 모두 zod, uuid, bcryptjs, jsonwebtoken, helmet으로 만든 차등 케이스 35개 중 34개에서 Node와 일치했습니다(jose는 어느 엔진에도 없는 WebCrypto가 필요). 다만 Node 내장 모듈 아홉 개의 shim이 있어야 했습니다.
    - QuickJS는 1.9 MB를 더하고 패키지 코드를 Node보다 4~19배 느리게 실행합니다(패키지가 많은 라우트에서 코어당 Node 요청 수의 0.11~0.49). V8은 코어당 Node 요청 수의 1.1~1.4배를 처리하지만(호출 하나로는 번들하지 않은 Node보다 최대 2.7배 느림: zod의 유효한 parse) 44 MB를 더합니다. Boa는 10.8 MB를 더하고 10~110배 느립니다.
    - 어느 엔진도 Node의 API를 가져오지 않습니다. 코퍼스 앱이 호출하는 npm 패키지 410개 중 120개는 Node의 I/O가 필요하고 5개는 네이티브 애드온이며, 순수하거나 shim으로 대신할 수 있는 패키지만 호출하는 앱은 41개 중 1개뿐입니다.
    - Node 자체를 파일 하나로 만든 것(Node single executable application)은 148 MB이고, 118 ms 만에 준비되며, 유휴 시 96 MiB이고, 무엇이든 실행합니다.

    권고: **JS 인터롭을 다음 마일스톤으로 삼지 말 것**. 그래도 원한다면 효과가 있는 가장 작은 마일스톤은 순수 패키지만 다루는 QuickJS이며, 그 밖의 import는 모두 위치가 표시된 `NU0010`입니다.
15. **그 라운드가 아닌 것: 패키지별 지원**(Swagger부터). `@nestjs/swagger`가 가장 많은 앱(41개 중 32개)을 막지만, 그것만 지원해서는 빌드되는 앱이 하나도 생기지 않습니다.

## M10: 실제 앱의 핵심 블로커 {#m10}

소유자는 0.3.0 라운드의 두 근거(인터롭은 바이너리에 넣은 엔진이 닿지 못하는 상한이라는 것)를 따져 보고 2026-12-15에 정했습니다. 먼저 모듈까지 읽히는 실제 앱 7개가 모두 필요로 하는 코어 기능, 그다음 공식 패키지를 하나씩, `@nestjs/swagger` 데코레이터부터. 완료해 0.4.0으로 배포했습니다.

16. **핵심 블로커.** 각각 자기 차등 테스트 앱이 있고 두 모드에서 실제 Nest와 비교합니다. 라우트 파라미터(`createParamDecorator()`, `ParseUUIDPipe`, 파싱 파이프 옵션; `params-custom`), 프로바이더와 컨트롤러의 `Logger` 필드(`logger-providers`, 그 줄은 `difftest/logs.mjs`), 일상 문법(`?.`, 구조 분해, 기본값, spread, 반복문, `switch`, `typeof`, `instanceof`; `syntax`), 모듈 스코프와 클래스 모양(모듈 `const`, enum, 함수, 생성자 본문, getter, static, 상속; `module-scope`), `try`/`catch`/`finally`와 `HttpException`이 아닌 오류(`exceptions`), Express 5의 응답을 재현하는 `@Req()`/`@Res()`(`req-res`). 범위 밖의 형태는 위치가 표시된 진단입니다([`NU0003`](./diagnostics#nu0003), [`NU0004`](./diagnostics#nu0004), [`NU0007`](./diagnostics#nu0007)).
17. **[`@nestjs/swagger`](./packages#nestjs-swagger) 데코레이터**, 메타데이터만, 버전 정책을 따라(`>=12.1.3 <13.0.0`; `swagger`). `SwaggerModule.setup()`은 여전히 [`NU0006`](./diagnostics#nu0006)입니다.
18. **실제 앱 코퍼스 재측정**(`544d7df`): 앱 7개의 진단이 1,992개에서 1,095개로 줄었고, 여전히 42개 중 0개가 빌드되며, 사라진 진단이 가리던 `NU0004` 344개가 드러났습니다([수치](./verification#m10-the-7-apps)). 차등 테스트는 앱 30개, 두 모드에서 1104/1104가 되었습니다.

## M11: 인증 {#m11}

소유자는 2026-12-15에 M10 측정을 보고 다음 실행을 정했습니다. 인증이 먼저이고, 그다음 잡은 오류 읽기와 swagger 과잉 거부입니다. 완료해 0.5.0으로 배포했습니다.

19. **[`@nestjs/jwt`](./packages#nestjs-jwt)**, HMAC 비밀 키(HS256, HS384, HS512): jsonwebtoken 9를 런타임에 이식해 Node의 jsonwebtoken과 비교했고 9.0.2도 확인했습니다. 주입받은 `ConfigService`에 `config.get()`을 부르는 팩토리로 `JwtModule.registerAsync()`를 쓸 수 있고, 애플리케이션의 팩토리도 이제 그렇게 할 수 있습니다(`jwt`).
20. **[`@nestjs/passport`](./packages#nestjs-passport)**: passport-jwt·passport-local 전략, `AuthGuard('name')`와 이를 상속하는 가드(`canActivate`, `handleRequest`), `req.user`(`passport`).
21. **잡은 오류, 정확하거나 거부**: `e.message`, `String(e)`, `logger.error('failed', e)`는 바이너리가 아는 경우 Node의 텍스트로 답하고, V8이 쓴 텍스트면 로그 한 줄과 함께 500으로 답합니다. V8의 스택 프레임 없이 출력되며, 문서화한 [차이](./compatibility#behavior-that-is-not-reproduced)입니다(`caught-errors`). 모듈까지 가는 코퍼스 앱 7개의 `catch` 절 186개 중 129개(69%)가 이제 잡은 오류를 지원하는 방식으로만 씁니다. 이전에는 56개(30%)였습니다(`37af86c`에서 TypeScript 정적 스캔). `any` 타입 값의 `payload.sub`는 속성을 읽거나, V8이 문자열의 메서드를 줄 경우에는 거부합니다.
22. **`@nestjs/swagger` 인자의 과잉 거부**: 축약 속성, spread, 배열 요소, 문자열과 숫자의 `+`, 배열 리터럴 상수의 spread.
23. **실제 앱 코퍼스 재측정**(`db01ad0`): 앱 7개의 진단이 1,095개에서 1,042개로, 나머지 34개의 `NU0010`이 302개에서 39개로 줄었고, 여전히 42개 중 0개가 빌드됩니다([수치](./verification#m11-the-7-apps)). 차등 테스트는 앱 33개, 두 모드에서 1379/1379가 되었습니다. JSON Web Token은 마스킹하지 않고 검증해서 비교합니다([방법](./verification#json-web-tokens)).

## M12: JavaScript 표준 라이브러리 {#m12}

소유자는 2026-12-15에 다음 다섯 실행을 순서대로 정했습니다. 각각 검증을 마치면 따로 배포합니다. JavaScript 표준 라이브러리, Prisma와 TypeORM, `main.ts`의 코어 부트스트랩 호출, e-invoice-eu 끝까지, `@nestjs/schedule`과 `@nestjs/throttler`입니다. M12는 완료해 0.6.0으로 배포했습니다.

24. **표준 라이브러리 호출 레지스트리 하나.** 이름이 아니라 TypeScript가 호출 대상에 주는 선언으로 찾고, 모두가 IR 노드 하나(IR 22)와 LIR op 하나(LIR 16)를 쓰며, 의미는 두 백엔드가 링크하는 런타임에 있습니다([동작 방식](./how-it-works)).
25. **문자열, 숫자, `Math`**(`stdlib-strings`): 로캘 데이터나 정규식이 필요 없는 문자열 메서드, 자릿수까지 같은 `toFixed`/`toPrecision`/`toString(radix)`, `Math.round`와 그 이웃, `Number.*`, URI 함수.
26. **`Date`**(`stdlib-date`): UTC에서 정확하고, V8의 ISO 파서를 이식했습니다. 로컬 시간은 시간대가 UTC일 때만이고, 그 밖에는 로그를 남기는 500입니다([이유](./compatibility#behavior-that-is-not-reproduced)).
27. **`Map`, `Set`과 순회**(`stdlib-collections`): 컬렉션이 바뀌는 동안에도 V8처럼 살아 있는 순회.
28. **배열, `Object`, `JSON`**(`stdlib-arrays`): 콜백을 받는 배열 메서드, V8 TimSort의 이식, `Object.*`, replacer와 들여쓰기를 받는 `JSON.stringify`.
29. **Node의 내장 기능**(`stdlib-node`): `createHash`/`createHmac`, `randomBytes`, `Buffer`, `node:path`, `URL`, `URLSearchParams`, `Promise.allSettled`/`race`.
30. **실제 앱 코퍼스 재측정**(`74bf5e1`): 앱 7개의 진단이 1,042개에서 905개로 줄었습니다. 추정 266곳에 대해 265곳이 풀렸고, 거기서 멈추던 본문은 이제 Prisma, TypeORM, 정규식에 닿습니다. 여전히 42개 중 0개가 빌드됩니다([수치](./verification#m12-the-7-apps)). 차등 테스트는 앱 38개, 두 모드에서 3900/3900이 되었습니다.

범위의 여섯 번째 부분인 정규식은 만들지 않았고, 정확한 거부로 남습니다. [지원하는 것과 거부하는 것](./compatibility#standard-library).

## M13: Postgres와 TypeORM {#m13}

소유자가 정한 다섯 실행 중 두 번째, 가능한 한 넓은 Prisma와 TypeORM입니다. TypeORM 쪽은 완료해 0.7.0으로 배포했고, Prisma는 소유자의 결정을 기다렸다가 [M14](#m14)에서 이어졌습니다.

31. **node-pg 8처럼 동작하는 런타임 안의 Postgres 클라이언트**: 프로토콜 선택(매개변수가 없으면 simple query, 있으면 `Parse`/`Bind`/`Describe`/`Execute`/`Sync`), SCRAM-SHA-256과 MD5, pg-pool의 재사용과 유휴 시간 제한, pg-types의 파서(`int8`은 문자열, 날짜, JSON, 배열). 서버와 같은 tokio 런타임 하나 위에서 돌기 때문에, 데이터베이스를 기다리는 요청이 있는 동안 다른 요청이 실행됩니다([동작 방식](./how-it-works)).
32. **postgres 드라이버의 `TypeOrmModule`**(`orm-typeorm-basic`, `orm-typeorm-root`): `forRoot()`/`forRootAsync()`, 타입이나 `@InjectDataSource()`로 주입하는 `DataSource`, `dataSource.query()`, TypeORM의 시작 문장과 종료 시 닫는 풀.
33. **엔티티와 조회**(`orm-typeorm-read`): 빌드 시점에 읽는 엔티티 클래스, `forFeature()`, `@InjectRepository()`, `select`, `where`와 그 연산자, `order`, `skip`, `take`를 받는 `find*`/`count*`/`exists*`.
34. **쓰기와 마이그레이션**(`orm-typeorm-write`, `orm-typeorm-migrate`): `create`, `merge`, `save`(TypeORM의 로드, 변경 감지, 트랜잭션 포함), `insert`, `update`, `delete`. 마이그레이션 클래스와 `join(__dirname, '<glob>')`을 쓰는 `migrationsRun`.
35. **쿼리 빌더**(`orm-typeorm-qb`): select, where 문자열과 매개변수, 관계 조인, 정렬, 페이지 나누기(조인이 있을 때 TypeORM의 두 쿼리 방식), 개수, raw 결과, 빌더의 insert·update·delete.
36. **typeorm 0.3.x와 1.x.** 코퍼스가 둘 다 설치합니다(0.3.31과 1.1.3). 슬라이스마다 두 버전의 Node oracle을 비교했고, 둘이 다른 곳에서 바이너리는 설치된 메이저를 따릅니다(다섯 가지 형태, [알려진 차이](./compatibility#typeorm)에 정리). pg의 하한은 scrape-dojo가 설치하는 8.21.0입니다.
37. **차등 테스트가 데이터베이스도 비교합니다**: 앱마다 시드한 PostgreSQL 18.7을 각 쪽이 새로 복사해 받고, 응답뿐 아니라 각 쪽이 보낸 모든 문장과 끝난 뒤의 테이블 내용을 비교합니다([방법](./verification#a-database)). 차등 테스트는 앱 44개, 두 모드에서 4078/4078이 되었습니다.
38. **실제 앱 코퍼스 재측정**(`4119e9d`): 앱 7개의 진단이 905개에서 836개로 줄었습니다. 범위 보고서가 찾은 TypeORM 위치 120곳이 모두 사라졌고(113곳이 풀리고 7곳은 같은 줄에서 정확한 메시지로 다시 보고됨), 51곳이 새로 드러났으며 그중 46곳은 정확한 TypeORM 거부입니다. 여전히 42개 중 0개가 빌드됩니다([수치](./verification#m13-the-7-apps)).

## M14: Prisma 7 {#m14}

소유자가 정한 두 번째 실행의 나머지 절반입니다. 2026-12-16에 소유자는 Prisma를 실행할 방법을 정했습니다. 생성된 클라이언트가 WebAssembly로 싣는 Prisma 자체의 쿼리 컴파일러 Rust crate를 클라이언트의 엔진 해시 그대로 엔진에 링크하고, 높아지는 Rust 버전과 커지는 엔진을 받아들이며, 엔진에서 그것을 빼는 cargo feature는 두지 않습니다. 완료해 0.8.0으로 배포했습니다.

39. **Prisma의 `query-compiler` crate**: 7.10.1 클라이언트의 엔진인 `d1b3f37`, Postgres만. nest-ultrafast를 빌드하는 Rust 버전이 1.88에서 그것을 빌드하는 가장 낮은 버전인 **1.89**로 올라갔고(측정: 1.88은 `uuid` 1.29.3에서 실패), 엔진은 4,771,552바이트에서 12,093,904바이트(`9bd2716`에서 측정)가 되었습니다([동작 방식](./how-it-works)).
40. **클라이언트의 TypeScript 포팅**: 쿼리 직렬화와 매개변수화(없으면 SQL이 달라짐), 계획 인터프리터, adapter-pg의 변환과 오류, 데이터 매퍼, 값 생성기. 그래서 `@prisma/client`, `prisma`, `@prisma/adapter-pg`는 정확히 7.10.1이어야 하고, 다른 엔진으로 도는 Prisma 6.x와 5.x는 버전으로 거부합니다.
41. **클라이언트와 모델 조회**(`orm-prisma-read`): `super({ adapter: new PrismaPg(...) })`로 `PrismaClient`를 상속하는 클래스, `$connect`/`$disconnect`, 필터와 `select`, `orderBy`, 페이지 나누기를 받는 `findUnique`, `findFirst`, `findMany`, `count`.
42. **관계와 나머지 조회**(`orm-prisma-relations`): `include`, 중첩 `select`, `omit`, 관계 필터, `_count`, `aggregate`, `groupBy`, `cursor`, `distinct`, Decimal과 Bytes. 한 단계의 자식 쿼리는 Node처럼 한꺼번에 시작합니다.
43. **쓰기, 오류, raw SQL**(`orm-prisma-write`): 중첩 쓰기와 클라이언트의 내부 트랜잭션을 포함한 `create`, `update`, `upsert`, `delete`와 그 `Many` 형태, `now()`, `uuid()`, `cuid()`, `PrismaClientKnownRequestError`, `$queryRaw`/`$executeRaw`와 `Prisma.sql`.
44. **인터랙티브 트랜잭션**(`orm-prisma-tx`): 격리 수준, `maxWait`, `timeout`을 받는 `$transaction(async (tx) => ..., options)`. 이 콜백이 **패키지 코드에 넘기는 첫 함수 값**입니다(IR 23 / LIR 17). 나중에 메서드 변수의 복사본 위에서 실행되므로, 메서드가 다시 대입하지 않는 변수만 읽을 수 있습니다.
45. **Prisma 없는 네이티브 빌드는 그대로 빠릅니다**: 런타임의 `prisma` cargo feature는 엔진에서는 항상 켜지고, `--native` 빌드에서는 Prisma를 호출하는 앱에만 켜집니다(콜드 `hello-world` 빌드 18초, feature를 켜면 65초).
46. **차등 테스트는 앱 48개로 늘었고** 두 모드에서 4259/4259입니다. **실제 앱 코퍼스 재측정**(`57473f4`): 앱 7개의 진단이 836개에서 762개로, canvhq는 149개에서 82개로 줄었습니다(추정 67곳 대비 Prisma 위치 84곳이 풀리고 21곳이 새로 드러남). 여전히 42개 중 0개가 빌드됩니다([수치](./verification#m14-the-7-apps)).

## M15: 애플리케이션 코드로서의 부트스트랩 {#m15}

소유자가 정한 다섯 실행 중 세 번째, 측정한 41개 중 21개 앱을 멈추게 했던 `main.ts`의 코어 부트스트랩 호출입니다. 완료해 0.9.0으로 배포했습니다.

47. **코퍼스 캐시를 저장소 밖으로 옮겼습니다.** `~/.cache/nest-ultrafast/corpus-real`(`NEST_ULTRAFAST_REAL_CACHE`나 `run.mjs --cache`로 옮길 수 있음)이며, 타입이나 앱이 import하는 패키지를 담은 `node_modules` 아래의 캐시를 거부하는 가드가 붙었습니다. 버전 검사는 이제 Node가 불러오듯 패키지의 실제 경로에서 의존성을 읽습니다(pnpm 구조). 저장소 안 캐시가 일으키던 `NU0000` 4개는 사라졌습니다.
48. **부트스트랩은 애플리케이션 코드입니다**(`bootstrap-code`). 진입 파일의 문장은 async 함수 하나가 되고, `bootstrap()`과 그것이 부르는 함수는 평범한 함수이며, `NestFactory.create()`가 돌려주는 애플리케이션은 헬퍼가 받고 돌려주는 **값**입니다. `NestFactory.create()`와 `app`의 메서드는 코드가 부르는 그 자리에서 실행됩니다. 라우트를 정하는 것(`useGlobal*()`, `setGlobalPrefix()`, `enableShutdownHooks()`)은 바이너리를 빌드할 때 고정되고, 바이너리는 `listen()`에서 그런 호출이 소스 순서대로 정확히 한 번씩 실행됐는지 확인하며 아니면 그 호출을 짚어 시작을 거부합니다([동작 방식](./how-it-works)). IR 24 / LIR 18.
49. **Express 계층**(`express-settings`, `express-defaults`): `trust proxy`(proxy-addr 포팅), `x-powered-by`, `etag`, `query parser`, `@Ip()`와 `req.ip`/`ips`/`protocol`/`secure`/`hostname`, `bodyParser: false`, `rawBody: true`, `useBodyParser()`와 express·body-parser의 바디 파서 및 그 옵션, `useStaticAssets()`.
50. **애플리케이션 자체의 LoggerService**(`bootstrap-app-logger`, `-routes`): `app.useLogger(app.get(AppLogger))`나 `app.resolve()`, Nest가 그 순서를 정해 두는 곳에서 Nest 자체의 시작 줄까지. `logger` 옵션의 로거 객체와 모듈이 여럿인 `bufferLogs`는 거부합니다. 그때 Nest의 `InstanceLoader` 줄은 인젝터가 각 모듈을 끝내는 순서로 나오기 때문입니다.
51. **애플리케이션 미들웨어**(`middleware`): Express의 `req`, `res`, `next`를 받는 애플리케이션 함수의 `app.use([path, ]fn)`, [helmet](./packages#helmet) 8(애플리케이션을 빌드할 때 실행하고 요청마다 재생), [cookie-parser](./packages#cookie-parser) 1.4(포팅, 생성한 헤더 4,000개로 Node와 비교).
52. **차등 테스트는 앱 54개로 늘었고** 두 모드에서 4383/4383이며, 시작 시나리오 68/68, 로거 실행 10/10입니다. **실제 앱 코퍼스 재측정**(`920252b`): 이제 41개 중 21개 앱이 모듈까지 읽히고(전에는 7개), 부트스트랩의 진단은 322개에서 296개로 줄었습니다. 여전히 42개 중 0개가 빌드됩니다([수치](./verification#m15-the-bootstrap)).

## M16: e-invoice-eu의 Nest 계층 {#m16}

소유자가 정한 다섯 실행 중 네 번째입니다. 범위 보고서는 가장 가까운 실제 앱인 e-invoice-eu(진단 32개, 외부 서비스 없음)를 먼저 실제 Node에서 실행했습니다. 그 라우트는 워크스페이스 라이브러리 `@e-invoice-eu/core`와 약 110k줄의 npm JavaScript(xlsx, pdf-lib, xmlbuilder2, 실행 중에 코드를 생성하는 ajv, js-yaml, jsonpath-plus) 위의 얇은 Nest 코드입니다. 그래서 M16은 Nest 계층을 만들고 라이브러리는 위치가 표시된 거부로 남깁니다. 완료해 0.10.0으로 배포했습니다.

53. **Nest 12.5.0과 `@nestjs/swagger` 12.1.2를 하한으로**, e-invoice-eu가 설치하는 릴리스입니다. 범위 안의 나중 릴리스가 서브셋의 동작을 바꿨다면 새 쪽을 재현하고, 그보다 오래된 릴리스가 설치돼 있으면 다르게 응답하는 형태마다 두 버전을 짚어 거부합니다(core 12.6.1 전의 `/`로 끝나는 전역 접두사 `exclude` 항목, swagger 12.1.3 전에 throw하는 `getSchemaPath()`/`refs()` 인자). multer의 차이는 설치된 릴리스를 따릅니다. 매일 도는 **`floor` drift 작업**이 그 릴리스에서 차등 테스트 전체를 두 모드로 실행합니다(`0c6aa64`에서 모드마다 앱 53개 4,327/4,327, `bootstrap`은 끝 슬래시 때문에 거부)([패키지](./packages#version-policy)).
54. **Nest의 ExceptionsZone**(`zone-*`): `NestFactory.create()`에서 throw하는 생성자나 팩토리, 또는 throw하는 애플리케이션의 동기 메서드(`app.set()`, `useBodyParser()`, ...)는 Nest처럼 시작을 끝냅니다. 상태 1, 버퍼에 쌓인 로그 줄 출력, `create()`를 감싼 `catch`도 `.catch()` 핸들러도 실행하지 않음. `abortOnError: false`에서는 애플리케이션의 `catch`가 오류를 받습니다. 파일을 불러오는 중의 throw는 1로 종료합니다.
55. **Swagger 설정**(`swagger-setup`, `sample-11-swagger`): 애플리케이션을 빌드할 때 알 수 있는 인자의 `DocumentBuilder`, `createDocument()`, `SwaggerModule.setup()`, 그리고 tsc 빌더의 컴파일러 플러그인. 빌드는 애플리케이션의 모듈을 Node에서(`NestFactory.create(AppModule, { preview: true })`) 두 번 실행하고, 두 실행에서 문서가 다르면 거부합니다. 바이너리는 문서, 그 JSON과 YAML, Swagger UI, swagger-ui-dist의 파일을 zstd 프레임 하나에서 바이트 단위로 그대로 제공합니다(엔진 바이너리는 약 1.8 MB, `--native`는 2.1 MB 늘어남)([동작 원리](./how-it-works#swagger-setup)).
56. **파일 업로드**(`multer`, `sample-29-file-upload`): multer 2.5.0, busboy 1.6.0, append-field 포팅 위의 인터셉터, `@UploadedFile(s)`, `MulterModule`, `ParseFilePipe`. 본문 3,607개와 여섯 릴리스에서의 요청 2,400개로 Node와 비교했습니다([패키지](./packages#multer)).
57. **e-invoice-eu 자체의 형태**(`einvoice-nest`, `sample-19-auth-jwt`): 구조 분해하거나 애플리케이션 메서드에 넘기는 요청, `response.statusCode`, `array[i] = value`, `providers: [Logger]`, `ConfigService`를 상속하는 클래스, 여러 `ConfigModule.forRoot()`, `res.send(buffer)`. 라이브러리 코드는 진단에서 그 이름을 짚습니다. IR 29 / LIR 23.
58. **차등 테스트는 앱 65개로 늘었고** 두 모드에서 4677/4677이며, 시작 시나리오 93/93, 로거 실행 11/11입니다(`3c448bd` 기준). 공식 샘플 `11-swagger`와 `19-auth-jwt`가 이제 `check`를 통과합니다(39개 중 10개). **실제 앱 코퍼스 재측정**(`a68bfa5`): 40개 앱의 진단이 11,300개에서 11,205개로 줄었고, 여전히 21개가 모듈까지 읽히며, e-invoice-eu는 32개에서 12개가 됐고 모두 그 라이브러리의 위치가 표시된 거부입니다. 여전히 42개 중 0개가 빌드됩니다([수치](./verification#m16-e-invoice-eu)).

**라이브러리 문제.** 읽기 전용 스파이크가 `@e-invoice-eu/core`를 애플리케이션 코드로 컴파일해 봤습니다(`53df612`). 프론트엔드를 두 군데 조금 고치면 컴파일되지만, 그 위에서 실행되는 라우트는 없고 시작조차 못 합니다. 시작할 때 ajv 검증기를 만들기 때문입니다(ajv 2,434줄과 `new Function`으로 생성한 검증기 9개). 소스에 매핑하면 e-invoice-eu는 진단 32개에서 52개가 되고, 새로 생긴 28개 중 25개가 언어 공백 하나(`new`로 만든 클래스의 메서드)입니다. 라이브러리의 모든 함수를 컴파일하면 거기서 268개가 나옵니다(언어 197개, 하한으로 npm 호출 48개). npm JavaScript 자체를 컴파일하는 것도 안 됩니다. Node가 실행한 함수 1,554개 중 194개(12%)만 깨끗이 컴파일됩니다. 다른 곳에서의 이득도 작습니다(xlsx, pdf-lib, jsonpath-plus를 import하는 다른 코퍼스 앱은 없고, ajv는 3개, js-yaml은 6개). 그래서 지금은 e-invoice-eu를 위한 패키지 포팅을 하지 않습니다. 라이브러리가 쓰는 언어 기능(`new`로 만든 클래스의 메서드: 앱 9개에 진단 674개, 계산된 키: 17개에 386개, RegExp: 15개에 140개, 클래스 값: 19개에 90개)은 코퍼스 수치대로 코어 백로그에 들어가고, 그것들이 들어오면 라이브러리를 다시 측정합니다(스파이크 추정: 시작과 라우트 7개까지 마일스톤 2~3개).

## M16b: 파일의 바이트를 읽는 `FileTypeValidator` {#m16b}

공식 샘플 `29-file-upload`의 마지막 블로커이며, 소유자가 정한 순서에서 M17 전의 일입니다. 완료해 0.11.0으로 배포했습니다.

59. **file-type 22.3.0의 `fileTypeFromBuffer()`를 런타임에 Rust로 포팅**(약 2,700줄): file-type의 순서와 특이 동작을 그대로 둔 감지기(0으로 채운 4,100바이트 샘플, BOM이나 ID3 태그 뒤의 재시작, TIFF·PNG·EBML·ASF 순회, 32,769바이트 위치의 ISO 9660), 상수 mime인 gzip, 그리고 `miniz_oxide` 압축 해제기 위의 @tokenizer/inflate 0.6.1 ZIP 리더. 입력 92,543개로 Node의 file-type과, 압축 해제기는 deflate 스트림 150,000개로 비교했고 Node 26과 22에서 차이가 없습니다([동작 방식](./how-it-works#file-types-from-the-bytes)).
60. **`skipMagicNumbersValidation`이 없는 `FileTypeValidator`**(`multer`, `sample-29-file-upload`): 감지한 타입, `fallbackToMimetype`, `overrideMimeType`(핸들러가 감지한 타입을 봄), `errorMessage`와 Nest의 메시지, 그리고 좁은 형태의 정규식 `fileType`(플래그 없는 리터럴로, 글자, 숫자, `-`, `_`, 공백, `.`, `\/`, `\.`, 대안, 그리고 그 양 끝의 `^`나 `$`). file-type은 지원하는 모든 `@nestjs/common`이 고정하는 버전인 정확히 22.3.0만 받아들입니다([패키지](./packages#version-policy)). IR 30 / LIR 24.
61. **`29-file-upload`가 코드 변경 없이 `check`를 통과합니다**: `7394b20`에서 샘플 39개 중 11개이며, 포트 말고는 샘플 소스 그대로인 그 사본이 일치합니다(20/20). 차등 테스트는 두 모드에서 앱 65개 4708/4708 케이스입니다(`6102550` 기준). 엔진은 66,736바이트 늘었습니다. 측정한 실제 앱 중 `FileTypeValidator`를 쓰는 앱이 없어 실제 앱 코퍼스는 다시 측정하지 않았습니다.

## M17: `@nestjs/schedule`과 `@nestjs/throttler` {#m17}

소유자가 정한 다섯 실행의 마지막입니다. 가장 많은 실제 앱을 막던 두 패키지(41개 중 24개와 18개)이고, 공식 샘플 `27-scheduling`의 유일한 블로커였습니다. 소유자는 2026-12-21에 정했습니다. 시간대 데이터베이스를 바이너리에 넣고(Rust 버전은 1.89 유지), 하한은 schedule 12.0.0과 throttler 6.6.0, 실행 중에 만드는 작업은 M17b로 미루고 Redis 저장소는 거부하며, 라우트가 없는 샘플 27은 두 프로그램이 쓰는 줄의 비교로 셉니다. 완료했고 0.12.0으로 배포했습니다.

62. **cron 4.4.0과 luxon의 시간대 계산 포팅**(런타임의 cargo 기능 `schedule` 뒤에 있으며, `--native`는 작업을 예약하는 앱에서만 켬): 메시지까지 같은 cron의 파서, 그리고 luxon의 DST 규칙을 따르는 다음 실행 시각. 오라클 Node의 ICU와 같은 IANA 데이터베이스(2026e. jiff-tzdb로 넣었고 머신의 zoneinfo는 쓰지 않음) 위에서 동작합니다. Node 26과 22에서 생성한 케이스 158,060개와, 넣은 모든 시간대의 1970~2100년 각 전환 시점 오프셋으로 Node의 cron, luxon과 비교했습니다([동작 방식](./how-it-works#scheduled-jobs-and-time-zones)). 엔진은 569,072바이트 늘었습니다(`8edcd0e`에서 13,558,512).
63. **[`@nestjs/schedule`](./packages#nestjs-schedule)**(`schedule`, `schedule-jobs`, `schedule-shutdown`, `sample-27-scheduling`): 상수 인자를 쓰는 `@Cron()`, `@Interval()`, `@Timeout()`을 Nest의 순서대로 등록, 마운트, 정지하고, `waitForCompletion`, Nest처럼 로그로 남기는 작업 오류, 선언한 작업에 대한 `SchedulerRegistry`. 런타임에 콜백 타이머가 생겼고, 타이머 스레드는 이제 OS 타이머에서 기다립니다(조건 변수는 macOS에서 약 60 ms 늦었습니다).
64. **[`@nestjs/throttler`](./packages#nestjs-throttler)**(`throttler`, `throttler-named`, `throttler-guard`): `forRoot()`/`forRootAsync()`, 이름 붙은 throttler, 전역·라우트별·상속해 재정의한 `ThrottlerGuard`, `@Throttle()`/`@SkipThrottle()`, 헤더를 갖춘 429, 메모리 저장소. 설치된 릴리스의 tracker와 차단 순서.
65. **버전 플래그를 갖춘 하한**: schedule은 12.0.0부터, throttler는 6.6.0부터. 수정 전에 다르게 응답하는 형태는 두 버전을 지목하며 거부하고, drift의 `floor` 작업이 둘 다 고정합니다([패키지](./packages#version-policy)). LIR 25. IR은 여전히 30입니다.
66. **`difftest/schedule.mjs`**: 실제 Nest와 바이너리를 같은 벽시계 순간에 시작해 작업이 쓰는 줄을 비교하며, 두 모드에서 시나리오 3/3입니다. 라우트가 없는 `27-scheduling`은 이 방법으로 일치하므로 `8edcd0e`에서 **샘플 39개 중 12개가 `check`를 통과**합니다. 차등 테스트는 두 모드에서 앱 69개 4806/4806 케이스(`8edcd0e` 기준), `cargo test --workspace`는 테스트 496개입니다.
67. **실제 앱 코퍼스 재측정**(`8edcd0e`): 앱 42개의 진단이 11,405개에서 11,285개로 줄었습니다. schedule과 throttler 위치 155곳 중 138곳이 해소됐고(범위 보고서 추정은 약 140), 12곳은 같은 줄에서 정확한 메시지로 다시 보고되며, 새로 생긴 26곳은 정확한 거부입니다(환경에서 읽는 `@Throttle()` 값, `@InjectThrottlerStorage()`, 변수에서 온 시간대, `cron` 가져오기). 모듈까지 가는 앱은 여전히 21개이고 42개 중 0개가 빌드됩니다([수치](./verification#m17-schedule-and-throttler)).

## M18: 12.0.0부터의 Nest core {#m18}

소유자는 2026-12-18에 테스트한 릴리스 위의 마이너뿐 아니라 그 아래의 12.x 메이저 전체를, 범위를 넓히는 대신 M16의 규칙으로 다뤄 달라고 했습니다. 이 요청은 M17b보다 먼저 들어와 있었으므로 M18이 M17b보다 먼저 실행됐습니다(공개된 순서는 M17b 뒤에 두고 있었습니다). 2026-12-21 밤에 무인으로 실행했습니다. 소유자를 대신해 정한 기본값: 12.5.0 아래의 파일 업로드는 계속 거부, floor 작업은 12.0.1(12.0.0의 JavaScript)을 고정, 병적인 본문만 닿는 차이는 알려진 차이, 와이어링 오류는 최신 문구 유지. 완료했고 0.13.0으로 배포했습니다.

68. **모든 릴리스를 diff하고 probe.** 12.5.0 전의 17개 릴리스(12.0.0~12.4.2)에 걸친 `@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express`의 `dist`를 비교하고, 서브셋 애플리케이션이 닿을 수 있는 변경마다 그 수정의 양쪽에서 실제 Nest로 확인했으며, 저장소의 차등 테스트를 12.0.0의 JavaScript에서 실행했습니다. 서브셋이 닿을 수 없는 것(버저닝, 미들웨어 consumer, 스코프, `StreamableFile`, JSON 로거 등)은 이유와 함께 적었습니다([표](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix)).
69. **스위치 레코드 하나**(IR 31 / LIR 26): 빌드가 Nest가 로드하는 릴리스로부터 각 수정이 설치돼 있는지 계산하고, 런타임은 그 릴리스처럼 응답합니다. 런타임은 버전을 읽지 않습니다. 스위치마다 자기 패키지를 지목하므로 섞인 설치(common 12.0과 core 12.5)도 정확히 기술됩니다([방법과 이유](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#version-policy)).
70. **설치된 릴리스대로 재현**: 앞에 슬래시 없는 접두사 아래와 제외 경로에서의 Nest 404, 예외 본문의 `errorCode`, `ParseUUIDPipe`의 패턴, `Logger`(`fatal`, `NEST_LOG_LEVEL`, `Logger`가 유지하는 레벨, `error()`가 스택을 읽는 방식), `ValidationPipe`의 falsy `constructor` 키와 배열 본문, Express 5.2.1의 `redirect()`와 `send()`(content-type 1.0.5 포팅), Nest의 응답 전에 설정된 `Content-Type` 검사, 프로퍼티 주입이 있는 라이프사이클 훅 순서, 버퍼 로그 줄을 비우는 시점([기능](./features#floors)).
71. **두 릴리스를 지목하며 거부**: `@nestjs/platform-express`와 `@nestjs/common` 12.5.0 아래의 파일 업로드, common 12.1.2 아래의 `ParseUUIDPipe` `version` 1, 2, 6, 8과 `'all'`, 애플리케이션이 레벨을 설정할 때 12.1.1 아래에서 바이너리가 구별할 수 없는 `Logger`들.
72. **최신 릴리스에도 적용되는 세 가지 수정**: Nest의 응답 전에 설정된 `text/json` `Content-Type`은 이제 Nest의 경고를 받고, JSON 계열(`application/problem+json`)은 바뀌지 않고 유지되며, 미들웨어가 헤더를 설정한 뒤의 Express 404는 `Content-Type`을 하나만 보냅니다.
73. **새 하한의 drift `floor` 작업**: `@nestjs/core` 12.0.1, `@nestjs/common` 12.0.0, `@nestjs/platform-express` 12.0.1, express 5.2.1에서 두 모드로. 그 하한에서 거부되는 앱 외에 `params-uuid`(common 12.1.2 아래)와 `caught-errors`(12.2.0 아래)를 이름을 밝혀 뺍니다([검증](./verification#the-drift-workflow)).
74. **차등 테스트는 앱 70개**, 두 모드에서 4847/4847, 시작 시나리오 93/93, 로거 실행 11/11, 스케줄러 시나리오 3/3(`5a21bc4` 기준). `cargo test --workspace`는 테스트 524개. 엔진은 67,600바이트 커졌습니다(`40bf871`에서 13,626,096, 0.12.0은 13,558,496).
75. **실제 앱 코퍼스 재측정**(`3f9733b`): 앱 42개의 진단이 11,285개에서 11,282개로. shipkeep(12.3.1), canvhq(12.4.0), currencyinfo(12.0.1), report-daily(12.3.2)의 `@nestjs/core` 버전 거부 네 개가 사라졌고, report-daily는 이제 Fastify 어댑터에서, currencyinfo는 lockfile의 body-parser 2.3.0에서 멈춥니다. 모듈까지 가는 앱은 여전히 21개이고 42개 중 0개가 빌드됩니다. 샘플은 모두 12.6.2를 설치하므로 39개 중 여전히 12개가 `check`를 통과합니다([수치](./verification#m18-nest-core-from-12-0-0)).

## M17b: 실행 중에 만드는 작업과 Node의 타이머 {#m17b}

M17은 애플리케이션이 실행 중에 만드는 작업을 M17b로 남겼습니다. 그 범위 보고서(2026-12-22, `3429cbb` 기준)는 이름 붙은 API만으로는 거의 아무것도 움직이지 않는다고 측정했습니다. 실제 앱 3개의 보이는 진단 4개(앱 8개의 정적 위치 50곳이지만 대부분 앱 자체의 TypeScript 오류나 Fastify 어댑터 뒤에 있음)이고, 샘플 39개 중에는 하나도 없습니다. 이에 필요한 장치, 즉 호출이 끝난 뒤에도 남는 함수와 그것을 실행하는 타이머는 Node의 타이머 전역(앱 11개의 보이는 위치 98곳)과 결과를 기다리지 않는 promise(218곳)에도 닿습니다. 소유자는 2026-12-22에 정했습니다. 실행 중에 만드는 작업과 타이머 전역을 함께, 결과를 기다리지 않는 promise는 나중에 M17c로, cron은 정확히 4.4.0, 4.4.1, 4.4.2, 타이머 콜백 밖으로 나온 오류는 Node처럼 상태 1로 프로세스를 끝내고, M17b 다음에 engine-js 스파이크. 완료했고 0.14.0으로 배포했습니다.

76. **호출이 끝난 뒤에도 남는 함수**, 새 연산 없이(IR 32 / LIR 27): 타이머나 cron에 넘긴 화살표 함수는 나중에, 읽는 변수의 복사본 위에서 실행됩니다. M14가 Prisma의 트랜잭션에 만든 규칙입니다. 자기 선언이 값을 갖기 전에 읽는 변수는 거부합니다. V8은 함수가 실행될 때 그 변수를 읽는데, 복사본에는 아무것도 없을 것이기 때문입니다([방법과 이유](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#functions-that-outlive-their-call-m17b)).
77. **[Node의 타이머](./features#timers)**(`timers`): 화살표 함수를 받는 `setTimeout()`/`setInterval()`, `clearTimeout()`/`clearInterval()`, Node 26이 유지하는 대로의 `ref()`, `unref()`, `hasRef()`, `refresh()`, `close()`가 있는 `Timeout`, Node 26의 지연 시간 규칙과 경고, 그리고 콜백의 오류가 밖으로 나오면 그 마이크로태스크 뒤에 상태 1. `@types/node` 20부터 26까지에서.
78. **[실행 중에 만드는 작업](./packages#cron)**(`schedule-dynamic`, `schedule-cron-442`): 애플리케이션 자신의 `cron`, `new CronJob()`, `CronJob.from()`, `new CronTime()`, `SchedulerRegistry.addCronJob()`, `addInterval()`, `addTimeout()`, `getInterval()`, `getTimeout()`, cron이 돌려주는 luxon `DateTime`(메서드 여섯 개), cron의 `[Cron] error in callback` 줄, 중복 이름에 대한 Nest의 500, 종료할 때 항목 정지.
79. **cron 4.4.0, 4.4.1, 4.4.2**, DST 변경 앞뒤에서 각자 답하는 대로(생성한 케이스 350,400개 중 128개와 32개가 다름): 빌드가 각 작업의 cron 복사본에서 읽는 스위치 두 개. 그래서 데코레이터 작업도 bookorbit의 4.4.2 같은 override를 따릅니다. Node 26과 22에서 세 복사본과 비교했습니다(복사본마다 격자 케이스 175,200개, DST 케이스, 생성자의 오류, 프로세스 시간대 네 개에서 `DateTime` 약 2,000개)([패키지](./packages#version-policy)).
80. **M17이 남긴 것**: 작업을 마운트할 때 환경 변수에서 읽는 `@Cron()`의 표현식과 `timeZone`(`process.env.NAME ?? 'text'`, 또는 `||`로), `@nestjs/config`와 함께 쓰면 거부. 문장으로 홀로 두어 await하지 않는 `job.stop()`과 `job.fireOnTick()`(cron의 promise는 절대 거부되지 않음).
81. **차등 테스트는 앱 73개**, 두 모드에서 4879/4879, 스케줄러 시나리오 9/9(cron 자신의 줄, `SIGTERM` 때의 레지스트리, 타이머가 무너지는 경우 네 개 포함), 시작 시나리오 93/93, 로거 실행 11/11(`20e0c32` 기준). `cargo test --workspace`는 테스트 544개(`ffb3f35` 기준). 엔진은 84,640바이트 커졌습니다(`8d365b7`에서 13,710,736, 0.13.0의 코드인 `40bf871`은 13,626,096). 범위 보고서가 추정한 100 KB 미만 안에 듭니다. Rust 버전은 1.89 그대로입니다.
82. **실제 앱 코퍼스를 다시 측정**(`ffb3f35`): 앱 42개의 진단이 11,282개에서 11,237개가 됐고, 바뀐 앱은 11개입니다(siftgate 2,135에서 2,122, uhq-panel-os 545에서 534, scrape-dojo 217에서 209). 범위 보고서가 센 타이머 전역 위치는 모두 사라지거나 정확히 거부되며, 그 뒤에서 드러난 것은 대부분 결과를 기다리지 않는 promise입니다. 모듈까지 가는 앱은 여전히 21개, 42개 중 0개가 빌드되고, 샘플 39개 중 12개가 `check`를 통과합니다. 범위 보고서가 말한 대로 M17b는 어느 기준도 움직이지 않습니다. M17c와 server-sent events가 그 위에 설 장치입니다([수치](./verification#m17b-run-time-jobs-and-timers)).

## 로드 시점 코드 {#load-time-code}

마일스톤 번호는 없습니다. 파일이 로드되거나 클래스가 정의될 때 Node가 실행하지만 바이너리는 실행하지 않던 코드를 건너뛰지 않고 거부하라는, engine-js 스파이크 전의 소유자 결정입니다(dotenv는 2026-12-22, 최상위 코드는 2026-12-23). 완료했고 0.15.0으로 배포했습니다.

83. **`ConfigModule.forRoot()` 밖의 dotenv를 거부합니다.** 스파이크 전에 하라는 소유자의 결정(2026-12-22)입니다. Node가 로드하는 어느 파일에서든 `import 'dotenv/config'`, dotenv의 로더, dotenv-expand, dotenv-flow, @dotenvx/dotenvx의 로더는 위치가 표시된 [`NU0006`](./diagnostics#nu0006)이며, M17b가 찾은 알리지 않는 차이를 닫습니다.
84. **진입 파일이 아닌 파일의 최상위 코드를 거부합니다.** 스파이크 전에 하라는 소유자의 결정(2026-12-23)입니다. Node는 로드하는 모든 파일의 최상위 문장을 실행하는데, 바이너리는 진입 파일의 것과 번역된 코드가 읽는 모듈 수준 값만 실행하고 나머지(`console.log()`, `process.env` 쓰기, 호출, `if`/`for`/`try`, `throw`, 최상위 `await`)를 알리지 않고 건너뛰었습니다(실제 앱 42개 중 25개에 이런 문장이 있고, 샘플 39개에는 없습니다). 이제 각각이 위치가 표시된 [`NU0004`](./diagnostics#nu0004)이며, 계산에 효과가 있는 읽지 않는 값과 모듈 수준 값 안의 `await`, 그리고 (`cd47d1d`부터) Node가 클래스를 정의할 때 실행하지만 바이너리가 역시 실행하지 않던, 효과가 있는 static 필드 초기화식과 `static { }` 블록도 그렇습니다(실제 앱 42개에 하나, 샘플에는 없음). 후보의 검증이 같은 종류를 더 찾았고 `193ec39`가 그것도 거부합니다: 자신이 만들지 않은 값을 바꾸는 내장 함수 호출(`list.push()`, `Object.assign(process.env, ...)`), 애플리케이션 함수의 태그된 템플릿, 효과가 있는 애플리케이션의 데코레이터, `extends` 식, 계산된 이름, `enum` 멤버입니다(실제 앱 3개에 104개, 그중 81개는 kan의 메서드를 감싸는 데코레이터, 샘플에는 없음). 객체 리터럴의 메서드는 더 이상 실행된 것으로 읽지 않습니다. 두 번째 검증이 그 효과 목록을 빠져나가는 형태를 더 찾았기 때문에(`*=`/`??=`, 구조 분해한 `Object.assign`, 별칭으로 닿거나 `applyDecorators()` 안에 있는 데코레이터, 최상위 `using`), `31fb6a2`에서 검사를 최선의 노력(best-effort) 기본 거부(default-deny)로 바꿨습니다: 로드 시점 코드는 모든 부분이 효과가 없는 형태의 명시적 목록에 있을 때만 통과하도록 되어 있고, 호출 대상과 데코레이터는 TypeScript의 심볼로 찾습니다(실제 앱 3개에 거부 34개 추가, 샘플에는 없음). 그 코드를 Node의 순서대로 정확히 실행하는 것은 이후 마일스톤입니다(IR, LIR, VM, 네이티브 백엔드를 거쳐 2-3일 정도).

## M19: 독립 실행형 애플리케이션 컨텍스트 {#m19}

engine-js 스파이크가 진행하지 않음으로 끝난 뒤(2026-12-24), 다음 일은 기준을 움직이는 샘플들입니다(39개 중 12개가 `check` 통과). 소유자가 30분 안에 순서 질문에 답하지 않아 권고를 따랐습니다. `18-context`를 먼저, 그다음 `28-sse`. 범위 보고서(`fcdab32` 기준)는 샘플의 진단 네 개가 한 원인, 즉 `NestFactory.createApplicationContext()`가 빌드가 아는 create가 아니라는 데서 온다고 밝혔고, 배포된 `@nestjs/core` 12.0.0~12.7.6에서 컨텍스트가 하는 일을 diff했으며, 실제 앱이 컨텍스트에 부르는 것을 셌습니다(42개 앱 중 13개의 코드 파일 24개: `get` 46, `close` 23, `init` 4, `useLogger` 3, `enableShutdownHooks` 2, `select`는 샘플에만). 거의 모두 코퍼스가 측정하지 않는 스크립트와 워커에 있습니다. 완료했고 0.16.0으로 배포했습니다.

85. **따로 된 종류의 create**(IR 33 / LIR 28): `NestFactory.createApplicationContext(M, options)`는 호출 자리에서 모듈과 인스턴스를 만들고 `init()`의 훅을 실행하며, HTTP 계층은 없습니다. 프로세스는 아무것도 살려 두지 않으면 Node처럼 끝납니다([기능](./features#standalone-context)).
86. **컨텍스트의 메서드**: `get()`(클래스 프로바이더, `ConfigService`, 값의 문자열 토큰. `{ strict: true }`는 루트 컨텍스트에서 Nest 자신의 `InternalCoreModule`을 찾습니다), 모듈 클래스나 샘플이 고르는 동적 모듈 `const`의 `select()`, `resolve()`, `init()`, 종료 훅 세 개를 실행하는 `close()`, `useLogger()`(컨텍스트에서는 `bufferLogs`를 비움), `flushLogs()`. 없는 토큰이나 모듈은 호출이 실행될 때 Nest의 `UnknownElementException`이나 `UnknownModuleException`이며, 루트 컨텍스트에서는 Nest의 ExceptionsZone 안에서, 선택된 컨텍스트에서는 그 밖에서 던져집니다. 그 밖의 것은 모두 이유가 붙은 위치가 표시된 `NU0006`입니다([진단](./diagnostics#nu0006)).
87. **던지거나 reject하는 종료 훅은 Nest처럼 기록합니다**(오류와 그 스택의 `Logger.error`). `app.close()`에서도, `enableShutdownHooks()` 뒤의 시그널에서도 같으며, 알려진 차이 하나를 닫습니다.
88. **실제 Nest와 비교**: 앱 세 개(바꾸지 않은 샘플, `context`, `context-rethrow`: 훅 순서, 없는 토큰과 모듈, strict로 찾지 못하는 경우, 훅마다의 throw, `bufferLogs`와 함께 쓰는 `abortOnError: false`)에 걸친 새 `difftest/startup.mjs` 시나리오 15개로 두 모드에서 108/108. 같은 15개를 `@nestjs/core` 12.0.1(12.0.0의 JavaScript)과 12.7.6에서도 두 모드 15/15. 샘플 러너가 이제 아무것도 listen하지 않는 앱의 실행 전체를 비교하므로, `18-context`가 바꾸지 않은 채 두 모드에서 1/1로 일치합니다. `cargo test --workspace` 테스트 595개(`standalone_context.rs`에 새로 13개: 거부마다 정확한 텍스트와 위치, 그리고 음성 대조).
89. **샘플 39개 중 13개가 `check` 통과**(`82e1cab` 기준, 전에는 12개). 실제 앱 코퍼스를 `82e1cab`에서 다시 측정: 진단 11,478개에서 11,486개로, 모두 shipkeep에서입니다. 그 운영자 CLI의 `createApplicationContext()` 거부가 사라지고 그 뒤의 형태 9개가 이제 보고됩니다. 여전히 21개가 모듈에 닿고 42개 중 0개가 빌드됩니다([수치](./verification#m19-standalone-application-contexts)).

## M20: server-sent events {#m20}

스파이크 뒤에 기준선을 움직이는 두 번째 샘플 `28-sse`입니다. `@Sse()` 라우트가 `interval(1000).pipe(map(...))`를 스트리밍하고, 인덱스 라우트는 `readFileSync(join(__dirname, 'index.html'))`로 `index.html`을 읽습니다. 범위 보고서(`a9b194b` 기준)는 진단 세 개를 네 가지 필요로 추적했습니다. `forceCloseConnections: true`, `fs.readFileSync()`와 모듈 자신의 경로(`fileURLToPath(import.meta.url)`), `@types/node` 26이 선언하는 `node:path` 함수, 그리고 RxJS와 `@Sse()`입니다. 공개된 `@nestjs/core` 12.0.0부터 12.7.6까지 Nest의 이벤트 스트림을 diff했고(아홉 릴리스에서 바뀜), 실제 앱의 `@Sse` 위치를 셌습니다(42개 중 10개 앱에서 17곳, 대부분 Subject와 `new Observable()`, 지금은 어느 것도 닿지 않음). 그래서 하위 집합은 RxJS 포트가 아니라 샘플이 쓰는 것과 같은 장치 위에서 값싼 것입니다. 완료했고 0.16.0으로 배포했습니다.

90. **파일과 모듈 경로**: `fs.readFileSync()`, `__dirname`/`__filename`, `fileURLToPath(import.meta.url)`, `import.meta.dirname`/`filename`, 그리고 `@types/node` 25와 26에서의 `node:path` 함수([기능](./features#stdlib-groups)).
91. **Server-sent events**: `map`, `filter`, `take`, `tap`을 붙인 `interval`, `timer`, `of`, `from`, `EMPTY`의 Observable을 반환하는 `@Sse()` 라우트. Nest의 이벤트 스트림을 바이트 단위로(그 전에 설정된 헤더를 포함한 헤드, 첫 `\n`, 복사본에 붙이는 id, JSON 데이터, 주석, 여러 줄 데이터, `RouterResponseController`의 줄과 함께 헤더 전후의 오류, 완료, HEAD, 떠나는 클라이언트가 끊는 interval) 24.22.0과 26.9.0부터 Node가 보내는 청크 그대로 씁니다. 그 밖의 형태는 모두 위치가 표시된 진단입니다([기능](./features#sse), [진단](./diagnostics#nu0004)). 읽는 클라이언트에게 보이는 12.x 릴리스 사이의 차이 두 묶음은 설치된 릴리스대로 재현합니다(`sseMessageCopy`, 12.1.3; `sseErrorEvent`, 12.2.0).
92. **`forceCloseConnections: true`**: 애플리케이션이 닫힐 때 열린 연결을 끊으므로, 클라이언트가 스트림을 읽는 중에도 시그널이 프로세스를 끝냅니다([기능](./features#create-options)).
93. **실제 Nest와 비교**: 바이트와 그 타이밍의 기록으로 비교하는 차등 테스트 앱 세 개(`sse` 21 케이스, `sse-values` 4, 포트 말고는 그대로인 샘플 `sample-28-sse` 6)와 `stdlib-node` 케이스 14개로, `47e89fe` 기준 두 모드에서 앱 76개 4924/4924. `sse`와 `sse-values`는 12.0.1부터 12.7.6까지 여섯 릴리스에서도 두 모드로 일치합니다. `logs.mjs` 실행 하나(12/12)와 `shutdown.mjs` 시나리오 하나(스트림이 열린 채 `SIGTERM`, 4/4). `cargo test --workspace`는 테스트 607개(`node_files.rs`와 `sse.rs`: 거부마다 그 문구와 위치, 그리고 음성 대조군). 엔진은 117,248바이트 커졌습니다(`47e89fe`에서 13,894,896, `a9b194b`의 13,777,648 대비).
94. **샘플 39개 중 14개가 `check`를 통과**합니다(`47e89fe` 기준, 전에는 13개). 실제 앱 코퍼스를 `47e89fe`에서 다시 측정했습니다. 12개 앱에서 진단이 11,486개에서 11,473개가 됐습니다(`node:path`와 `readFileSync()` 호출 30곳 통과, `fs` 호출 72곳에 이름이 붙음, 닿는 `@Sse` 위치 세 곳은 하위 집합 밖의 Observable을 반환하므로 핸들러에서 거부). 모듈까지 가는 앱은 여전히 21개, 42개 중 0개가 빌드됩니다([수치](./verification#m20-server-sent-events)).

## M21: zod와 valibot의 Standard Schema {#m21}

소유자의 결정(2026-12-24): 다음 마일스톤은 샘플 `35-zod-validation`과 `36-valibot-serializer`(이것), 그다음 `15-mvc`(M22)이며, 함께 0.17.0으로 배포합니다. 범위 보고서는 두 샘플을 Nest의 Standard Schema 지원으로 추적했습니다. 35는 `@Body({ schema })`와 zod 스키마를 쓰는 `StandardSchemaValidationPipe`, 36은 `@SerializeOptions({ schema })`와 valibot `v.pipe(..., v.transform(...))`를 쓰는 `StandardSchemaSerializerInterceptor`입니다. 공개된 `@nestjs/common` 12.0.0부터 12.7.6까지 두 클래스를 diff했고, zod와 valibot의 메시지를 Node에서 측정했습니다. 완료했고 0.17.0으로 배포했습니다.

95. **파이프와 인터셉터**(IR 34 / LIR 29): 옵션을 포함한 모든 수준의 `StandardSchemaValidationPipe`, `@Body()`, `@Query()`, `@Param()`의 `schema` 옵션, 핸들러와 클래스의 `@SerializeOptions({ schema })`를 읽는 `StandardSchemaSerializerInterceptor`, `maxErrorMessagesLength`에서 잘리는 메시지를 담은 Nest의 400 본문, 직렬화 실패의 500([기능](./features#standard-schema)).
96. **빌드 때 읽는 zod와 valibot 스키마**: 각각의 닫힌 부분 집합(zod의 `z.object/string/number/boolean/array/enum/literal`과 `.int()`, `.min()`, `.max()`, `.optional()`, `.nullable()`; valibot의 `v.object/string/number`와 애플리케이션 코드로 컴파일하는 `v.transform()` 화살표 함수를 쓰는 `v.pipe()`)을 옵션이 가리키는 최상위 `const`에서 읽고, 패키지의 의미와 메시지를 이식한 코드로 검증합니다. 그 밖의 것은 위치가 있는 진단입니다([진단](./diagnostics#nu0010)). 12.x 릴리스 사이의 차이(common 12.1.0 전 valibot의 경로 조각, 12.5.0부터의 `maxErrorMessagesLength`, 12.7.0부터의 직렬화기 배열 항목)는 설치된 릴리스를 따릅니다.
97. **패키지, 실제 Nest와 비교**: `runtime/tests/zod.rs`와 `valibot.rs`가 스키마와 값을 생성해 결과와 Nest의 메시지를 Node의 zod 4.6.7, valibot 1.5.0과 비교합니다(값 39,600개와 36,300개, Node 26.15.0, 22.24.0, 24.24.0). 차등 테스트 앱 네 개(`sample-35-zod-validation` 20 케이스와 `sample-36-valibot-serializer` 3, 두 샘플은 포트만 바꾸고 그대로, `standard-schema-zod` 40, `standard-schema-valibot` 19)가 Node 26.15.0, 22.24.0, 24.24.0에서, 그리고 @nestjs/common 12.0.0(core와 platform-express 12.0.1), 12.4.2, 12.7.6에서 두 모드로 일치합니다. `cargo test --workspace`는 테스트 624개(`standard_schema.rs`: 거부마다 그 문구와 위치, 그리고 음성 대조군). 엔진은 254,000바이트 커졌습니다(`949683e`에서 14,148,880, `da78ca8`의 13,894,880 대비).
98. **샘플 39개 중 16개가 `check`를 통과**합니다(`949683e` 기준, 전에는 14개). `node corpus/run.mjs`는 두 샘플을 두 모드에서 `builds`로 기록합니다(39개 중 12개 빌드, 7개 일치; 고정 포트 3000에서 listen하므로, 그 복사본이 차등 테스트에서 일치). 실제 앱 코퍼스를 `949683e`에서 다시 측정했습니다. 진단은 전과 같은 11,473개이고, nestjs-boilerplate에서 class-transformer 옵션을 준 `@SerializeOptions()` 11곳이 이제 이유와 함께 인수 위치에서 보고됩니다([수치](./verification#m21-standard-schema)).

## M22: 서버 사이드 뷰 {#m22}

2026-12-24 소유자 결정의 두 번째 부분: 샘플 `15-mvc`. 완료했고 M21과 함께 0.17.0으로 배포했습니다.

99. **Express의 뷰**(IR 35 / LIR 30): `app.setBaseViewsDir()`, `app.setViewEngine('hbs')`, `@Render('name')`. Express의 뷰 찾기, 없는 뷰의 500, `NODE_ENV=production`에서의 `view cache`까지. 뷰는 애플리케이션이 실행되는 동안 읽는 파일입니다([기능](./features#views)). 12.x 릴리스 사이의 `@Render()` 차이 하나(platform-express 12.5.0 전에는 핸들러의 객체에 `_locals`가 남음)는 설치된 릴리스를 따릅니다.
100. hbs의 레이아웃과 함께 이식한 **Handlebars의 닫힌 부분 집합**: 텍스트, 주석, 이스케이프하는 경로와 그대로 쓰는 경로, `else`를 쓰는 `if`, `unless`, `each`, 그리고 `~`. 파셜, 헬퍼 등 나머지는 템플릿 안의 위치가 있는 진단입니다([진단](./diagnostics#nu0010)).
101. **패키지, 실제 Nest와 비교**: `runtime/tests/hbs.rs`가 생성한 템플릿 7,000개와 템플릿 토큰 문자열 30,000개를 Node의 handlebars와 같게 렌더링하고(렌더링 38,655번, Node 26.15.0, 22.24.0, 24.24.0), 빌드가 런타임이 거부하는 것만 정확히 거부하는지 확인합니다. 차등 테스트 앱 세 개(`sample-15-mvc` 9 케이스, 샘플은 포트만 바꾸고 그대로, `views` 31, `views-production` 7)가 세 Node 릴리스에서, 그리고 platform-express 12.0.1, 12.4.2, 12.5.0, 12.7.6에서 두 모드로 일치합니다. `cargo test --workspace`는 테스트 630개. 엔진은 34,048바이트 커졌습니다(`222cbb7`에서 14,182,928, `949683e`의 14,148,880 대비).
102. **샘플 39개 중 17개가 `check`를 통과**합니다(`222cbb7` 기준, 전에는 16개). `node corpus/run.mjs`는 `15-mvc`를 두 모드에서 `builds`로 기록합니다(39개 중 13개 빌드, 7개 일치). 실제 앱 코퍼스: 진단 11,473개에서 11,471개, 여전히 42개 중 0개 빌드([수치](./verification#m22-views)).
103. **0.17.0 배포 전 수정**: `Date`, `Map`, `Set`, `URL`, `Buffer`를 검증하는 스키마와 자신을 포함하는 객체의 JSON이 더는 서버의 응답을 멈추지 않습니다. `z.coerce.*`는 기본 빌더로 읽지 않고 거부하며, enum은 zod의 순서를 따릅니다. 확장자를 붙인 뷰는 `setViewEngine()` 없이도 동작하고, 데이터의 `toHTML`과 `settings`는 설치된 handlebars(4.7.10)와 hbs(4.4.0)를 따릅니다. `f512cf2` 기준 두 모드에서 앱 84개 5079/5079 케이스, `cargo test --workspace` 테스트 639개, 엔진 14,215,968바이트. 그 뒤 `ValidationPipe`에 자신을 포함하는 값(파이프, 가드, 매개변수 데코레이터가 만든 값. 0.16.0에서도 서버를 멈추게 했습니다)이 오면 Nest의 500으로 응답하고, 패키지의 타입으로 캐스트한 객체에서 부른 스키마 함수는 그 타입으로 읽지 않고 거부합니다. `9beb14e` 기준 5101/5101 케이스, 테스트 642개. 그 뒤 0.17.0보다 오래된 버전이 요청 본문을 읽는 방식에 있던 보안 결함을 고쳤습니다([보안 권고](https://github.com/junjuny0227/nest-ultrafast/security/advisories/GHSA-36jw-g5qj-89v3)). 이제 V8에서 재귀하는 것은 V8의 `RangeError`를 던져 500이 됩니다. `10da02e` 기준 5138/5138 케이스, 테스트 645개, 엔진 14,267,408바이트.
104. **0.17.1에서 수정**: `Promise.all`로 함께 시작해 데이터베이스 연결 하나를 나눠 쓰는 메서드나 트랜잭션이 Node와 같은 순서로 문장을 보내고 이어서 실행됩니다. 0.17.0까지는 서로 앞지를 수 있어 행의 id가 서로 바뀔 수 있었습니다. `4f8280a` 기준 5141/5141 케이스, 테스트 647개. 일부 데이터베이스 라우트는 0.17.0보다 초당 처리하는 요청이 적었습니다. 0.17.2는 다른 요청의 JavaScript를 기다리게 하지 않고 소켓에 쓰도록 바꿔 그 차이를 대부분 되찾습니다([벤치마크](./benchmarks), `3937c19` 기준 5141/5141 케이스, 테스트 648개).

## M23: Fastify 어댑터 위의 Nest {#m23}

Nest의 다른 HTTP 어댑터를 쓰는 샘플 두 개, `10-fastify`와 `17-mvc-fastify`, 그리고 두 어댑터 아래의 서버입니다. 완료해 2026-12-28에 0.18.0으로 배포했습니다:

105. **`new FastifyAdapter()` 위의 애플리케이션**(IR 36 / LIR 31), Nest 12.6.2부터: Fastify의 `400`, `404`, `414`를 포함한 find-my-way의 라우팅, 오류와 1 MiB 제한까지 포함한 content type 파서, fast-querystring의 `@Query()`, `reply.send()`의 헤더, 가드와 인터셉터와 `@Req()`의 Fastify 요청, `localhost`에서만 listen하는 `app.listen(port)`([패키지](./packages#nestjs-platform-fastify)). 12.0.0부터 12.7.6까지 모든 Nest 릴리스를 원시 소켓으로 확인했고, 12.6.2 아래에서는 설치된 릴리스를 밝히며 어댑터를 거부합니다.
106. **Fastify의 정적 파일과 뷰**(IR 37 / LIR 32): @fastify/static이 제공하는 그대로의 `app.useStaticAssets({ root, prefix })`, 그리고 @fastify/view가 렌더링하는 그대로의 `app.setViewEngine({ engine: { handlebars }, templates })`와 `@Render()`. Handlebars의 부분 집합은 M22와 같습니다.
107. **Express가 응답하는 방식으로만 재현한 것은 Fastify에서 거부합니다**: `@Res()`, `@Sse()`, 미들웨어, CORS, 플러그인, Swagger 설정, 업로드, 그리고 `@nestjs/throttler`와 `@nestjs/passport` 같은 패키지. 어떤 import 형태나 다시 내보내기로 들어오든 위치와 이유를 밝힙니다([패키지](./packages#nestjs-platform-fastify)).
108. **두 어댑터에서 HTTP 서버의 연결과 본문**: 요청 헤드와 본문 프레이밍을 Node의 파서처럼 검사하고 같은 바이트로 거부합니다. 본문은 파서나 multer가 요구할 때 읽고 그 파서의 제한까지만 보관하며, 연결은 Node처럼 거부된 요청, 떠난 클라이언트, 연결을 닫는 응답과 함께 끝납니다. 여전히 다른 것(예를 들어 쉬는 연결은 열어 둠)은 [알려진 차이](./compatibility#behavior-that-is-not-reproduced)에 있습니다.
109. **부트스트랩 함수가 없는 `main.ts`**(IR 38): 진입 파일의 최상위에 쓴 `const app = await NestFactory.create(...)`, 그리고 `app.get(X)`가 돌려주는 것의 메서드를 그 자리에서 부르기(`app.listen(app.get(ConfigService).get('PORT'))`). 두 어댑터 모두에서 됩니다([호환성](./compatibility#bootstrap)).
110. **Express에서 고친 세 가지**: `@Sse()` 스트림에 `app.use()` 미들웨어와 CORS가 설정한 헤더가 실리고, 스트림이 끝나면 그 메모리를 돌려줍니다. `@UploadedFile()`과 `@UploadedFiles()`는 누가 넣었든 요청에 있는 것을 핸들러에 줍니다. 종료할 때 애플리케이션은 훅이 실행되는 동안에도 계속 응답하며, `@nestjs/platform-express` 12.7.0부터는 설치된 릴리스처럼 `Connection: close`를 붙입니다.
111. **실제 Nest와 비교**: 새 차등 테스트 앱 16개, `795de70`에서 두 모드로 앱 100개 6504/6504 케이스, 시작 시나리오 116/116, 로거 실행 15/15. 새 `difftest/wire.mjs`는 앱 세 개에 원시 소켓으로 1,229행을 보내고, `shutdown.mjs`에는 훅이 실행되는 동안의 응답을 보는 다섯 번째 시나리오가 있습니다(`01c6a6b`부터)([검증](./verification#current-result)). 이식한 부분은 쿼리 문자열 4,000개, URL 18,000개, 본문 5,000개, `Range` 헤더 20,000개로 설치된 패키지와 비교합니다. `cargo test --workspace`는 `795de70`에서 테스트 682개.
112. **샘플 39개 중 19개가 `check`를 통과**하고 두 모드에서 빌드됩니다(`795de70` 기준, 0.17.2에서는 17개). `corpus/results.json`은 39개 중 19개 빌드, 7개 일치로 기록하며, 새 샘플 두 개는 포트만 바꾼 차등 테스트 앱으로 일치합니다. 실제 앱 코퍼스: 진단 11,471개에서 18,611개. Fastify 어댑터를 알아보게 되어 bookorbit과 report-daily의 모듈을 이제 읽기 때문입니다. 여전히 42개 중 0개 빌드([수치](./verification#m23-fastify)).

### Express 애플리케이션에서 바뀌는 것 {#m23-express}

0.18.0으로 다시 빌드한 Express 애플리케이션은 다음에 Node 위의 Nest처럼 응답합니다:

- 중간에 끊기거나 형식이 잘못된 본문은 Node의 `400`을 받고 연결이 닫힙니다. 파서가 본문을 읽는 핸들러는 실행되지 않습니다.
- 미들웨어, 가드, `404`는 본문이 다 오기 전에 응답하고, multer는 가드 다음에 업로드를 읽습니다. 그래서 본문을 읽지 않는 라우트로 보낸 업로드는 업로드가 끝나기 전에 응답을 받으며, 나머지를 보내기 전에 `drain`을 기다리는 Node `http` 클라이언트는 실제 Nest에서처럼 거기서 멈출 수 있습니다.
- 없는 `Host`, `100-continue`가 아닌 `Expect`, 반복되거나 어긋나는 길이 헤더, 홀로 있는 줄 바꿈, 모르는 메서드, `CONNECT`에는 Node의 응답을 보냅니다. 요청 대상의 원시 UTF-8과 제어 바이트도 그렇습니다(`400`).
- 헤더 줄은 101개에서 1,000개까지도 받아들입니다. 그보다 많거나 헤드가 16 KiB를 넘으면 `431`입니다. 300초보다 오래 걸리는 본문은 `408`을 받습니다.
- HTTP/1.0 클라이언트는 `HTTP/1.1` 상태 줄과 `Connection: close`를 받습니다. 203, 418, 509와 알 수 없는 상태의 문구는 Node의 것입니다.
- 가드의 헤더(`ThrottlerGuard`)는 Nest의 순서대로 `@Header()`의 헤더보다 먼저 옵니다.
- `app.get(X)`가 돌려주는 것에서 메서드를 부르지 않고 속성을 읽으면 위치가 표시된 [`NU0006`](./diagnostics#nu0006)입니다.

## M24: WebSocket 게이트웨이 {#m24}

게이트웨이를 쓰는 샘플 두 개, Socket.IO의 `02-gateways`와 ws의 `16-gateways-ws`입니다. `main`에 있고 아직 배포하지 않았습니다(npm에는 0.18.0):

113. **ws 위의 게이트웨이**(IR 39 / LIR 33), Nest 12.5.0부터: 애플리케이션의 포트나 게이트웨이 자신의 포트에서 쓰는 `app.useWebSocketAdapter(new WsAdapter(app))`. 핸드셰이크, 프레임, 제한, 종료는 `ws`와 같고, 가드, 파이프, 인터셉터, 필터, 응답은 마이크로태스크까지 Nest의 순서입니다([호환성](./compatibility#gateways)).
114. **Nest의 기본값인 Socket.IO 위의 게이트웨이**(IR 40 / LIR 34): 폴링, WebSocket과 그 사이의 업그레이드, 네임스페이스, 룸, 양방향 acknowledgement, CORS, 브라우저용 번들, 서버나 네임스페이스의 미들웨어([패키지](./packages#gateways)).
115. **위치와 이유를 밝히며 거부하는 것**: Fastify의 게이트웨이, Nest 12.0~12.4, 애플리케이션이 직접 만든 어댑터 클래스와 Redis 어댑터, `perMessageDeflate`, 게이트웨이와 서비스 사이의 `forwardRef()`, 메시지 앞에서 HTTP 요청을 읽는 가드([전체 목록](./compatibility#gateways)).
116. **게이트웨이 밖에서 고친 것**: 0.1.0부터 일부 [커스텀 파이프](./compatibility#pipe-metatype)에서 잘못됐던 `metatype`. `any`로 넘긴 Express 요청에서 `undefined`로 읽히던 일부 속성. `from()`, `interval()`, `timer()`, `take()`는 RxJS가 받는 값을 받습니다. ASCII가 아닌 헤더 값은 Latin-1로 나갑니다. 시작하는 중에 온 시그널이 종료 훅 없이 애플리케이션을 끝내지 않습니다.
117. **실제 Nest와 비교**: `976d5ea`에서 두 모드로 `difftest/ws.mjs` 428/428행, `difftest/io.mjs` 178/178행. Node.js 22.24.0과 24.24.0, Nest 12.5.1과 12.7.6에서도 비교했습니다([검증](./verification#gateways)). 앱 101개 6555/6555 케이스, `cargo test --workspace` 테스트 722개.
118. **샘플 39개 중 21개가 `check`를 통과**하고 두 모드에서 빌드됩니다(`976d5ea` 기준, 0.18.0에서는 19개). `02-gateways`와 `16-gateways-ws`가 더해졌고, 둘 다 두 게이트웨이 검사에서 일치합니다. `corpus/results.json`은 39개 중 21개 빌드, 7개 일치로 기록합니다([코퍼스](./verification#the-corpus)). 실제 앱 코퍼스는 다시 재지 않았습니다.

## 다음 {#next}

소유자가 정한 순서이며, M9가 연 목표인 코드 변경 없이 빌드되는 실제 앱(지금 42개 중 0개)과 공식 샘플 39개(`main`에서 21개, 0.18.0에서 19개가 `check` 통과)를 향합니다.

- **`engine-js` 진행 여부 스파이크 완료: 진행하지 않음**(2026-12-24). cargo 기능 뒤의 QuickJS가 zod와 uuid를 +1.2 MB로 Node와 바이트 단위까지 같게 실행했지만, 허용 목록의 순수 패키지가 없애는 실제 앱 진단은 11,478개 중 56개(0.49%)이고 샘플과 앱은 하나도 움직이지 않습니다. 앱에 남은 것이 패키지 호출이 될 때 다시 볼 만합니다: [docs/design/engine-js-spike.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/design/engine-js-spike.md).
- 그다음 소유자가 순서를 정할 후보: **M17c, 결과를 기다리지 않는 promise**(`void p`와 await하지 않고 둔 promise, 처리되지 않은 거부에서 Node가 무너지는 동작까지: M17b 범위 보고서에서 보이는 위치 143곳과 75곳, M17b의 타이머 위치 뒤에서 더 드러남). 샘플 `18-context`와 `28-sse`는 [M19](#m19)와 [M20](#m20)입니다.

그 밖에 열려 있는 것: **M17b가 남긴 것**(`setImmediate()`, `queueMicrotask()`, 타이머 지연 시간 뒤의 인자; 애플리케이션 데이터를 거쳐 넘기거나 속성으로 부르는 함수 값; `Date`로 만드는 한 번만 실행되는 작업; luxon 자체의 함수; 4.4.0 전의 cron 릴리스; 환경 변수에서 읽는 `name`, `@Interval()`, `@Timeout()`); **M18이 남긴 것**(Nest는 유지하고 바이너리는 모든 릴리스에서 합치는, 컨트롤러나 라우트 경로 안의 `//`; common 12.1.1 아래에서 한 컨텍스트의 `Logger` 두 개를 거부하지 않아도 되도록 `new Logger()`마다의 식별; Nest 12.0~12.4의 코퍼스 앱이 설치하는 12.1.1과 12.1.2 아래의 `@nestjs/config`, `@nestjs/swagger` 하한); **M17이 남긴 것**(throttler의 Redis와 애플리케이션 저장소, 함수 옵션 `skipIf`, `getTracker`, `generateKey`, 정규식이 필요한 `ignoreUserAgents`, `ScheduleModule.forRootAsync()`, 환경에서 읽는 ever-traduora의 `@Throttle()` 값); **HTTP 계층**(Node는 받아들이고 hyper는 거부하는 요청 대상 바이트, 즉 원시 `<`, `>`, 경로의 백틱, 쿼리의 `"`는 라우팅되지 않고 빈 `400`을 받습니다: [호환성](./compatibility). 이를 받아들이려면 hyper 앞에서 요청 줄을 처리해야 합니다); **M16이 남긴 것**(애플리케이션 코드로서의 `ConfigModule.forRoot()`의 `validate`, `operationIdFactory` 같은 순수한 Swagger 옵션 함수, `@nestjs/swagger/plugin` 표기, `+`로 이은 `DocumentBuilder` 인자, tsconfig `paths`, 헬퍼가 돌려주는 문서, multer의 `fileFilter`와 스토리지 엔진), **M15가 남긴 부트스트랩 형태**(`logger` 옵션의 로거 객체와 모듈이 여럿인 `bufferLogs`의 애플리케이션 로거는 Nest의 `InstanceLoader` 순서가 필요함, `ConsoleLogger`를 상속하는 로거, **예외 필터**와 `enableVersioning()`, `process.on()`, express-rate-limit, compression, helmet 9), **Prisma 6**(6.19.3의 openclockwork와 이제 orderrestro, 그 모듈에서 버전 거부 612개. Prisma 6의 Rust 엔진 전체를 두 번째로, 더 크게 넣어야 하므로, 그때까지 그런 앱은 Prisma 7.10.1로 옮겨야 합니다), **TypeORM 잔여 항목**(M14 기준 46곳, 그중 45곳이 scrape-dojo: 설정이 고를 수 있는 sql.js·MySQL 옵션, 컬럼 `transformer`, `DataSource.getRepository()`. 호출할 때만 거부되는 것: 엔티티와 함께 읽는 관계, cascade), **정규식**과 **Node I/O**(`node:fs`, `fetch`), **값싼 인증 잔여 항목**(passport-anonymous, 여러 전략의 `AuthGuard([...])`, 애플리케이션 헬퍼에 넘기거나 저장하는 잡은 오류), **M5가 남긴 것**(세 패키지의 `forRootAsync()`/`registerAsync()`, `renderPath`, `setHeaders`, `transformIndexHtml`, `exclude`의 정규식, 캐시 스토어, 와일드카드·비동기 리스너).

M22에서 남은 것: 템플릿의 파셜과 헬퍼, `@Res()` 핸들러의 `res.render()`.

M23에서 남은 것으로, 지금은 모두 Fastify에서 거부합니다: `@Res()`(핸들러가 Fastify의 reply로 하는 일), `@Sse()`, 미들웨어, @fastify/cors처럼 응답하는 CORS, Fastify 플러그인과 어댑터의 옵션, `enableShutdownHooks()`, Swagger 설정, 파일 업로드, Express가 응답하는 방식으로 재현한 패키지.

M20에서 남은 것: `@Sse()`를 위한 나머지 RxJS(실제 앱의 `@Sse` 위치가 쓰는 Subject, `new Observable()`, `merge`와 고차 연산자), `@Sse()` 옵션과 `@Sse()` 라우트의 인터셉터, 읽기를 멈춘 클라이언트(Nest의 `maxPendingDataLength`).

M24에서 남은 것으로, 지금은 모두 거부합니다: Fastify의 게이트웨이. `IoAdapter`(CORS나 Redis를 위한)나 `WsAdapter`를 상속한 애플리케이션의 클래스. Redis 어댑터. 나중에 채우는 프로바이더가 필요한 `forwardRef()`. `allowRequest`, 함수인 `cors.origin`, `perMessageDeflate`. 메시지 앞의 `ThrottlerGuard`.

그 뒤: 마이크로서비스, Handlebars 외의 뷰 엔진, 빌드되고 통과하는 nestjs/nest 샘플 앱 **코퍼스** 늘리기, nestjs/nest 자체 테스트의 **호환성 원장(compat ledger)**, 그리고 런타임이 종료 시그널을 처리하게 되면 Windows([아직 아닌 이유](./deployment#platforms)).

## 호환성 원장 {#the-compatibility-ledger}

차등 테스트는 그 테스트를 위해 작성한 앱을 확인합니다. 원장은 nest-ultrafast를 **nestjs/nest 자체의 테스트 스위트**(`packages/*/test`와 `integration/*`)에 대해, 코퍼스와 같은 고정 커밋에서 확인할 것입니다. 아직 아무것도 옮기지 않았고 테스트 수도 세지 않았으므로 합계는 없습니다. 계획은 다음과 같습니다.

1. **목록 작성**: 고정 커밋에서 테스트 파일과 케이스를 실제 개수로 나열합니다.
2. **분류**: 각 케이스를 범위 안(번역된 앱이 HTTP로 보여 주는 동작) 또는 범위 밖(Node 전용 내부 구현)으로 나누고, 각각 이유를 적습니다.
3. **이식**: 범위 안의 케이스를 옮깁니다. 통합 테스트는 차등 테스트 앱과 케이스가 되고, 단위 테스트는 원래 파일과 테스트 이름을 인용하는 Rust 테스트가 됩니다.
4. **원장**: 패키지나 스위트마다 파일 하나, 각 항목에는 상태(`not_ported`, `ported_pass`, `ported_fail`, `out_of_scope`)를 두고, 요약은 손으로 쓰지 않고 이 파일들에서 계산합니다.

기능의 테스트는 그 기능을 만들 때 옮기므로, 원장은 끝난 것뿐 아니라 빠진 것도 보여 줍니다.
