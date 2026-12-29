---
title: 시작하기
description: nest-ultrafast를 NestJS 애플리케이션의 devDependency로 설치해, 검사하고, 하나의 실행 파일로 빌드해 실행합니다. 체크아웃에서 CLI를 빌드하는 방법도 다룹니다.
---

# 시작하기

nest-ultrafast는 NestJS 애플리케이션의 devDependency입니다. CLI인 `nest-ultrafast`는 Node.js로 TypeScript 프론트엔드를 실행하고 그 결과를 한 번 낮춰(lowering) 자체 프로그램으로 만듭니다. 기본 빌드는 이 프로그램을 npm이 내 머신에 맞게 설치한, 미리 빌드한 **엔진**에 붙이며, Rust 컴파일러가 필요 없습니다. `--native`를 주면 저장소 체크아웃에서 대신 Rust로 출력해 cargo로 빌드합니다.

## 준비물 {#prerequisites}

- **Node.js 22** 이상(`engines`의 최소 버전).
- arm64 또는 x64의 **macOS나 Linux**. Linux는 glibc와 musl 모두 지원합니다([플랫폼](./deployment#platforms)). Windows는 아직 지원하지 않으니 WSL2나 Docker를 쓰세요.
- 의존성이 설치된 NestJS 12 애플리케이션. 프론트엔드는 `nest build`처럼 프로그램 전체를 타입 검사합니다. 0.2.1부터 `@nestjs/*`는 12.6.2 이상의 12.x여야 합니다(0.10.0(M16)부터는 12.5.0 이상, `@nestjs/swagger`는 12.1.2 이상. 0.13.0(M18)부터는 12.0.0 이상의 모든 12.x, 파일 업로드는 12.5.0부터)([버전](./compatibility#what-the-behavior-is-compared-against)). 2026-12-14에 새로 만든 `nest new` 앱은 12.6.3을 설치했습니다. `nest new`로 만들 때는 npm 11(Node.js 24에 포함)을 쓰세요. CI에서 Node.js 22의 npm 10은 지금의 스캐폴드를 설치하지 못했습니다.
- Rust는 필요 없습니다. `--native` 빌드에만 Rust 툴체인과 체크아웃이 필요합니다.

## 설치 {#installation}

```bash
npm i -D nest-ultrafast
```

현재 릴리스는 0.18.0입니다. 첫 릴리스 0.1.0은 2026-12-14에 npm에 배포했습니다. 0.2.0부터 기본 `nest new` 앱과 `@nestjs/config`(M9)를 지원하고, 0.3.0은 `check --json`, TypeScript 5용 tsconfig, `nest build`와 같은 방식으로 읽는 프로젝트 구성, 실제 앱이 쓰는 `main.ts` 형태를 더합니다. 0.4.0은 M10, 즉 모듈까지 읽히는 실제 앱들의 핵심 블로커와 `@nestjs/swagger` 데코레이터를 더합니다. 0.5.0은 M11, 즉 `@nestjs/jwt`와 `@nestjs/passport`의 인증과 잡은 오류를 더합니다. 0.6.0은 M12, 즉 Node 26과 똑같이 실행하거나 거부하는 JavaScript 표준 라이브러리를 더합니다. 0.7.0은 M13, 즉 `@nestjs/typeorm`을 통한 Postgres를 더합니다. 엔티티, 리포지토리, 쿼리 빌더, 시작 시 마이그레이션(typeorm 0.3.x와 1.x)을 node-pg처럼 동작하는 바이너리 안의 Postgres 클라이언트 위에서 Node 위의 Nest와 똑같이 실행하거나 거부합니다. 0.8.0은 M14, 즉 `@prisma/adapter-pg`를 거친 Postgres 위의 Prisma 7.10.1을 더합니다. 관계와 집계를 포함한 조회, 쓰기와 중첩 쓰기, raw SQL, `PrismaClientKnownRequestError`, 인터랙티브 트랜잭션을 바이너리에 링크한 Prisma 자체의 쿼리 컴파일러로 쿼리마다 컴파일해 Node 위의 Nest와 똑같이 실행하거나 거부합니다. 0.9.0은 M15, 즉 애플리케이션 코드로 읽는 `main.ts`의 부트스트랩(헬퍼가 받고 돌려주는 값인 `app`)을 더합니다. Express 설정, 바디 파서, `rawBody`, 정적 파일, 애플리케이션 자체의 LoggerService, 그리고 helmet 8과 cookie-parser 1.4를 포함해 `app.use()`로 붙이는 미들웨어를 Node 위의 Nest와 똑같이 실행하거나 거부합니다. 0.10.0은 M16, 즉 e-invoice-eu의 Nest 계층을 더합니다. 12.5.0부터의 Nest 코어, 빌드할 때 계산하는 `SwaggerModule.setup()`, 시작이 실패할 때의 Nest ExceptionsZone, multer를 통한 파일 업로드입니다([로드맵](./roadmap#m16)). 0.11.0은 M16b, 즉 파일의 바이트를 읽는 `FileTypeValidator`를 Node 위의 Nest와 똑같이 더합니다. ZIP 리더까지 포함한 file-type 22.3.0의 Rust 포팅이며 정확히 그 버전만 받아들이므로, 공식 샘플 `29-file-upload`가 코드 변경 없이 빌드됩니다([로드맵](./roadmap#m16b)). 0.11.1은 실패한 `check`나 `build`의 지원 안 되는 진단마다 미리 채운 이슈 링크를 더합니다([보고하기](./diagnostics#reporting-a-diagnostic)). 0.12.0은 M17, 즉 `@nestjs/schedule`(시간대를 포함해 `@Cron()`, `@Interval()`, `@Timeout()`으로 선언한 작업)과 `@nestjs/throttler`(메모리 저장소를 쓰는 `ThrottlerGuard`)를 Node 위의 Nest와 똑같이 실행하거나 거부하며 더하므로, 공식 샘플 `27-scheduling`이 코드 변경 없이 빌드됩니다([로드맵](./roadmap#m17)). 0.13.0은 M18, 즉 12.0.0부터의 Nest 코어를 더합니다. 릴리스마다의 차이는 설치된 릴리스가 응답하는 대로 응답하거나 두 릴리스를 지목하며 거부하고, 12.5.0 아래의 파일 업로드는 거부합니다([로드맵](./roadmap#m18)). 0.14.0은 M17b, 즉 `@nestjs/schedule`의 실행 중에 만드는 작업(`new CronJob()`, `CronJob.from()`, `SchedulerRegistry`의 `addCronJob()`, `addInterval()`, `addTimeout()`과 그 조회와 삭제, `nextDate()`)을 애플리케이션 자신의 `cron` 4.4.0, 4.4.1, 4.4.2 위에서, 그리고 Node의 타이머 전역(`setTimeout()`, `setInterval()`, `clearTimeout()`, `clearInterval()`)을 Node 위의 Nest와 똑같이 실행하거나 거부하며 더합니다([로드맵](./roadmap#m17b)). 0.15.0은 파일이 로드될 때 Node가 실행하지만 바이너리는 실행하지 않던 코드를 위치가 표시된 진단으로 거부합니다. `ConfigModule.forRoot()` 밖의 dotenv와 그 계열 패키지([`NU0006`](./diagnostics#nu0006)), 진입 파일이 아닌 파일의 최상위 문장, 효과만을 위해 계산되는 모듈 값과 static 필드·블록, 효과가 있거나 결과가 대상을 바꾸는 애플리케이션의 데코레이터([`NU0004`](./diagnostics#nu0004))이며, 기본 거부 규칙으로 검사합니다([로드맵](./roadmap#load-time-code)). 0.16.0은 M19, 독립 실행형 애플리케이션 컨텍스트(`get()`, `select()`, `close()`, 생명주기 훅과 함께 쓰는 `NestFactory.createApplicationContext()`)를 더하므로 공식 샘플 `18-context`가 Nest처럼 실행됩니다([로드맵](./roadmap#m19)). 그리고 M20, server-sent events(RxJS의 닫힌 하위 집합: `map`, `filter`, `take`, `tap`을 붙인 `interval`, `timer`, `of`, `from`, `EMPTY`와 `@Sse()`)를 더하므로 공식 샘플 `28-sse`가 Nest처럼 스트리밍합니다([로드맵](./roadmap#m20)). 0.16.0에서는 공식 샘플 39개 중 14개가 `check`를 통과합니다. 0.17.0은 M21, zod 4와 valibot 1의 닫힌 부분 집합과 함께 쓰는 Nest의 Standard Schema 파이프와 직렬화기(`StandardSchemaValidationPipe`와 `StandardSchemaSerializerInterceptor`)를 더하므로 공식 샘플 `35-zod-validation`과 `36-valibot-serializer`가 Nest처럼 응답합니다([로드맵](./roadmap#m21)). 그리고 M22, 서버 사이드 뷰(Handlebars의 닫힌 부분 집합과 함께 쓰는 `app.setViewEngine('hbs')`와 `@Render()`)를 더하므로 공식 샘플 `15-mvc`가 Nest처럼 렌더링합니다([로드맵](./roadmap#m22)). 0.17.0에서는 공식 샘플 39개 중 17개가 `check`를 통과합니다. 0.17.0보다 오래된 버전에는 요청 본문을 읽는 방식에 보안 결함이 있습니다([보안 권고](https://github.com/junjuny0227/nest-ultrafast/security/advisories/GHSA-36jw-g5qj-89v3)). 0.17.0 이상으로 업그레이드한 뒤 다시 빌드해 배포하세요. 0.17.1은 연결 하나에서 `Promise.all`로 함께 시작한 데이터베이스 쿼리의 순서를 고칩니다. 그전에는 오류 없이 행의 id가 서로 바뀔 수 있었습니다([로드맵](./roadmap#m22)). 애플리케이션이 이렇게 동작한다면 업그레이드한 뒤 다시 빌드하세요. 0.17.2는 그 수정으로 줄어든 데이터베이스 처리량을 대부분 되찾습니다([벤치마크](./benchmarks)). 0.18.0은 M23, Fastify 어댑터 위의 Nest를 더하므로 공식 샘플 `10-fastify`와 `17-mvc-fastify`가 코드 변경 없이 빌드되고(39개 중 19개가 `check` 통과), Express에서도 HTTP 서버가 연결과 본문을 Node처럼 처리하므로([로드맵](./roadmap#m23), [Express에서 바뀌는 것](./roadmap#m23-express)) 업그레이드를 권장합니다. 런타임이 바이너리 안에 있으니 다시 빌드해 배포하세요. `main`에 있고 아직 배포하지 않은 것은 M24, Express의 WebSocket 게이트웨이입니다. Socket.IO와 ws를 지원하므로 공식 샘플 `02-gateways`와 `16-gateways-ws`가 코드 변경 없이 빌드되고(39개 중 21개가 `check` 통과, [로드맵](./roadmap#m24)), 0.18.0까지의 릴리스가 일부 [커스텀 파이프](./compatibility#pipe-metatype)에 잘못 주던 `metatype`도 고쳤습니다. npm은 `nest-ultrafast`(작은 런처, TypeScript 프론트엔드, 그리고 함께 테스트한 `typescript` 6.0.3)와 `@nest-ultrafast/<platform>` 패키지 하나를 설치합니다. 후자는 머신의 `os`, `cpu`, `libc`에 맞는 것이며 CLI와 미리 빌드한 엔진이 들어 있습니다. 그다음 Nest 스타터 `package.json`의 두 스크립트, `nest build`와 `node dist/main`을 바꿉니다.

```json [package.json]
{
  "scripts": {
    "build": "nest-ultrafast build",
    "start:prod": "./dist/app"
  }
}
```

## 애플리케이션 빌드 {#build-an-application}

`nest new`가 만드는 앱은 `@nestjs/observe`까지 포함해 그대로 빌드됩니다. 그 앱에 nest-ultrafast를 설치하고 [위](#installation)처럼 스크립트를 바꿉니다.

```bash
npx @nestjs/cli@12 new my-app
cd my-app
npm i -D nest-ultrafast
npm pkg set scripts.build="nest-ultrafast build" scripts.start:prod="./dist/app"
```

```ts [src/main.ts (nest new가 쓴 그대로)]
import { NestFactory } from '@nestjs/core';
import { AppModule, ObserveInstrument } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, {
    instrument: ObserveInstrument,
  });
  await app.listen(process.env.PORT ?? 3000);
}
await bootstrap();
```

새로 만든 `nest new my-app`(`@nestjs/cli` 12.0.15. NestJS 12.6.3, `@nestjs/observe` 0.3.30, TypeScript 6.0.3이 설치됨)에서 `PATH`에 `cargo`도 `rustc`도 없는 상태로(macOS arm64, Apple M5, 2026-12-14) 실행하면, `check`가 빌드할 수 있는지 알려 주고 빌드는 `dist/app`을 씁니다. cargo는 실행되지 않으며, `npm run build`는 0.72초 걸렸습니다. 0.2.0으로 배포하기 전에 이 저장소의 `main`(`4c64be3`)을 패키징해 로컬 레지스트리에서 설치해 실행했습니다.

```bash
$ npx nest-ultrafast check
nest-ultrafast: /path/to/my-app is supported (2 modules, 1 controller, 1 provider, 1 route; packages: @nestjs/observe); `nest-ultrafast build` builds it
$ npm run build
nest-ultrafast: built /path/to/my-app/dist/app (engine /path/to/my-app/node_modules/@nest-ultrafast/darwin-arm64/bin/nest-ultrafast-engine, 2390 bytes of program)
```

`check`는 아무것도 빌드하지 않고 엔진도 필요 없습니다. [검사, 타깃, Docker](./deployment#check-without-building)를 참고하세요.

## 바이너리 실행 {#run-the-binary}

실행 파일은 그 자체로 완결되며(여기서는 2,860,192바이트) Node.js도 `node_modules`도 필요 없습니다. 포트는 앱 코드가 읽는 방식(`process.env.PORT ?? 3000`) 그대로 읽습니다.

```bash
$ PORT=3000 npm run start:prod
nest-ultrafast: LOG [ObserveAgentWorker] Observe is installed but not connected yet: appKey and appSecret are still the placeholders from nest new, so no telemetry is sent. Run npx @nestjs/observe link in this project to connect it, or see what this app will look like first: https://www.observe-demo.nestjs.com/dashboard
nest-ultrafast: listening on port 3000
```

```bash
$ curl -i http://localhost:3000/
HTTP/1.1 200 OK
X-Powered-By: Express
Content-Type: text/html; charset=utf-8
Content-Length: 12
Etag: W/"c-Lve95gjOVATpfV8EL5X4nxwjKHE"

Hello World!
```

헤더는 Express의 것(`X-Powered-By`, weak `ETag`, `res.send`가 고르는 content type)입니다(위에서는 `Date`를 뺐습니다). `ObserveAgentWorker` 줄은 같은 앱에서 실제 Nest가 출력하는 안내문이며, 바이너리는 이를 stderr에 씁니다. [`@nestjs/observe`](./packages#nestjs-observe)는 연결되지 않은 상태로만 실행됩니다. nest-ultrafast는 텔레메트리를 보내지 않으므로, `npx @nestjs/observe link`가 `.env`에 써 넣을 키(`OBSERVE_APP_KEY`, `OBSERVE_APP_SECRET`)가 있으면 바이너리는 시작할 때 종료 상태 1로 멈추고, 소스에 쓴 키는 빌드를 실패시킵니다.

같은 앱에 [`@nestjs/config`](./packages#nestjs-config)를 더하자(`ConfigModule.forRoot({ isGlobal: true })`와 `PORT=3458`이 든 `.env`), `check`는 `3 modules, 1 controller, 1 provider, 1 route; packages: @nestjs/observe, @nestjs/config`를 보고했고, 바이너리와 실제 Nest 모두 3458번 포트에서 대기했습니다. 바이너리는 Nest처럼 시작할 때 작업 디렉터리의 `.env`를 읽습니다.

::: tip 힌트
`--emit`은 빌드하지 않고 IR과 lowering된 프로그램(LIR)을 출력하므로 각 단계의 결과를 볼 수 있습니다. `--native`와 함께 쓰면 IR과 생성된 Rust 코드를 출력합니다.
:::

## 내 애플리케이션 빌드 {#your-own-application}

애플리케이션의 `tsconfig.json`이 있는 디렉터리에서 CLI를 실행하거나, `--app`으로 그 디렉터리를 지정합니다.

```bash
npx nest-ultrafast check                                  # supported or not, builds nothing
npx nest-ultrafast build                                  # dist/app
npx nest-ultrafast build --emit                           # IR + LIR, no build
npx nest-ultrafast build --target linux-x64-musl          # a Linux binary, from another platform's engine
npx nest-ultrafast build --app path/to/your-app --out path/to/output
```

| 옵션 | 의미 |
| --- | --- |
| `--app <APP>` | 애플리케이션 루트, `tsconfig.json`이 있는 디렉터리(기본값 `.`) |
| `--out <OUT>` | 실행 파일을 둘 위치(기본값 `<app>/dist/app`) |
| `--target <PLATFORM>` | 다른 플랫폼용으로, 그 플랫폼의 미리 빌드한 엔진으로 빌드([`--target`](./deployment#build-for-another-platform)). `--native`와 함께 쓸 수 없음 |
| `--emit` | IR과 lowering된 프로그램(LIR)을 출력하고 빌드하지 않음. `--native`와 함께면 IR과 생성된 Rust 코드 |
| `--native` | 프로그램을 미리 빌드한 엔진에 붙이는 대신 Rust를 생성해 cargo로 컴파일(Rust 툴체인과 [체크아웃](#from-source) 필요) |
| `--debug` | `--native`와 함께: 생성된 크레이트를 `--release` 없이 빌드(더 빨리 컴파일됨) |
| `--engine` | 폐기 예정: 엔진 모드가 기본입니다. 기존 스크립트가 계속 동작하도록 받아들이며, `--native`나 `--debug`와 함께 쓸 수 없음 |

`nest-ultrafast check`는 `--app`과, 0.3.0부터 `--json`을 받습니다. `--json`은 결과를 같은 종료 상태로 stdout에 JSON 문서 하나로 출력하므로 스크립트와 CI에서 읽기 좋습니다.

```bash
$ ./target/debug/nest-ultrafast check --json --app difftest/apps/bootstrap
{"status":"supported","modules":3,"controllers":8,"providers":3,"routes":26,"packages":[]}
```

지원하지 않는 앱은 `"status":"unsupported"`, 단계, 위치가 표시된 모든 진단을 줍니다. [기계가 읽는 출력](./diagnostics#machine-readable-output)을 참고하세요. 프로젝트는 `nest build`와 같은 방식으로 읽습니다. `tsconfig.build.json`(없으면 `tsconfig.json`)과, `nest-cli.json`의 `sourceRoot`, `entryFile`(기본값 `src`, `main`)을 사용하며, 0.3.0부터는 `tsConfigPath`, 솔루션 형태 tsconfig, 빌드 출력에서 거꾸로 찾는 엔트리, Nest 모노레포 프로젝트도 읽습니다([`NU0008`](./diagnostics#nu0008)). 타입 검사는 nest-ultrafast 자체의 TypeScript 6.0.3으로 합니다. 0.3.0부터는 TypeScript 5를 설치한 앱의 tsconfig를 TypeScript 5의 기본값과 규칙으로 읽으므로, 앱 자체의 `tsc`가 통과하는 앱은 [`NU0000`](./diagnostics#nu0000)을 지납니다(0.2.1에서는 거기서 멈출 수 있었습니다).

`main.ts`는 실제 앱이 쓰는 방식대로 써도 됩니다(0.3.0부터). `const` 화살표 함수이거나 import한 부트스트랩, `process.exit()`로 끝나는 `bootstrap().catch()`, 리터럴과 `process.env`의 `const`, `process.env`나 `ConfigService`에서 읽는 포트와 호스트, `app.get()`, Nest의 `Logger`, `useLogger()`, `app.enableCors()`입니다. 0.18.0(M23)부터는 함수 없이 파일의 최상위에 `const app = await NestFactory.create(AppModule)`을 써도 됩니다. 전체 목록과 아직 진단으로 남는 것은 [`NU0006`](./diagnostics#nu0006)에 있습니다.

설치된 CLI는 프론트엔드를 `nest-ultrafast` 패키지에서, 엔진을 자기 옆, 즉 `@nest-ultrafast/<platform>`에서 찾으며, 두 패키지의 버전이 같아야 합니다. 체크아웃에서 빌드한 CLI는 그 체크아웃의 `frontend/index.mjs`, 엔진 `target/release/nest-ultrafast-engine`, 그리고 `--native`일 때 `crates/nest-ultrafast-runtime`을 찾습니다. 다른 위치를 쓰려면 `NEST_ULTRAFAST_FRONTEND`, `NEST_ULTRAFAST_ENGINE`, `NEST_ULTRAFAST_RUNTIME`을 설정하세요. 체크아웃에서 `--target`은 `cargo build --release -p nest-ultrafast-engine --target <triple>`이 쓰는 `target/<rust triple>/release/nest-ultrafast-engine`을 씁니다. 엔진이 없거나, 다른 LIR 버전의 엔진이거나, 엔진이 아닌 파일이면 무엇이 문제이고 어떻게 고치는지 밝히는 메시지와 함께 빌드가 실패하며, 몰래 cargo로 대신 빌드하지 않습니다.

## Nest 개발자를 위해 {#for-nest-developers}

**빌드가 읽는 것.** `nest build`가 읽는 것과 같은 프로젝트([위](#your-own-application)에서처럼 고름, [`NU0008`](./diagnostics#nu0008))와, `nest start`가 실행할 엔트리입니다. 먼저 전체 타입 검사를 하며, `tsc`가 거부하는 프로그램은 `NU0000`입니다. 데코레이터와 `NestFactory`는 이름이 아니라 그 심볼이 선언된 곳으로 알아보므로, `import { Get as Read }`도 동작하고 `Get`이라는 이름의 로컬 함수를 Nest의 것으로 착각하지도 않습니다.

**그대로인 것.** 소스 파일, `package.json`, `tsconfig`. 포트는 같은 표현식에서 옵니다(`app.listen(3000)`, `process.env.PORT ?? 3000`, 또는 0.3.0부터 `app.get(ConfigService).get('PORT')`). `@nestjs/config`를 쓰면 바이너리는 시작할 때 작업 디렉터리에서 같은 `.env` 파일을 읽습니다. 응답에는 Express가 보내는 헤더(`X-Powered-By: Express`, 약한 `ETag`, `304`)가, 0.18.0(M23)부터는 `new FastifyAdapter()`를 쓰는 애플리케이션이라면 Fastify가 보내는 헤더가 붙고, 오류는 Nest의 JSON 본문입니다.

**바뀌는 것.** 결과물은 `dist/main.js` 대신 `dist/app`이고, 실행하는 데 Node.js도 `node_modules`도 필요 없습니다. 지원하는 부분 집합 밖의 코드는 실행 중의 뜻밖의 일이 아니라 빌드 오류입니다. Nest의 시작 로그는 재현하지 않습니다(대신 바이너리가 stderr에 `nest-ultrafast: listening on port N`을 쓰며, Node가 아무것도 쓰지 않는 `logger: false`에서도 씁니다). 지원하는 기능이 쓰는 Nest 로거 줄, 예컨대 예외의 오류와 `@nestjs/observe`의 알림, 그리고 0.3.0부터 앱 자체의 `Logger` 줄(M10부터는 프로바이더의 줄도)은 `nest-ultrafast: LEVEL [Context] message` 형태로 stderr에 나갑니다. 앱의 `console.*` 출력은 Node에서처럼 재현합니다.

**빌드가 실패할 때.** 각 진단은 구문과 그 위치를 알려 줍니다. [진단 코드 레퍼런스](./diagnostics)는 코드마다 대신 지원하는 것을 적어 둡니다. 번역돼야 한다고 생각하는 것이 있으면 진단과 최소한의 앱을 담아 [이슈](https://github.com/junjuny0227/nest-ultrafast/issues)를 열어 주세요.

**TypeScript 버전**(0.3.0부터). 설치된 TypeScript가 tsconfig를 읽는 방식을 정합니다. 5.x면 TypeScript 5의 기본값과 규칙(`strict`, `types`, `esModuleInterop`, 모듈 해석, 추론된 `rootDir`, TypeScript 6의 지원 중단 없음)으로, 6.x, 7.x이거나 설치되지 않았으면 TypeScript 6의 것으로 읽습니다. 어떤 컴파일러 옵션으로도 끌 수 없는 것, 즉 5와 6 사이 TypeScript 체커의 변경은 오류로 남으며, 그 help는 설치된 TypeScript를 밝힙니다(실제 앱 코퍼스의 앱 하나, dyrectorio에 그런 오류가 하나 있습니다). TypeScript 4를 쓰는 앱은 TypeScript 6의 규칙을 받습니다. 코퍼스의 어떤 앱도 TypeScript 4를 설치하지 않고, 표를 증명할 TypeScript 4 컴파일러도 없으며, TypeScript 4의 기본 target인 ES3는 TypeScript 6에서 설정할 수 없기 때문입니다([자세히](./diagnostics#nu0000)).

## 네이티브 빌드 {#the-native-build}

`--native`는 M7 이전의 모든 빌드와 같은 방식으로 애플리케이션을 빌드합니다. lowering된 프로그램을 Rust로 출력해 `<app>/.nest-ultrafast/`(자체 `target/` 포함. CI처럼 `NEST_ULTRAFAST_CARGO_TARGET_DIR`를 설정하면 모든 네이티브 빌드가 하나를 함께 씀)에 쓰고, 런타임 크레이트에 대해 cargo로 컴파일합니다. Rust 툴체인과 런타임 소스가 필요한데, npm 패키지에는 런타임 소스가 없습니다. 그래서 npm으로 설치한 CLI에서 `--native`를 쓰면, `--native` 없이 빌드하거나 [체크아웃](#from-source)에서 빌드하라는 메시지와 함께 멈춥니다.

```bash
./target/debug/nest-ultrafast build --native --app difftest/apps/hello-world
./target/debug/nest-ultrafast build --native --debug --app difftest/apps/hello-world   # without optimizations
```

결과물은 같은 `<app>/dist/app`이고, 같은 방식으로 실행하며, 똑같이 응답합니다. 차등 테스트 앱 103개 모두가 두 모드에서 실제 Nest와 일치합니다(`main`에 있는 M24의 `1c5f27a` 기준). 두 빌드는 하나의 lowering에서 나오므로 lowering이 표현하지 못하는 것은 어느 쪽에서든 [`NU0011`](./diagnostics#nu0011)로 실패하며, 한쪽이 다른 쪽으로 대신 넘어가는 일은 없습니다.

**언제 쓰나.** [2026-12-13 벤치마크](./benchmarks#history-the-2026-12-13-run-without-a-database)(데이터베이스 없는 앱)에서 네이티브 바이너리는 더 작았고(2.65~2.70 MiB 대비 1.35~1.60 MiB), 메모리를 절반 정도만 썼으며(유휴 시 6.5~7.1 MiB 대비 3.0~3.3 MiB), 1.6~3.0 ms 더 빨리 준비됐습니다. 엔진은 초당 처리한 요청이 네이티브 빌드보다 0~14% 적었고, 요청당 애플리케이션 코드가 가장 많은 라우트에서 차이가 가장 컸습니다. 대가는 Rust 툴체인과 앱마다의 cargo 빌드입니다. 엔진 빌드가 0.5초 남짓인 데 비해, 처음에는 7.7~9.3초, 변경 뒤에는 0.9~1.6초가 걸립니다. Prisma를 호출하는 앱은 Prisma의 쿼리 컴파일러 crate도 컴파일합니다. `hello-world`의 생성된 프로젝트를 콜드 릴리스 빌드하면 그것 없이 18초, 그것과 함께 65초였습니다(Apple M5, 다른 빌드가 함께 돌던 상태, `1cd787d`). M16b부터는 file-type의 감지기도 마찬가지입니다(`file-type` 기능, `FileTypeValidator`가 파일의 바이트를 읽는 앱에서만 켜짐).

## 소스에서 빌드 {#from-source}

기여자와 `--native`를 위한 방법입니다. 저장소를 클론하고, Node 쪽 의존성(프론트엔드용 TypeScript 6.0.3과 테스트 애플리케이션용 NestJS)을 설치한 뒤 CLI와 엔진을 빌드합니다. 이때 한 번 **Rust 1.89** 이상(워크스페이스의 `rust-version`이며, M14의 Prisma 쿼리 컴파일러 때문에 1.88에서 올라갔고, CI에서 확인합니다)이 필요합니다.

```bash
git clone https://github.com/junjuny0227/nest-ultrafast.git
cd nest-ultrafast
npm ci                                                    # TypeScript 6.0.3 for the frontend, NestJS for the difftest apps
cargo build --locked -p nest-ultrafast-cli                # ./target/debug/nest-ultrafast
cargo build --release --locked -p nest-ultrafast-engine   # ./target/release/nest-ultrafast-engine
```

```bash
$ ./target/debug/nest-ultrafast --version
nest-ultrafast 0.18.0
```

엔진 빌드는 런타임을 릴리스 모드로 한 번 컴파일합니다. 그 뒤로 모든 애플리케이션은 엔진의 복사본에 자기 프로그램을 붙여 빌드됩니다.

```bash
$ ./target/debug/nest-ultrafast build --app difftest/apps/hello-world
nest-ultrafast: built /path/to/nest-ultrafast/difftest/apps/hello-world/dist/app (engine /path/to/nest-ultrafast/target/release/nest-ultrafast-engine, 8250 bytes of program)
$ PORT=3000 ./difftest/apps/hello-world/dist/app
nest-ultrafast: listening on port 3000
```

```bash
$ curl localhost:3000/        # Hello World!
$ curl localhost:3000/info    # {"10":"integer keys come first in JavaScript","name":"nest-ultrafast","version":1,"ratio":0.5,"tags":["rust","nest"],"nested":{"ok":true,"nothing":null}}
```

## 빌드가 실패할 때 {#when-the-build-fails}

nest-ultrafast가 번역할 수 없는 것을 사용하는 애플리케이션은 어느 모드에서도 바이너리를 얻지 못합니다. 빌드는(그리고 `check`도 글자 그대로 똑같이) 문제마다 rustc 형식의 진단을 하나씩 출력하고 상태 코드 1로 종료합니다. 다음은 테스트 픽스처 `crates/nest-ultrafast-cli/tests/fixtures/unsupported`를 실제로 빌드했을 때 처음 나오는 진단들입니다(M15, `4582fe2` 기준).

```txt
error[NU0006]: `app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet
  --> src/main.ts:6:3
   = help: the application `NestFactory.create()` returns is a value: functions may take it and return it, and its methods `useGlobalPipes/Guards/Interceptors(new X())`, `enableCors(options)` (options computed at startup too), `setGlobalPrefix(prefix)` (known when the application is built), `enableShutdownHooks(signals)`, `get(Token)`, `useLogger(...)`, `flushLogs()`, `listen(port, host, callback)` and `getUrl()` run where the code calls them
error[NU0004]: `this.cats` is an injected provider: only its methods can be called (`this.cats.method()`)
  --> src/cats.controller.ts:10:12
   = help: M2 translates class fields, method calls on `this` and method calls on injected providers
error[NU0002]: wildcards, optional parts and parameters inside a segment are not supported yet
  --> src/cats.controller.ts:13:8
   = help: M1 translates literal segments and whole-segment parameters such as `:id`
```

프론트엔드는 첫 문제에서 멈추지 않으므로 한 번의 실행으로 찾을 수 있는 문제를 최대한 보고합니다. 각 코드는 [진단 코드](./diagnostics)에서 설명하고, [개요](./overview/controllers) 페이지들은 Nest의 구성 요소별로 무엇이 번역되고 무엇이 빌드를 실패시키는지 정리합니다.

::: warning 주의
대부분의 메시지는 "not supported yet"으로 끝납니다. 이는 현재 마일스톤의 빈 곳이라는 뜻이지, 그 구문을 거부한다는 뜻이 아닙니다. 다음 계획은 [로드맵](./roadmap)에서 확인하세요.
:::
