---
title: 패키지
description: nest-ultrafast가 지원하는 공식 NestJS 패키지, 테스트한 버전 범위, 번역되는 범위, 그리고 패키지를 추가하는 방법.
---

# 패키지

M5부터 공식 패키지를 하나씩, 각자의 모듈로 지원합니다. 현재 열아홉 개를 지원합니다. 그중 두 개는 M9에서(0.2.0부터), `@nestjs/swagger`의 데코레이터는 M10에서(0.4.0부터), `@nestjs/jwt`와 `@nestjs/passport`는 M11에서(0.5.0부터), Postgres를 쓰는 `@nestjs/typeorm`은 M13에서(0.7.0부터), Prisma 7의 `@prisma/client`는 M14에서(0.8.0부터), 부트스트랩이 `app.use()`로 붙이는 Express 미들웨어 패키지 helmet과 cookie-parser는 M15에서(0.9.0부터), `@nestjs/swagger`의 `SwaggerModule.setup()`과 `@nestjs/platform-express`를 통한 multer 파일 업로드는 M16에서(0.10.0부터), `@nestjs/schedule`과 `@nestjs/throttler`는 M17에서(0.12.0부터) 추가했습니다. 열여섯 번째는 M17b에서(0.14.0부터) 더한, 애플리케이션이 직접 가져오는 [`cron`](#cron)과 그것이 돌려주는 luxon `DateTime`입니다. 나머지 셋은 0.17.0부터 지원하는 [`zod`](#zod-and-valibot)와 [`valibot`](#zod-and-valibot)(M21), [`hbs`](#hbs)(M22)입니다. 0.18.0(M23)부터는 [`@nestjs/platform-fastify`](#nestjs-platform-fastify)로 Fastify 위에서도 실행됩니다. 스무 번째 패키지가 아니라 HTTP 어댑터입니다. `main`에서는(M24, 아직 배포하지 않음) [`@nestjs/websockets`](#gateways)의 게이트웨이도 Socket.IO나 ws 위에서 실행됩니다. Node의 내장 모듈은 npm 패키지가 아닙니다. M12가 재현하는 `node:crypto`, `Buffer`, `node:path`, `URL`은 [JavaScript 표준 라이브러리](./compatibility#standard-library)와 함께 정리해 두었습니다.

| 패키지 | 버전 | 함께 실행되는 것(확인함) |
| --- | --- | --- |
| `@nestjs/serve-static` | `>=12.1.1 <13.0.0` | `express` `>=5.2.1 <6.0.0`(코어와 같음), `serve-static` `>=2.2.1 <3.0.0`, `send` `>=1.2.1 <2.0.0`, `mime-types` 3.0.2와 `mime-db` 1.54.0은 정확히 그 버전 |
| `@nestjs/cache-manager` | `>=12.0.5 <13.0.0` | `cache-manager` `>=7.2.9 <8.0.0`, `keyv` `>=5.6.0 <6.0.0` |
| `@nestjs/event-emitter` | `>=12.0.3 <13.0.0` | `eventemitter2` `>=6.4.9 <7.0.0` |
| `@nestjs/config` | `>=12.1.1 <13.0.0` | `dotenv` `>=18.0.3 <19.0.0`, `es-toolkit` `>=1.53.1 <2.0.0` |
| `@nestjs/observe` | `>=0.3.30 <0.4.0` | 보내는 것 없음: 연결되지 않은 상태로 재현 |
| `@nestjs/swagger` | `>=12.1.2 <13.0.0`(M16부터, 전에는 `>=12.1.3`) | 실행 시에는 없음: 데코레이터는 메타데이터만 기록하고, M16부터 빌드가 설치된 패키지를 실행해 `SwaggerModule.setup()`이 제공하는 것을 swagger-ui-dist의 파일까지 계산합니다 |
| `@nestjs/jwt` | `>=12.0.5 <13.0.0` | `jsonwebtoken` `>=9.0.2 <10.0.0`, `ms` `>=2.1.3 <3.0.0`(jws와 jwa는 jsonwebtoken 자신의 범위를 따름) |
| `@nestjs/passport` | `>=12.0.2 <13.0.0` | `passport` `>=0.7.0 <0.8.0`. 전략 `passport-jwt` `>=4.0.1 <5.0.0`(`jsonwebtoken` `>=9.0.2 <10.0.0`, `passport-strategy` `>=1.0.0 <2.0.0`)과 `passport-local` `>=1.0.0 <2.0.0`(`passport-strategy` `>=1.0.0 <2.0.0`) |
| `@nestjs/typeorm` | `>=12.0.3 <13.0.0` | `typeorm` `>=0.3.31 <0.4.0` 또는 `>=1.1.3 <2.0.0`(둘이 다른 곳에서 바이너리는 설치된 메이저를 따름), `pg` `>=8.21.0 <9.0.0`(바이너리가 node-pg 8.23.1처럼 Postgres와 직접 통신) |
| `@prisma/client` | 정확히 `7.10.1` | `prisma`와 생성된 클라이언트도 정확히 7.10.1(`clientVersion` 7.10.1, 엔진 `d1b3f37`), `@prisma/adapter-pg` 정확히 7.10.1, `pg` `>=8.21.0 <9.0.0`(바이너리가 Prisma의 쿼리 컴파일러를 실행하고, adapter-pg와 node-pg처럼 Postgres와 직접 통신) |
| `helmet` | `>=8.0.0 <9.0.0` | 실행 시에는 없음: 빌드가 설치된 helmet을 애플리케이션의 옵션으로 실행하고, 바이너리는 그것이 설정하는 헤더를 재생합니다(M15, 0.9.0부터) |
| `cookie-parser` | `>=1.4.7 <2.0.0` | `cookie` `>=0.7.2 <0.8.0`, `cookie-signature` `>=1.0.6 <1.1.0`(포팅, M15, 0.9.0부터) |
| `@nestjs/platform-express`를 통한 multer | `>=12.5.0 <13.0.0`(M18부터 Nest 코어는 12.0.0부터지만, 그 아래에서는 거부) | `multer` `>=2.5.0 <3.0.0`, `busboy` `>=1.6.0 <2.0.0`, `streamsearch` `>=1.1.0 <2.0.0`, `append-field` `>=1.0.0 <2.0.0`, `type-is` `>=1.6.18 <2.0.0`, `media-typer` `>=0.3.0 <0.4.0`(포팅, M16, 0.10.0부터). `FileTypeValidator`가 파일의 바이트를 읽을 때(M16b)는 `file-type` 정확히 22.3.0과 `strtok3` `>=10.8.0 <11.0.0`, `token-types` `>=6.2.0 <7.0.0`, `@borewit/text-codec` `>=0.2.3 <0.3.0`, `@tokenizer/inflate` `>=0.6.1 <0.7.0`, `uint8array-extras` `>=1.6.0 <2.0.0`(포팅) |
| `@nestjs/schedule` | `>=12.0.0 <13.0.0` | `cron` 정확히 4.4.0(모든 12.x 릴리스가 고정. 0.14.0(M17b)부터는 애플리케이션이 override로 강제할 수 있는 4.4.1과 4.4.2도), `luxon` `>=3.7.0 <4.0.0`(포팅), 그리고 바이너리에 넣은 오라클 Node의 ICU와 같은 IANA 시간대 데이터베이스 2026e(M17, 0.12.0부터) |
| [`cron`](#cron), 애플리케이션이 가져오는 것 | 정확히 `4.4.0`, `4.4.1`, `4.4.2` | `luxon` `>=3.7.0 <4.0.0`, cron이 불러오는 복사본. cron이 돌려주는 `DateTime`만(M17b, 0.14.0부터) |
| `@nestjs/throttler` | `>=6.6.0 <7.0.0` | 그 밖에는 없음: 가드, 메모리 저장소, IP 정규화를 설치된 릴리스대로 재현(M17, 0.12.0부터) |
| [`zod`](#zod-and-valibot) | `>=4.6.7 <5.0.0` | 그 밖에는 없음: 스키마는 빌드 때 읽고 런타임의 이식으로 검증(M21, 0.17.0부터) |
| [`valibot`](#zod-and-valibot) | `>=1.5.0 <2.0.0` | 그 밖에는 없음: zod와 같음(M21, 0.17.0부터) |
| [`hbs`](#hbs) | `>=4.1.1 <5.0.0` | `handlebars` `>=4.7.6 <5.0.0`. 그 파서가 빌드 때 뷰를 검사하고, 렌더링은 런타임의 이식이 합니다(M22, 0.17.0부터) |
| [`@nestjs/platform-fastify`](#nestjs-platform-fastify) | `>=12.6.2 <13.0.0`. `@nestjs/core`와 `@nestjs/common`도 `>=12.6.2` | `fastify` `>=5.12.8 <6.0.0`, `find-my-way` `>=9.10.2 <10.0.0`, `secure-json-parse` `>=4.1.1 <5.0.0`, `fast-querystring` `>=1.1.2 <2.0.0`; 정적 파일에는 `@fastify/static` `>=10.1.10 <11.0.0`와 `@fastify/send` `>=4.2.1 <5.0.0`, `mime` 3.0.0; 뷰에는 `@fastify/view` 10, 11, 12와 `handlebars` `>=4.7.6 <5.0.0` (이식; M23, 0.18.0부터) |
| [`@nestjs/websockets`](#gateways) | `>=12.5.0 <13.0.0`, `@nestjs/core`와 같은 버전 | `@nestjs/platform-socket.io`와 `socket.io` `>=4.8.4 <4.9.0`, `engine.io` `>=6.6.13 <6.7.0`, `socket.io-parser` `>=4.2.7 <4.3.0`, `socket.io-adapter` `>=2.5.5 <2.6.0`, 또는 `@nestjs/platform-ws`와 `ws` `>=8.22.1 <9.0.0` (이식; M24, `main`에 있음) |

그 밖의 패키지는 사용하는 곳에서 [`NU0005`](./diagnostics#nu0005)로 빌드를 실패시킵니다. Prisma 7과 다른 엔진으로 도는 Prisma 6.x와 5.x는 설치된 버전을 밝히는 [`NU0010`](./diagnostics#nu0010)으로 실패합니다.

## 버전 정책 {#version-policy}

**테스트한 버전부터 다음 메이저 전까지**(오너 결정. 0.2.1부터). 패키지 지원은 한 버전을 기준으로 작성하고 차등 테스트합니다. 그 버전이 범위의 하한이고, 범위는 다음 메이저 전까지(포함하지 않음)입니다. 0.x 패키지는 semver상 0.x의 마이너가 호환성을 깰 수 있으므로 다음 마이너 전까지입니다. 지원이 실행하고 재현하는 패키지도 Node가 로드하는 곳에서 찾아 같은 방식으로 확인하며, [Nest 코어](./compatibility#what-the-behavior-is-compared-against)(0.13.0(M18)부터 `>=12.0.0 <13.0.0`. 0.10.0부터 0.12.0까지는 `>=12.5.0`, 0.9.0은 `>=12.6.2`)도 마찬가지입니다. 하한보다 낮은 버전은 비교한 적이 없고, 다음 메이저는 호환성을 깨는 변경을 알리는 곳입니다. 둘 다, 그리고 모든 프리릴리스(`13.0.0-beta.1`)는 다르게 응답할 수도 있는 바이너리를 만드는 대신 패키지를 사용하는 곳에서 [`NU0010`](./diagnostics#nu0010)으로 빌드를 실패시킵니다.

```txt
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0
  --> src/app.module.ts:9:5
   = help: nest-ultrafast supports @nestjs/serve-static >=12.1.1 <13.0.0, @nestjs/cache-manager >=12.0.5 <13.0.0, @nestjs/event-emitter >=12.0.3 <13.0.0, @nestjs/observe >=0.3.30 <0.4.0, @nestjs/config >=12.1.1 <13.0.0, @nestjs/swagger >=12.1.2 <13.0.0, @nestjs/jwt >=12.0.5 <13.0.0, @nestjs/passport >=12.0.2 <13.0.0, @nestjs/typeorm >=12.0.3 <13.0.0, typeorm >=0.3.31 <0.4.0 or >=1.1.3 <2.0.0, @prisma/client 7.10.1, @nestjs/platform-express >=12.5.0 <13.0.0, @nestjs/throttler >=6.6.0 <7.0.0, @nestjs/schedule >=12.0.0 <13.0.0
```

(테스트 픽스처 `unsupported-packages`에서 설치된 `@nestjs/serve-static`을 12.0.0으로 바꿔 `6ddc6c5`에서 실행한 출력입니다. help 줄은 `8edcd0e`의 프론트엔드가 쓰는 그대로입니다.)

**범위 안의 새 버전은 매일 차등 테스트합니다.** [drift 워크플로](./verification#the-drift-workflow)가 lockfile 없이 모든 범위의 최신 버전을 설치하고 두 빌드 모드로 차등 테스트를 실행합니다. 다르게 응답하는 릴리스가 나오면 그날 워크플로가 실패합니다. 그러면 새 동작을 지원하거나, 그 릴리스 아래로 상한을 낮춥니다.

**M16의 하한: Nest 12.5.0과 `@nestjs/swagger` 12.1.2.** e-invoice-eu가 설치하는 릴리스입니다(Nest 코어의 하한은 M18에서 12.0.0으로 내려갔습니다, 아래). 범위 안의 릴리스가 서브셋 애플리케이션의 동작을 바꿨다면 그 수정 버전과 함께 적어 둡니다(`frontend/lib/versions.mjs`의 `FIXED_IN`). 바이너리는 수정한 릴리스처럼 동작하고, 그보다 오래된 릴리스가 설치돼 있으면 다르게 응답하는 형태마다 두 버전을 짚는 위치 표시 진단이 됩니다. 거부하는 것은 둘입니다. `@nestjs/core` 12.6.1 전에서 `/`로 끝나는 `app.setGlobalPrefix()`의 `exclude` 항목, `@nestjs/swagger` 12.1.3 전에서 throw하는 `getSchemaPath()`/`refs()` 인자입니다. `@nestjs/platform-express` 12.6.1·12.7.0과 `@nestjs/common` 12.7.0의 multer 차이는 설치된 릴리스대로 재현하고, Swagger 가드의 메서드 검사는 빌드할 때 설치된 릴리스에서 읽습니다. drift 워크플로의 **`floor` 작업**은 매일 하한 릴리스에서 차등 테스트 전체를 두 모드로 실행합니다. 수정 전 릴리스 때문에만 거부된 앱은 이름을 밝혀 빼므로, 그 밖의 차이는 모두 작업을 실패시킵니다(M16의 하한에서 `0c6aa64` 기준 모드마다 앱 53개 4,327/4,327, `bootstrap`은 끝 슬래시 항목 때문에 거부).

**12.0.0부터의 Nest 코어**(M18, 0.13.0부터. 테스트한 릴리스 아래의 12.x 메이저 전체를 다루자는 2026-12-18 오너의 요청). `@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express`를 12.0.0부터, express를 5.2.1(`@nestjs/platform-express`가 12.2.0 전에 고정하는 버전)부터 받아들이며, 규칙은 같습니다. 12.5.0 전의 17개 릴리스(12.0.0~12.4.2)의 `dist`를 diff했고, 서브셋 애플리케이션이 닿을 수 있는 변경마다 그 수정의 양쪽에서 실제 Nest로 probe했습니다. 이것들은 Nest가 로드하는 패키지로부터 빌드가 계산하는 스위치 15개로 설치된 릴리스대로 재현합니다(`MODELLED_IN`). 앞에 슬래시 없는 접두사 아래의 Nest 404(platform-express 12.0.2)와 제외 경로의 404(core와 platform-express 12.1.3), 예외 본문의 `errorCode`(common과 core 12.0.2), `ParseUUIDPipe`의 패턴(common 12.0.2, 12.0.3), `Logger`(common 12.1.1, 12.2.0), `ValidationPipe`의 falsy `constructor` 키와 배열 본문(common 12.2.0), Express 5.2.1의 `redirect()`와 `send()`(express 5.3.0), Nest의 응답 전에 설정된 `Content-Type` 검사(platform-express 12.1.2, 12.2.0), 프로퍼티 주입이 있는 훅 순서(core 12.4.1), 버퍼 로그 줄을 비우는 시점(core 12.1.1, 12.1.3). 두 릴리스를 지목하며 거부하는 것(`FIXED_IN`): platform-express와 common 12.5.0 아래의 파일 업로드(multer 2.2~2.4와 예전 파일 파이프는 그 자체로 별도 포팅이 됨), common 12.1.2 아래의 `ParseUUIDPipe` `version` 1, 2, 6, 8과 `'all'`, 애플리케이션이 로그 레벨을 설정할 때 12.1.1 아래에서 바이너리가 구별할 수 없는 `Logger`들([표](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix)). `floor` 작업은 `@nestjs/core` 12.0.1, `@nestjs/common` 12.0.0, `@nestjs/platform-express` 12.0.1, express 5.2.1을 고정합니다. 12.0.0의 core와 어댑터는 `@nestjs/*` ^11 peer를 선언해서 `--legacy-peer-deps` 없이는 설치되지 않고, 12.0.1은 같은 JavaScript를 실행합니다. 수정 전 릴리스 때문에 거부되는 앱 외에, common 12.1.2 아래에서는 `params-uuid`(그 옵션이 예전 타입에 없음)를, 12.2.0 아래에서는 `caught-errors`(요청 하나가 실행 중에 거부됨)를 이름을 밝혀 뺍니다. `5a21bc4`에서 두 모드로 로컬에서 측정했을 때 그 밖에 다른 것은 없었습니다. 여전히 다른 것은 [알려진 차이](./compatibility#behavior-that-is-not-reproduced)에 있습니다.

**Express가 실행하는 것도 검사합니다**(M15부터). 부트스트랩이 애플리케이션의 설정, 파서, 정적 파일에 그것을 쓰는 곳입니다. body-parser `>=2.4.0 <3.0.0`(bytes `>=3.1.2 <4.0.0`, raw-body `>=3.0.2 <4.0.0`, qs `>=6.17.2 <7.0.0`), proxy-addr `>=2.0.8 <3.0.0`(forwarded `>=0.2.0 <0.3.0`, ipaddr.js `>=1.9.1 <2.0.0`), 그리고 serve-static과 send는 `@nestjs/serve-static`과 같습니다. 그래서 lockfile이 오래된 Nest 12.0~12.4 애플리케이션은 Nest 검사를 통과하고도 여기서 위치가 표시된 [`NU0006`](./diagnostics#nu0006)으로 멈출 수 있습니다(`express runs body-parser 2.3.0, which nest-ultrafast does not reproduce: it supports body-parser >=2.4.0 <3.0.0`. 실제 앱 코퍼스의 네 앱이 body-parser 2.3.0이나 qs 6.16.1, 6.17.1을 유지합니다). 그 패키지를 `npm update`하면 해결됩니다.

**정확히 고정한 두 개: `mime-types` 3.0.2와 `mime-db` 1.54.0.** 런타임의 Content-Type 표가 이 둘에서 생성되고, 새 `mime-db`는 차등 테스트가 요청하지 않는 확장자의 타입을 바꿉니다. 그래서 다른 버전은 옛 타입으로 응답하는 대신 빌드를 실패시킵니다(drift 워크플로도 릴리스 당일 실패합니다). 갱신은 표를 다시 생성하고 고정 버전을 옮기는 것입니다.

**Prisma의 정확한 고정: `@prisma/client`, `prisma`, `@prisma/adapter-pg` 7.10.1**(M14부터). 바이너리는 7.10.1 클라이언트가 싣는 엔진 하나(`d1b3f37`)의 쿼리 컴파일러와 그 클라이언트 TypeScript의 포팅을 링크하고, Prisma는 릴리스마다 자기 엔진을 싣습니다. 그래서 빌드는 생성된 클라이언트의 버전과 엔진 해시도 확인합니다. 더 새로운 7.x는 새 고정을 뜻합니다.

**file-type의 정확한 고정: 22.3.0**(M16b, 0.11.0부터). `FileTypeValidator`가 파일의 바이트를 읽을 때 `@nestjs/common`이 불러오는 file-type은 22.3.0이어야 합니다. mime-db와 같은 이유입니다. file-type은 늘어나는 시그니처 표이고, 마이너마다 감지하는 것이 바뀝니다(22.2.0은 `caf`와 `dff`를 더함). 범위로 받으면 더 새로운 file-type에서 바이너리는 그 버전이 더한 형식에서만 다르게 답하는데, 그런 파일을 올리는 차등 테스트 케이스는 없습니다. 지금은 비용도 없습니다. `ParseFilePipe`를 받아들이는 모든 `@nestjs/common`(12.5.0~12.7.2)이 스스로 file-type 22.3.0을 정확히 고정합니다(M18부터 12.5.0 아래에서는 그 파이프를 거부). 그 고정을 바꾸는 나중 릴리스는 검증기에서 [`NU0010`](./diagnostics#nu0010)으로 빌드를 실패시키고, drift 워크플로도 그날 실패합니다. file-type이 실행하는 것(strtok3, token-types, @borewit/text-codec, @tokenizer/inflate, uint8array-extras)은 보통의 범위입니다. 포팅의 오라클 테스트는 npm 최신 strtok3 10.10.1과 token-types 6.2.1에서도 통과했고, drift 워크플로가 매일 범위 안의 최신 버전으로 실행합니다.

**M17의 하한: `@nestjs/schedule` 12.0.0과 `@nestjs/throttler` 6.6.0**(소유자 결정: schedule은 12.x의 모든 릴리스, throttler는 피어가 Nest 12를 받아들이는 첫 릴리스 6.6.0부터). Nest의 하한과 같은 규칙입니다. 범위 안에서 바뀐 것 중 정확한 스위치 하나로 되는 것은 설치된 릴리스대로 재현합니다. throttler의 기본 tracker(6.7.0부터 IPv6 정규화, 6.8.0부터 NAT64)와 만료된 차단을 푸는 순서(6.8.0)입니다. 더 오래된 릴리스에서 다르게 응답하는 형태는 두 버전을 지목하며 거부합니다. schedule 12.0.2 전의 `initialDelay`, 12.0.3 전의 `waitForCompletion`과 `__proto__`라는 이름의 작업, 12.0.4 전에 `useExisting`으로도 제공되는 작업 클래스, 6.7.1 전에 양수가 아닌 throttler의 `limit`, `ttl`, `blockDuration`입니다([표](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix)). `floor` 작업이 둘 다 고정하며, schedule 앱 네 개와 throttler 앱 세 개를 각 릴리스(schedule 12.0.0, throttler 6.6.0, 6.7.0, 6.7.1)로 바꿔 넣고도 실행해 두 모드에서 일치했습니다. 12.0.0에서 `waitForCompletion` 때문에 거부되는 schedule 앱 두 개는 제외입니다.

**cron의 정확한 릴리스: 4.4.0, 4.4.1, 4.4.2**(4.4.0은 0.12.0, M17부터. 나머지 둘은 0.14.0, M17b부터). `@nestjs/schedule` 12.x는 모두 `cron` 4.4.0을 정확히 선언하고, 런타임은 cron의 파서와 메시지, 다음 실행 시각 탐색을 포팅했으며, 다른 릴리스는 테스트에 없는 표현식에서 이를 바꿀 수 있습니다. 세 패치 릴리스는 DST 변경 앞뒤에서만 다릅니다. 생성한 케이스 350,400개(시간대 12개, 표현식 10개, 2026~2027년의 6시간마다)에서 4.4.0과 4.4.1은 128개, 4.4.1과 4.4.2는 32개가 다릅니다. 포팅에는 수정마다 스위치가 하나씩 있고(4.4.1: 반복되는 시간 뒤로 예약한 작업이 그 시간에도 실행되지 않음, 4.4.2: 남반구의 서머타임 시작 점프에서 매일 작업이 두 번 실행되지 않음), 빌드는 각 작업의 코드가 불러오는 cron 복사본에서 이를 읽습니다. 그래서 override로 `@nestjs/schedule` 아래에 4.4.2를 넣은 애플리케이션(실제 앱 bookorbit처럼)은 4.4.2의 답을 받습니다. 그 밖의 릴리스는 더 오래된 4.x도 세 릴리스를 지목하는 [`NU0010`](./diagnostics#nu0010)으로 빌드를 실패시키고(`cron 4.3.5 is installed; nest-ultrafast supports 4.4.0, 4.4.1, 4.4.2`), 고정을 이 셋 밖으로 옮기는 나중의 `@nestjs/schedule`은 `ScheduleModule.forRoot()`에서 빌드를 실패시키며, 그날 drift 워크플로도 실패합니다. 테스트는 포팅을 Node에서 세 복사본 각각과 비교합니다. 시간대 데이터도 npm 밖에서 같은 방식으로 고정합니다. 바이너리는 오라클 Node의 ICU와 같은 릴리스의 IANA 데이터베이스(2026e. 테스트가 `process.versions.tz`와 비교)를 넣어 쓰고, 다른 릴리스일 수 있는 머신의 zoneinfo는 쓰지 않습니다.

::: warning 0.2.0에서 바뀐 점
0.2.0에서는 `@nestjs/observe`를 뺀 모든 패키지가 정확한 버전 하나에 고정되어 있었고, Nest 자체는 확인하지 않았습니다. 범위로 바뀌면서, 지원하는 패키지나 그 패키지가 실행하는 패키지의 새 패치·마이너 버전(예: lockfile 없이 설치하면 잡힐 `cache-manager`의 `^5.6.0` 아래 `keyv` 5.6.1)은 더 이상 빌드를 실패시키지 않습니다. 반대로 0.2.0이 빌드하던 NestJS 12.0~12.6.1 앱은 이제 `NestFactory.create()`에서 `NU0010`으로 실패합니다. 그 버전들은 테스트한 적이 없기 때문입니다. `@nestjs/*`를 12.x 안에서 12.6.2 이상으로 올리면 됩니다(M16부터는 12.5.0 이상, M18부터는 12.0.0부터의 모든 12.x를 받아들임).
:::

범위는 `@nestjs/observe`가 먼저 가졌습니다(0.2.0). `nest new`는 `^0.3.0`을 쓰고 Observe는 90일 동안 35번 릴리스됐으므로, 정확한 버전에 고정하면 새로 만든 앱이 릴리스 며칠 뒤마다 모두 실패했습니다. drift 워크플로 말고도, 재현하는 것은 매번 실행하는 `difftest/observe.mjs`와, push마다·매일 최신 `@nestjs/cli` 12.x로 새 앱을 만드는 CI 워크플로가 비교합니다.

## @nestjs/serve-static {#nestjs-serve-static}

`ServeStaticModule.forRoot(...options)`의 `rootPath`(`__dirname`이나 `import.meta.url`로 계산한 경로 포함), `serveRoot`, `useGlobalPrefix`, `exclude`, 그리고 `express.static`의 `serveStaticOptions`(`fallthrough`, `redirect`, `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge`, `immutable`, `acceptRanges`)를 지원합니다.

런타임은 serve-static 2.2.1과 `send` 1.2.1을 바이트 단위로 재현합니다. content type, `ETag`, `Last-Modified`, `Cache-Control`, 조건부 요청, range, `HEAD`, 인덱스 파일, 확장자, dotfile, 디렉터리 리다이렉트, 경로 탐색, `exclude`가 있는 `index.html` 폴백, 그리고 오류가 Nest의 예외 필터나 Express의 404에 도달하는 방식까지 같습니다. 미들웨어는 Nest가 마운트하는 위치, 즉 라우트 뒤 `ServeStaticModule`의 `onModuleInit`에서 마운트됩니다.

**아직 지원하지 않음:** `forRootAsync()`, `renderPath`, `setHeaders`, `transformIndexHtml`, `exclude`의 정규식.

`difftest/apps/serve-static`(케이스 60개)과 코퍼스 앱 `24-serve-static`(23)이 두 모드에서 확인합니다.

## @nestjs/cache-manager {#nestjs-cache-manager}

```ts [difftest/apps/cache-manager/src/app.module.ts]
@Module({
  // A global cache whose entries live a minute unless a handler says otherwise.
  imports: [CacheModule.register({ isGlobal: true, ttl: 60_000 }), ItemsModule, StoreModule, LocalModule],
})
export class AppModule {}
```

- `ttl`(밀리초)과 `isGlobal`을 받는 `CacheModule.register()`. `register()` 호출마다 별도의 캐시입니다.
- `@Inject(CACHE_MANAGER)` 또는 `Cache` 클래스로 주입하는 인메모리 캐시의 `get`, `set`, `del`, `clear`. TTL과 만료는 Keyv와 같은 방식으로 계산합니다.
- 컨트롤러, 핸들러, `APP_INTERCEPTOR`(클래스로 지정)의 `CacheInterceptor`와 `@CacheTTL()`, `@CacheKey()`. 키는 `GET` 요청의 `request.originalUrl`이며, 인터셉터는 `X-Cache: HIT` 또는 `MISS`를 설정합니다.

**아직 지원하지 않음:** `registerAsync()`, 캐시 스토어(`stores`), 다른 `register()` 옵션(`max`, `namespace`, `refreshThreshold` 등), `@CacheKey()` 팩토리.

`difftest/apps/cache-manager`(케이스 60개)와 코퍼스 앱 `20-cache`(15)가 두 모드에서 확인합니다.

## @nestjs/event-emitter {#nestjs-event-emitter}

- `global` 옵션을 받는 `EventEmitterModule.forRoot()`(기본값은 전역).
- 주입한 `EventEmitter2`의 `emit`과 `emitAsync`.
- 프로바이더와 컨트롤러의 `@OnEvent()` 리스너. 문자열 이벤트, `priority`, `prependListener`를 지원하고, 부트스트랩 때 실제 로더와 같은 순서로 구독합니다. 각 리스너는 오류를 로그로 남기고 아무것도 멈추지 않도록 감싸집니다.

**아직 지원하지 않음:** 와일드카드와 다른 emitter 옵션, `async`/`nextTick`/`promisify` 리스너, `suppressErrors: false`, 배열이나 심볼 이벤트.

`difftest/apps/event-emitter`(케이스 42개, stdout 비교)와 코퍼스 앱 `30-event-emitter`(17)가 두 모드에서 확인합니다.

## @nestjs/config {#nestjs-config}

```ts [difftest/apps/config/src/app.module.ts]
ConfigModule.forRoot({
  isGlobal: true,
  cache: true,
  envFilePath: ['.env.local', '.env'],
  load: [configuration, databaseConfig],
}),
```

- **env 파일은 바이너리가 시작할 때 읽습니다.** `envFilePath`(경로 하나 또는 목록, 작업 디렉터리 기준), 없으면 작업 디렉터리의 `.env`이며, 없는 파일은 건너뜁니다. 각 파일은 dotenv 18.0.3의 `parse`처럼 파싱합니다(그 정규식을 백트래킹까지 그대로 매칭하므로 특이한 경우도 같게 나옵니다. `tests/config.rs`가 생성한 파일 1,861개로 dotenv와 비교합니다). 변수를 처음 정의한 파일이 이기고, 프로세스에 이미 있는 변수는(빈 값이라도) `override: true`가 아니면 그대로 둡니다. `ignoreEnvFile`은 파일을 건너뜁니다. 파일은 빌드할 때가 아니라 바이너리가 실행되는 곳에서 읽으므로, 다른 `.env`와 함께 배포한 바이너리는 그 파일을 읽습니다.
- 애플리케이션 코드의 **`process.env.NAME`**은 바이너리가 시작할 때의 환경과 파일이 할당한 값을 읽습니다. 쓰기, `process.env` 전체, 계산된 이름은 [`NU0004`](./diagnostics#nu0004)입니다.
- **설정 팩토리**: `load`, `ConfigModule.forFeature()`, 문자열 이름의 `registerAs(name, factory)`. 팩토리는 애플리케이션 코드이므로 `useFactory`처럼 번역하고([NU0004 부분집합](./diagnostics#nu0004)), 그 값은 Nest처럼 프로세스의 설정 하나에 합칩니다.
- **`ConfigService`**: `get(path, default)`(설정, 그다음 `skipProcessEnv`가 아니면 `process.env`, 그다음 기본값. `database.port`, `a[0]` 같은 프로퍼티 경로, 자기 프로퍼티만, `{ infer: true }`)와 `getOrThrow()`(Nest의 `TypeError`, 핸들러에서는 500). `isGlobal`, `cache`(관찰 가능한 변화 없음), 단독으로 import한 `ConfigModule`도 지원합니다.
- **`main.ts`에서**(0.3.0부터): `get`과 `getOrThrow`를 쓰는 `app.get(ConfigService)`. 그래서 `app.listen()`의 포트와 호스트를 설정에서 가져올 수 있고(`config.get('PORT')`, `config.get<number>('PORT') || 3000`, `config.getOrThrow('app.port', { infer: true })`), 바이너리가 시작할 때 읽습니다. 설정에서 읽는 전역 접두사는 여전히 진단입니다. 접두사는 모든 라우트 경로의 일부이고 빌드 시점에 정해지기 때문입니다([`NU0006`](./diagnostics#nu0006)).

**아직 지원하지 않음**(쓴 곳에서 [`NU0010`](./diagnostics#nu0010)): `expandVariables`, `validate`, `validationSchema`, `validationOptions`, 사용자 `parser`, env 옵션이 다른 두 번째 `forRoot()`, `set()`, `changes$`와 그 밖의 `ConfigService` 멤버, `KEY`로 네임스페이스 주입하기(`@Inject(databaseConfig.KEY)`: 대신 `ConfigService`를 주입하고 `get('database')`), 계산된 `envFilePath`. [알려진 차이](./compatibility#behavior-that-is-not-reproduced) 두 가지가 남아 있습니다. 파일을 애플리케이션 코드가 실행되기 전에 읽는다는 것, 그리고 시작 중에 만들어진 `ConfigService`가 다른 모듈의 설정을 아직 못 볼 수 있다는 것입니다. 0.10.0(M16)부터는 env 옵션이 같은 여러 `forRoot()`, 그리고 `get`/`getOrThrow`를 재정의하든 하지 않든 `ConfigService`를 상속하는 클래스를 지원합니다. `validate`는 거부로 남습니다.

`difftest/apps/config`(케이스 76개), `config-override`(10), `config-ignore`(6)가 각각 `difftest/cases/<app>.env.json`의 프로세스 변수와 함께 두 모드에서 확인합니다.

## @nestjs/observe {#nestjs-observe}

```ts [src/app.module.ts (nest new가 쓴 그대로)]
export const { ObserveModule, ObserveInstrument } = createObserveModule();

@Module({
  imports: [
    ObserveModule.forRoot({
      appKey: process.env.OBSERVE_APP_KEY ?? 'YOUR_APP_KEY',
      appSecret: process.env.OBSERVE_APP_SECRET ?? 'YOUR_APP_SECRET',
      serviceId: 'my-app',
    }),
  ],
  // ...
})
export class AppModule {}
```

기본 `nest new` 앱은 Nest의 APM 에이전트를 연결하고, `main.ts`는 `NestFactory.create()`에 `instrument: ObserveInstrument`를 넘깁니다. 누군가 프로젝트를 연결하기 전까지 키는 이 자리표시자이고 에이전트는 아무것도 보내지 않습니다. 실제 Nest 12.6.3과 Observe 0.3.30으로 측정하면 모든 응답이 Observe 없는 같은 앱의 응답과 바이트 단위로 같습니다. 더해지는 것은 로그에 있고, 런타임이 같은 줄을 씁니다.

- 시작할 때 `ObserveAgentWorker`의 안내문: `Observe is installed but not connected yet: ...`(`LOG`), `NODE_ENV`가 `production`이면 배포용 문구(`WARN`), `enabled: false`면 비활성 문구.
- 요청 중에는 Nest 로거의 모든 줄 끝에 `   Trace ID: <id>`. 요청의 `x-request-id`가 `A-Z a-z 0-9 . _ : -` 1~128자면 그것을, 아니면 새 무작위 UUIDv7을 쓰며, 요청의 타이머에서도 유지됩니다.
- `instrument` 옵션이 없으면, 라우트가 처리한 요청마다 그 작업이 "produced no spans"라는 `OperationTraceRegistry` 오류.

**텔레메트리는 절대 보내지 않습니다.** Observe의 라이선스(0.3.21부터 source-available)는 텔레메트리가 가는 곳을 바꾸는 2차 저작물을 금지하므로, 전송 코드는 옮기지도 흉내 내지도 않고, 전송을 일으킬 것은 모두 실패시킵니다. 자리표시자가 아닌 키, 자리표시자 대체값 없는 `appKey: process.env.X`(`npx @nestjs/observe link`가 쓰는 형태), 내보내기 옵션(`endpoint`, `otlp`, `openTelemetry`, `forwardLogs`, `runtimeMetrics`, `serviceVersion` 등), 그 밖의 옵션, `forRootAsync()`, 옵션을 준 `createObserveModule()`, `TracerService`, `@Objective()`는 빌드에서 [`NU0010`](./diagnostics#nu0010)입니다. 시작할 때는 `enabled: false`가 아니면 바이너리가 에이전트처럼 키를 해석하고, `OBSERVE_APP_KEY`나 `OBSERVE_APP_SECRET`에 키가 있거나 `OBSERVE_ENDPOINT`가 설정되어 있으면 변수 이름만 밝히고(값은 출력하지 않음) 종료 상태 1로 멈춥니다.

`difftest/apps/nest-new`(케이스 18개), `difftest/apps/observe`(15), `difftest/observe.mjs`(로그 줄 검사 6개), `nest new` 워크플로가 이를 확인합니다.

## @nestjs/swagger {#nestjs-swagger}

0.4.0(M10)부터. 데코레이터는 OpenAPI 메타데이터만 기록합니다(`dist/decorators` 소스를 읽어 보면 `swagger/` 키로 `Reflect.defineMetadata()`를 부를 뿐, 라우트를 등록하거나 클래스나 메서드를 바꾸지 않고 Nest, class-validator, class-transformer의 키도 쓰지 않습니다). 그래서 빌드는 쓰인 자리에서 받아들이고 결과물에서는 뺍니다.

- `@ApiTags`, `@ApiOperation`, `@ApiResponse`와 그 `@Api*Response`, `@ApiDefaultResponse` 단축형, `@ApiProperty`, `@ApiPropertyOptional`, `@ApiResponseProperty`, `@ApiHideProperty`, `@ApiParam`, `@ApiQuery`, `@ApiBody`, `@ApiHeader`, `@ApiHeaders`, `@ApiBearerAuth`, `@ApiBasicAuth`, `@ApiCookieAuth`, `@ApiOAuth2`, `@ApiSecurity`, `@ApiExcludeEndpoint`, `@ApiIncludeEndpoint`, `@ApiExcludeController`, `@ApiExtraModels`, `@ApiConsumes`, `@ApiProduces`, `@ApiSchema`, `@ApiExtension`, `@ApiCallbacks`, `@ApiWebhook`, 그리고 `getSchemaPath()`와 `refs()`
- 컨트롤러, 라우트 핸들러, DTO, `new`로 만드는 클래스(엔티티)에 붙은 것. 프로바이더나 모듈에 붙으면 여전히 [`NU0001`](./diagnostics#nu0001)입니다.

**인자**는 Node가 로드하는 모든 파일에서 클래스를 정의할 때 실행되므로 빌드가 그 자리에서 확인합니다. 리터럴, 객체와 배열 리터럴, 원시값의 템플릿, 함수(호출하지 않음), 그때 이미 있는 모듈 수준 값, enum·클래스·namespace import·객체 리터럴 `const`의 프로퍼티, `getSchemaPath()`, `refs()`, `Object.values()`/`Object.keys()`를 받아들입니다. 그 밖의 것, 나중에 선언되거나 순환 import 뒤에 있는 값, 그리고 `@nestjs/swagger`가 throw하거나 경고하는 형태(객체를 받은 `@ApiTags()`, `x-`로 시작하지 않는 `@ApiExtension()` 키, 객체 리터럴이 아닌 `@ApiResponse()` 옵션, 함수 `enum`)는 [`NU0010`](./diagnostics#nu0010)입니다.

**컴파일러 플러그인.** tsc나 webpack 빌더에서 `nest-cli.json`의 `@nestjs/swagger` 플러그인은 클래스를 정의하는 동안 실행되는 코드를 더합니다(각 DTO 필드의 초기화식을 `default`로, enum과 응답 타입을 선언한 파일의 `require()`). M16부터 빌드는 tsc 빌더에서 이를 재현합니다. `nest build`처럼 플러그인으로 애플리케이션을 내보내고, 그 출력이 파일을 불러오는 순서대로 읽습니다. webpack, tsconfig `paths`, 또는 `@nestjs/swagger/plugin`이라고 쓴 경우는 여전히 플러그인 항목에서 `NU0010`입니다. swc 빌더에서는 플러그인이 `metadata.ts`만 만들므로 받아들입니다. 다른 플러그인도 tsc와 webpack에서는 모두 `NU0010`입니다.

### Swagger 설정 {#swagger-setup}

0.10.0(M16)부터. `SwaggerModule.setup()`이 제공하는 것은 요청이 아니라 애플리케이션 코드가 정하므로 빌드가 계산합니다. tsc 빌더의 `nest build`처럼 애플리케이션을 내보내고, `NestFactory.create(AppModule, { preview: true })`로 그 모듈을 Node에서 실행하며(프로바이더를 만들지 않고 훅도 실행하지 않음), 애플리케이션 자체의 `DocumentBuilder` 체인, `createDocument()`, `setup()`을 부릅니다. `setup()`의 각 라우트가 응답하는 것(UI 페이지, `swagger-ui-init.js`, JSON과 YAML 문서), swagger-ui-dist의 기본 파일에 404로 응답하는 가드, 그리고 zstd 프레임 하나에 담은 swagger-ui-dist의 파일을 보관합니다. 실행은 두 번 하고, 둘이 다르면 빌드가 거부합니다. 바이너리는 응답을 Nest의 헤더와 함께, 파일은 `useStaticAssets()`와 같은 `send` 포팅으로 제공합니다(304, 206, 416, `HEAD`). `if` 안의 `setup()`은 시작할 때 코드가 거기에 닿을 때만 제공합니다.

```ts
const config = new DocumentBuilder().setTitle('Cats').addBearerAuth().build();
const document = SwaggerModule.createDocument(app, config, { extraModels: [Owner] });
SwaggerModule.setup('docs', app, document, { jsonDocumentUrl: 'docs/openapi.json' });
```

파일만큼 크기가 늡니다. `setup()` 하나를 넣은 `hello-world`는 엔진 모드에서 12,587,680바이트 대신 14,343,920바이트, `--native`로는 1,917,344바이트 대신 3,973,088바이트였습니다(swagger-ui-dist 5.35.0, 파일 32개 12,467,151바이트를 1,699,148바이트로 압축, `8b6ce48`, Apple M5). zstd 압축 때문에 `check`와 `build`에는 Node.js 22.15 이상이 필요합니다. `difftest/apps/swagger-setup`(케이스 76개)과 공식 샘플 `sample-11-swagger`(22개)가 두 모드에서 실제 Nest와 일치하고, `swagger-setup`은 하한 버전에서도 일치합니다. 이렇게 만든 이유와 버린 대안은 [동작 원리](./how-it-works#swagger-setup)에 있습니다.

**아직 지원하지 않는 것:** 시작할 때 계산한 `DocumentBuilder` 인자(`process.env`, `npm_package_version` 같은 `package.json`에서 읽은 버전, 문자열의 `+`), 변수에 담아 둔 `DocumentBuilder`, 애플리케이션이 읽거나 바꾸거나(`document.x = ...`, nestjs-zod의 `cleanupOpenApiDoc()`) 헬퍼가 돌려주는 문서, 함수 옵션(`operationIdFactory`, `patchDocumentOnRequest`), `customSwaggerUiPath`, 파라미터가 있는 경로, setup의 swc·webpack 빌더와 tsconfig `paths`([`NU0006`](./diagnostics#nu0006), [`NU0010`](./diagnostics#nu0010)). 매핑 타입(`PartialType` 등), `@ApiLink`, `@ApiDefaultGetter`, `Reflector`로 `swagger/` 메타데이터를 읽는 것. 파일의 `ETag`와 `Last-Modified`는 빌드한 머신의 swagger-ui-dist 것입니다([알려진 차이](./compatibility#behavior-that-is-not-reproduced)).

**0.5.0(M11)부터** 인자 검사는 Node가 클래스를 정의할 때 평가하는 그대로 리터럴 값을 더 멀리 따라갑니다. 객체 리터럴의 축약 속성을 거친 읽기(`EXAMPLES = { INDUSTRY }`, import와 `export *` 배럴을 거쳐도 됨)나 객체 리터럴 spread를 거친 읽기, 리터럴 인덱스로 고른 배열 리터럴의 요소, 정규식 `const`의 `source`와 `flags`, 문자열·숫자·불리언의 `+`, 배열 리터럴 `const`의 spread(`enum: [...ROLES]`)입니다. spread는 내장 배열 이터레이터가 바뀌지 않았고 그 `const` 배열이 정의 뒤에 바뀌지 않는다고 가정합니다. 그 이웃 형태는 정확한 메시지와 함께 여전히 [`NU0010`](./diagnostics#nu0010)입니다(`+`의 객체나 `bigint` 피연산자, `Set`이나 문자열의 spread, 정규식의 다른 속성, spread 뒤나 빈 자리의 인덱스).

`difftest/apps/swagger`(케이스 35개, 두 모드, `@nestjs/swagger` 12.1.3)는 컨트롤러, 핸들러, 엔티티, DTO를 데코레이트하며, M11부터는 위의 모든 인자 형태를 씁니다. 여기서 `ValidationPipe`의 차이도 하나 찾아 두 백엔드에서 고쳤습니다. `plainToInstance`는 선언된 모든 필드가 이미 정의된 DTO를 만들며(`useDefineForClassFields`), 문서용으로만 선언한 필드가 이를 드러냅니다.

## @nestjs/jwt {#nestjs-jwt}

0.5.0(M11)부터. `JwtService`는 jsonwebtoken 위의 얇은 계층이므로, 런타임은 HMAC 비밀 키(HS256, HS384, HS512)의 jsonwebtoken 9를 검사 순서, 오류 메시지, 클레임 순서, `expiresIn` 문자열을 읽는 `ms`까지 그대로 이식합니다. `crates/nest-ultrafast-runtime/tests/jwt.rs`가 이 이식을 Node의 jsonwebtoken과 비교합니다(서명 68케이스, 검증 조합 8,568개, decode, `ms` 문자열 710개). 일부 앱에서 passport-jwt가 설치하는 jsonwebtoken 9.0.2도 범위 안이며 `drift.mjs --pin jsonwebtoken@9.0.2`로 차등 테스트했습니다.

- `JwtModule.register(options)`, `JwtModule.registerAsync({ imports, inject, useFactory, global })`. 팩토리는 `process.env`를 읽거나, 주입받은 클래스 인스턴스의 메서드를 부를 수 있습니다(`inject: [ConfigService]`, `(config: ConfigService) => ({ secret: config.get('JWT_SECRET') })`). `JwtModule`을 그대로 import하는 것과 `exports: [JwtModule]`도 됩니다.
- 주입받은 `JwtService`의 `sign`, `signAsync`, `verify`, `verifyAsync`, `decode`. 모듈과 호출의 옵션(`expiresIn`, `notBefore`, `audience`, `issuer`, `subject`, `jwtid`, `keyid`, `algorithm`, `header`; `algorithms`, `maxAge`, `clockTolerance`, `ignoreExpiration`, `complete` 등)과 호출마다의 비밀 키를 받습니다.
- 잡은 오류에 대한 `instanceof JsonWebTokenError`, `TokenExpiredError`, `NotBeforeError`. 그 `message`와 `name`은 정확히 읽힙니다.

**아직 지원하지 않는 것:** RSA, EC, PS 키. 문자열 비밀 키로 비대칭 알고리즘을 쓰면 jsonwebtoken 자신의 오류가 나지만, PEM이나 `KeyObject` 비밀 키, `secretOrKeyProvider`, 폐기 예정인 `secretOrPrivateKey`는 실행 시점에 로그를 남기고 500으로 거부합니다([알려진 차이](./compatibility#behavior-that-is-not-reproduced)). `registerAsync()`의 `useClass`, `useExisting`, `extraProviders`는 [`NU0010`](./diagnostics#nu0010)입니다.

`difftest/apps/jwt`(케이스 65개, 두 모드)는 토큰을 마스킹하지 않고 검증해서 비교합니다. [검증](./verification#json-web-tokens)을 참고하세요.

## @nestjs/passport {#nestjs-passport}

0.5.0(M11)부터. passport 0.7, passport-jwt 4, passport-local 1과 함께입니다. 전략과 가드는 패키지의 믹스인을 상속하는 애플리케이션의 클래스이고, 빌드는 이를 하나의 클래스로 읽습니다. 생성자에서 `super(...)` 앞의 코드는 쓰인 그대로 실행되고, `super(options)`가 전략을 등록하며, 가드는 직접 바꾸지 않는 한 passport의 `authenticate`와 기본 `handleRequest`를 받습니다.

- `PassportModule`을 그대로 import하는 것과 `PassportModule.register({ defaultStrategy, session, property: 'user' })`
- passport-jwt의 `class X extends PassportStrategy(Strategy, name?)` 전략. `jwtFromRequest`는 `ExtractJwt.fromAuthHeaderAsBearerToken()`, `fromAuthHeaderWithScheme()`, `fromHeader()`, `fromUrlQueryParameter()`, `fromBodyField()` 중 하나나 이들의 `fromExtractors([...])`이고, HMAC `secretOrKey`(`ConfigService`에서 읽어도 됨), `ignoreExpiration`, `issuer`, `audience`, `algorithms`, `passReqToCallback`을 받습니다. passport-local 전략은 `usernameField`, `passwordField`, `passReqToCallback`을 받습니다. 동기나 비동기 `validate()`는 사용자, falsy 값, `[user, info]`를 반환하거나 throw할 수 있습니다.
- `@UseGuards(AuthGuard('jwt'))`, 그리고 `AuthGuard('jwt')`를 상속하는 클래스. 빈 클래스, `canActivate`가 있는 것(`super.canActivate(context)` 호출, `Reflector`를 쓰는 `@Public()` 패턴), `handleRequest(err, user, info)`가 있는 것(`err` 검사와 다시 throw, `instanceof TokenExpiredError`, `super.handleRequest(...)`)입니다.
- `req.user`와 `req.authInfo`, Nest의 401 본문, 401이 되는 passport-local의 자격 증명 누락, Node와 같은 500이 되는 알 수 없는 전략, 그리고 Nest처럼 시작을 상태 코드 1로 실패시키는 passport-jwt 생성자 오류.

**아직 지원하지 않는 것:** 다른 전략(OAuth, API 키, passport-anonymous), 이름 없는 `AuthGuard()`, 여러 전략의 `AuthGuard([...])`, `PassportModule.registerAsync()`, `'user'`가 아닌 `property`, `jwtFromRequest`로 쓰는 애플리케이션 함수, `getRequest()`, `getResponse()`, `getAuthenticateOptions()` 바꾸기, `handleRequest`의 `context` 읽기([`NU0010`](./diagnostics#nu0010), [`NU0007`](./diagnostics#nu0007), [`NU0004`](./diagnostics#nu0004)). passport 자신의 `session` 전략은 실행 시점에 거부합니다.

`difftest/apps/passport`(케이스 121개, 두 모드; M11이 추가했을 때는 86개)와 `difftest/startup.mjs` 시나리오 두 개가 이를 확인합니다.

## @nestjs/typeorm {#nestjs-typeorm}

0.7.0(M13)부터, postgres 드라이버만. TypeORM은 node-pg 위에서 돌기 때문에, 런타임에는 node-pg 8이 보내는 것을 보내고 그 타입 파서처럼 값을 읽는 Postgres 클라이언트가 있고, 앱이 설치한 TypeORM 1.1.3이나 0.3.31이 만드는 그대로 TypeORM의 문장을 만듭니다. 차등 테스트는 응답, 각 쪽이 Postgres로 보낸 모든 문장, 끝난 뒤의 테이블 내용을 비교합니다([방법](./verification#a-database)).

```ts [difftest/apps/orm-typeorm-read/src/app.module.ts]
@Module({
  imports: [
    ConfigModule.forRoot(),
    TypeOrmModule.forRootAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: (config: ConfigService) => ({
        type: 'postgres',
        url: config.getOrThrow<string>('DATABASE_URL'),
        entities: [Author, Book, BookTag],
        synchronize: false,
      }),
    }),
    TypeOrmModule.forFeature([Author, Book, BookTag]),
    LibraryModule,
  ],
  controllers: [AuthorsController, BooksController, EdgeController],
})
export class AppModule {}
```

- `TypeOrmModule.forRoot(options)`와 `forRootAsync({ imports, inject, useFactory })`를 한 번, `type: 'postgres'`, `url`(쿼리 매개변수 없이) 또는 `host`, `port`, `username`, `password`, `database`(빠진 것은 node-pg의 기본값과 `PG*` 변수가 채움), `entities: [...]`, 마이그레이션 클래스나 `join(__dirname, '<glob>')`의 `migrations`를 쓰는 `migrationsRun`, `false`인 `synchronize`·`logging`·`autoLoadEntities`, `retryAttempts`/`retryDelay`;
- 타입이나 `@InjectDataSource()`로 주입하는 `DataSource`와 `dataSource.query(sql, parameters)`;
- 엔티티 클래스: `@Entity`, `@Column`(정수, numeric, 부동소수점, 텍스트, uuid, boolean, date, timestamp, JSON 타입), `@PrimaryColumn`, `@PrimaryGeneratedColumn`(`increment`, `uuid`), `@CreateDateColumn`, `@UpdateDateColumn`, `@JoinColumn`을 쓰는 `@ManyToOne`/`@OneToMany`/`@OneToOne`, 메타데이터로서의 `@Index`/`@Unique`/`@Check`;
- `TypeOrmModule.forFeature([...])`와 `@InjectRepository(Entity)`, 그리고 `find`, `findBy`, `findOne`, `findOneBy`, `findOneOrFail`, `findOneByOrFail`, `count`, `countBy`, `exists`, `existsBy`(`select`, `In`, `Not`, `IsNull`, `LessThan`, `LessThanOrEqual`, `MoreThan`, `MoreThanOrEqual`, `Like`, `ILike`, `Between`, `Equal`, `And`, `Or`를 쓰는 `where`, `order`, `skip`, `take`)와 `create`, `merge`, `save`, `insert`, `update`, `delete`;
- `createQueryBuilder(alias?)`와 `select`/`addSelect`, 문자열과 `:name`/`:...list` 매개변수를 쓰는 `where`/`andWhere`/`orWhere`, `setParameter(s)`, 주 별칭의 관계에 대한 `innerJoin`/`leftJoin`, `orderBy`/`addOrderBy`, `skip`/`take`/`limit`/`offset`, `getMany`, `getOne`, `getCount`, `getManyAndCount`, `getRawMany`, `getRawOne`, 그리고 `execute()`로 끝나는 `insert().values().orIgnore()`, `update().set().where()`, `delete().where()`;
- `QueryFailedError`, `EntityNotFoundError`와 TypeORM의 다른 오류는 정확히 읽히고(`message`, `name`) 출력되지는 않습니다.

**아직 지원하지 않는 것:** 다른 드라이버(MySQL, sql.js, ...), TLS(`ssl`), `false`가 아닌 `synchronize`와 `logging`, 이름 있는 데이터 소스, `relations`와 `leftJoinAndSelect`(조인한 관계의 엔티티), cascade, eager·lazy 관계, `@ManyToMany`, `@DeleteDateColumn`, 컬럼 `transformer`, `upsert`, `softDelete`, `remove`, `transaction()`, `DataSource.getRepository()`(빌드에서 [`NU0010`](./diagnostics#nu0010), 또는 호출할 때 로그를 남기는 500: [지원 범위](./compatibility#typeorm)).

차등 테스트 앱 여섯 개가 두 모드에서 확인합니다. `orm-typeorm-basic`(검사 27개), `-root`(7), `-read`(49), `-write`(39), `-migrate`(6), `-qb`(50)이고, 각 수에는 문장 로그와 테이블 덤프가 들어 있습니다(그것을 빼면 케이스 25, 5, 47, 37, 4, 48개). typeorm 0.3.31과 pg 8.21.0은 저장소 밖의 짝 실행으로 확인했습니다.

## @prisma/client {#prisma-client}

0.8.0(M14)부터: prisma-client-js 생성기를 쓰는 Prisma 7.10.1, `@prisma/adapter-pg`를 거친 Postgres. 바이너리는 생성된 클라이언트가 WebAssembly로 싣는 Prisma 자체의 쿼리 컴파일러 Rust crate를 클라이언트의 엔진 해시 그대로 엔진에 링크해 쿼리마다 컴파일하고, 그 계획을 클라이언트와 adapter-pg처럼 런타임의 node-pg 클라이언트 위에서 실행합니다. 차등 테스트는 응답, 각 쪽이 보낸 모든 문장, 끝난 뒤의 테이블을 비교합니다([방법](./verification#a-database)). 그때부터 nest-ultrafast를 소스에서 빌드하려면 Rust 1.89가 필요합니다.

```ts [difftest/apps/orm-prisma-read/src/prisma.service.ts]
@Injectable()
export class PrismaService extends PrismaClient implements OnModuleInit, OnModuleDestroy {
  constructor(config: ConfigService) {
    const connectionString = config.getOrThrow<string>('DATABASE_URL');
    super({
      adapter: new PrismaPg({ connectionString, max: 4 }),
    });
  }

  async onModuleInit() {
    await this.$connect();
  }

  async onModuleDestroy() {
    await this.$disconnect();
  }
}
```

- `super({ adapter: new PrismaPg(options) })`(연결 문자열, 또는 `connectionString`, `host`, `port`, `user`, `password`, `database`, `max`)로 `PrismaClient`를 상속하는 애플리케이션 클래스, 인스턴스 하나, `$connect()`와 `$disconnect()`;
- 모델 액션의 `await`, 또는 async 함수가 반환하는 쿼리: `findUnique`, `findUniqueOrThrow`, `findFirst`, `findFirstOrThrow`, `findMany`, `count`, `aggregate`, `groupBy`, `create`, `createMany`, `createManyAndReturn`, `update`, `updateMany`, `updateManyAndReturn`, `upsert`, `delete`, `deleteMany`. `where`(스칼라·관계 필터), `select`, `include`, `omit`, `orderBy`, `cursor`, `distinct`, `take`, `skip`, 중첩 쓰기와 `increment`/`decrement`/`multiply`/`divide`. 클라이언트의 값 생성기 `now()`, `@updatedAt`, `uuid()`, `cuid()`. Decimal과 Bytes 값;
- `e.code`, `e.meta`, `e.clientVersion`, `e.name`과 함께 쓰는 `e instanceof Prisma.PrismaClientKnownRequestError`;
- raw SQL: 태그로 쓰거나 `Prisma.sql` 값을 받는 `$queryRaw`와 `$executeRaw`, `$queryRawUnsafe`, `$executeRawUnsafe`, `Prisma.sql`, `Prisma.join`, `Prisma.raw`;
- 인터랙티브 트랜잭션: `$transaction(async (tx) => ..., { isolationLevel, maxWait, timeout })`. 콜백은 그 자리에 쓴 화살표 함수이고, `tx`는 `Prisma.TransactionClient` 타입의 다른 메서드로 넘길 수 있습니다.

**아직 지원하지 않는 것:** `prisma-client`(TypeScript) 생성기, 다른 `PrismaClient` 옵션과 어댑터, `PrismaClient`를 직접 쓰는 것, `$extends`와 다른 `$` 메서드, `$transaction([...])`, 중첩 `tx.$transaction()`, `Promise.all([...])` 안의 쿼리나 await하지 않는 쿼리, BigInt 결과, Prisma 오류의 메시지를 읽거나 출력하기, Prisma 6 이하(빌드에서 [`NU0010`](./diagnostics#nu0010), 또는 호출할 때 로그를 남기는 500: [지원 범위](./compatibility#prisma)).

차등 테스트 앱 네 개가 두 모드에서 확인합니다. `orm-prisma-read`(검사 36개), `-relations`(62), `-write`(56), `-tx`(30)이고, 각 수에는 문장 로그와 테이블 덤프가 들어 있습니다(그것을 빼면 케이스 34, 60, 54, 28개).

## helmet {#helmet}

0.9.0(M15)부터 helmet 8을 씁니다. 옵션이 애플리케이션을 빌드할 때 알려진 값(리터럴과 그 `const`)인 `app.use(helmet(options))`와 `app.use(path, helmet(options))`입니다. 그러면 helmet의 미들웨어는 옵션만의 순수 함수가 되어, 요청마다 같은 헤더를 설정하고 지웁니다. 그래서 빌드는 애플리케이션이 설치한 helmet을 그 옵션으로, `setHeader`와 `removeHeader` 호출을 하나하나 기록하는 대역 응답(그리고 무언가를 읽으면 표시하는 요청. 읽으면 결과가 요청에 따라 달라질 수 있음)에 대고 실행하고, 바이너리는 마운트에 닿는 모든 요청에서 라우트, Nest의 404와 오류 응답, 정적 파일, CORS preflight보다 먼저 같은 변경을 합니다. 따라갈 포팅 없이 설치된 릴리스를 정확히 따릅니다.

**아직 지원하지 않는 것:** 시작할 때 계산한 옵션, 함수가 든 옵션(요청마다 계산하는 CSP 지시문), helmet을 throw하게 만드는 옵션(진단에 그 메시지를 인용함), helmet의 단일 미들웨어(`helmet.frameguard()` 등), helmet 9([`NU0006`](./diagnostics#nu0006), [`NU0010`](./diagnostics#nu0010)).

`difftest/apps/middleware`(케이스 38개 중 일부)가 helmet 기본값과 옵션을 준 helmet을 라우트와 404에서, 대소문자를 가리지 않는 마운트 아래에서 두 모드 모두 확인합니다.

## cookie-parser {#cookie-parser}

0.9.0(M15)부터 cookie 0.7과 cookie-signature 1.0 위의 cookie-parser 1.4를 씁니다. 경로 아래에도 붙일 수 있는 `app.use(cookieParser(secret))`이고, 시크릿은 문자열, 문자열 목록, 또는 없음이며 시작할 때 계산해도 됩니다. 결과가 요청마다의 `Cookie` 헤더에 달려 있으므로 런타임이 포팅합니다. `req.cookies`(cookie의 `parse`: 공백, 따옴표, 퍼센트 디코딩, 잘못된 이스케이프는 그대로, 중복은 첫 값, `__proto__`는 건너뜀), `req.signedCookies`(시크릿을 차례로 쓰는 HMAC-SHA256 `s:` 값, 변조되면 `false`), JSON 쿠키(`j:`), `req.secret`입니다. `crates/nest-ultrafast-runtime/tests/cookie_parser.rs`가 생성한 헤더 4,000개와 두 가지 시크릿 형태로 포팅을 Node의 cookie-parser와 비교합니다.

**아직 지원하지 않는 것:** `cookieParser(secret, options)`(cookie의 `decode`, [`NU0006`](./diagnostics#nu0006))와 `res.cookie(name, value, { signed: true })`로 쿠키에 서명하기.

`difftest/apps/middleware`(케이스 38개 중 일부)가 평범한, 따옴표 친, 잘못 이스케이프한, 중복된, 정수 키, `__proto__`, `j:`, 서명된, 변조된, 다른 시크릿의, ASCII가 아닌 쿠키를 두 모드 모두 확인합니다.

## multer {#multer}

0.10.0(M16)부터. `@nestjs/platform-express`를 통한 파일 업로드이며, multer 2.5.0, busboy 1.6.0, append-field를 포팅했습니다. 요청의 multipart 본문은 busboy가 파싱하는 그대로 파싱하고(경계, 헤더 블록, `filename*`, latin1 이름, 모든 제한과 잘림), multer의 제한과 오류를 적용하며, `req.body`는 append-field가 만드는 그대로 만들고, 오류 응답은 Nest의 것입니다(413 `File too large`, 400, 415, busboy의 500). 파일은 multer의 메모리 스토리지처럼 메모리에 둡니다.

- `@UseInterceptors()` 안의 `FileInterceptor(name, options?)`, `FilesInterceptor(name, maxCount?, options?)`, `FileFieldsInterceptor([{ name, maxCount }], options?)`, `AnyFilesInterceptor(options?)`, `NoFilesInterceptor(options?)`. 옵션은 리터럴입니다: `limits`(`NaN`, `Infinity`, 빌드가 계산하는 `const`도 가능), `preservePath`, `defParamCharset`, `defCharset`, `storage: memoryStorage()`
- `MulterModule.register(options)`, `MulterModule.registerAsync({ imports, inject, useFactory })`(e-invoice-eu의 형태, 주입받은 서비스 위의 팩토리), `MulterModule` 단독
- 파이프와 함께 쓰는 `@UploadedFile()`(`req.file`)과 `@UploadedFiles()`(`req.files`)
- 클래스로, `new ParseFilePipe({ validators, fileIsRequired, errorHttpStatusCode })`로, 또는 `new ParseFilePipeBuilder()...build()`로 쓰는 `ParseFilePipe`와 `MaxFileSizeValidator`, `FileTypeValidator({ fileType, skipMagicNumbersValidation: true })`
- 0.11.0(M16b)부터 `skipMagicNumbersValidation`이 없는 `FileTypeValidator`: file-type 22.3.0이 파일의 바이트로 감지하는 타입([방식](./how-it-works#file-types-from-the-bytes)). `fallbackToMimetype`, `overrideMimeType`(핸들러와 뒤의 검증기가 감지한 타입을 봄), `errorMessage`, 그리고 감지된 타입, 감지 실패, 대체에 대한 Nest의 메시지. `fileType`은 플래그 없는 정규식 리터럴도 되며(직접 또는 `const`를 통해), 글자, 숫자, `-`, `_`, 공백, `.`, `\/`, `\.`, `|`로 이루어지고 `^`나 `$`는 대안의 양 끝에만 옵니다(`/^image\//`).

`@nestjs/platform-express` 12.5.0 아래에서는(`ParseFilePipe`는 `@nestjs/common` 12.5.0 아래에서는) `@UploadedFile()`과 `@UploadedFiles()` 단독을 빼고 위의 모든 형태를 두 릴리스를 지목하며 거부합니다(M18, 0.13.0부터). 예전 릴리스는 multer 2.2~2.4와 다른 파일 파이프를 실행합니다. 범위 안의 릴리스끼리 다르며(`@nestjs/platform-express` 12.6.1은 `__proto__` 필드 이름을 거부하고 `NaN` 제한을 기본값으로 바꾸며, 12.7.0은 필드 중첩 깊이를 32에서 5로 낮춤. `@nestjs/common` 12.7.0은 파일을 필드별로 검증), 바이너리는 설치된 릴리스를 따릅니다. `crates/nest-ultrafast-runtime/tests/multer.rs`가 본문 3,607개로 busboy의 이벤트와 바이트를 Node와, 요청 2,400개로 multer를 12.5.0, 12.6.0, 12.6.1, 12.6.3, 12.7.0, 12.7.2의 Nest와 비교합니다. `difftest/apps/multer`(케이스 109개)와 공식 샘플 `sample-29-file-upload`(20개. M16b부터 포트 말고는 소스 그대로)는 두 모드에서 일치하고, M16b부터 `tests/file_type.rs`가 감지기를 입력 92,543개로 Node의 file-type과, `tests/file_type_inflate.rs`가 압축 해제기를 deflate 스트림 150,000개로 비교하며 Node 26과 22에서 차이가 없습니다.

**아직 지원하지 않는 것:** `dest`와 스토리지 엔진(`diskStorage()`, multer-s3: 파일을 쓰거나 애플리케이션을 다시 부름), `fileFilter`, 시작할 때 계산한 `limits`, 플래그, 그룹, 문자 클래스나 다른 이스케이프가 있는 정규식 `fileType`, 22.3.0이 아닌 file-type, `@UseInterceptors()` 밖의 인터셉터([`NU0003`](./diagnostics#nu0003), [`NU0010`](./diagnostics#nu0010)). Node에서 결과가 소켓 읽기가 나뉘는 방식에 달린 몇몇 잘못된 본문은 [알려진 차이](./compatibility#behavior-that-is-not-reproduced)입니다.

## @nestjs/schedule {#nestjs-schedule}

0.12.0(M17)부터. @nestjs/schedule은 cron 4.4.0과 luxon 3.7 위에서 작업을 실행하며, 둘 다 Node의 타이머와 ICU 시간대 위의 JavaScript입니다. 런타임은 이들이 하는 일을 포팅합니다. cron의 파서와 다음 실행 시각 탐색(DST 변경이 건너뛰거나 반복하는 시각에 대한 luxon의 규칙 포함)을 바이너리에 넣은 오라클 Node의 IANA 시간대 데이터베이스(2026e) 위에서, 타이머를 가진 cron의 `CronJob`을, 그리고 Nest의 explorer, orchestrator, `SchedulerRegistry`를([동작 방식](./how-it-works#scheduled-jobs-and-time-zones)). 공식 샘플 `27-scheduling`이 그대로 빌드됩니다.

```ts [sample/27-scheduling/src/tasks/tasks.service.ts]
@Injectable()
export class TasksService {
  private readonly logger = new Logger(TasksService.name);

  @Cron('45 * * * * *')
  handleCron() {
    this.logger.debug('Called when the second is 45');
  }

  @Interval(10000)
  handleInterval() {
    this.logger.debug('Called every 10 seconds');
  }

  @Timeout(5000)
  handleTimeout() {
    this.logger.debug('Called once after 5 seconds');
  }
}
```

- `ScheduleModule.forRoot()`와 리터럴 불리언을 쓰는 `ScheduleModule.forRoot({ cronJobs, intervals, timeouts })`;
- 프로바이더와 컨트롤러의 메서드에 붙는 `@Cron(expression, options)`(상수 표현식: 문자열, `CronExpression.X`, `const`, 빌드가 접는 템플릿이나 산술)과 상수 옵션 `name`, `timeZone`(IANA 이름, `UTC±h[:mm]`, `local`), `utcOffset`, `waitForCompletion`, `disabled`, `threshold`, `initialDelay`, `unrefTimeout`. `@Interval([name,] ms)`와 `@Timeout([name,] ms)`;
- Nest의 순서대로 등록(컨트롤러, 그다음 프로바이더, 각 메서드는 선언 순서. 이름 없는 작업은 무작위 UUID), `onApplicationBootstrap`에서 마운트(timeout, interval, cron 작업 순), `beforeApplicationShutdown`에서 정지하며 실행 중인 `waitForCompletion` 작업을 기다림;
- Nest처럼 로그로 남기는 작업 오류(`ERROR [Scheduler]`, V8 프레임 없이 `util.inspect`처럼 출력). 그 작업도 다른 작업도 멈추지 않습니다. cron의 기한 초과 경고와 `threshold`;
- 주입받은 `SchedulerRegistry`: 데코레이터가 선언한 작업에 대한 `doesExist()`, 작업의 `start()`, `stop()`, `lastDate()`, `fireOnTick()`을 포함한 `getCronJob()`, `getCronJobs()`(그 `Map`), `deleteCronJob()`, `getIntervals()`, `getTimeouts()`, `deleteInterval()`, `deleteTimeout()`. 없는 이름에는 Nest의 오류;
- 0.14.0(M17b)부터: `process.env.NAME ?? 'text'`나 `process.env.NAME || 'text'`로 쓴(그 자리에서나 모듈 수준 `const`를 거쳐) `@Cron()`의 표현식과 `timeZone`은 작업을 마운트할 때 읽습니다(`@nestjs/config`와 함께 쓰면 거부). 애플리케이션이 실행 중에 만들어 `addCronJob()`, `addInterval()`, `addTimeout()`으로 넣는 작업, interval, timeout([아래](#cron))과 그에 대한 `getInterval()`/`getTimeout()`과 삭제, Nest의 500으로 답하는 중복 이름, 그리고 종료할 때 이 항목들의 정지.

Nest가 작업을 마운트할 때 cron이 거부할 것(잘못된 표현식, 시간대, 오프셋, `utcOffset`과 함께 쓴 `timeZone`, 오지 않는 날짜)은 cron의 메시지를 인용하는 위치가 표시된 [`NU0010`](./diagnostics#nu0010)이며, 한 종류의 작업 두 개가 같은 이름을 쓰는 것도 그렇습니다.

**아직 아님:** `ScheduleModule.forRootAsync()`, 상수도 위의 환경 변수 형태도 아닌 데코레이터 인자(환경 변수에서 읽는 `name`, `@Interval()`, `@Timeout()`도), Node의 ICU는 알지만 IANA 데이터베이스에는 없는 시간대(`PST`, `+09:00`. 작업을 마운트할 때 거부). V8 오류를 던지는 작업의 줄, cron의 경고, cron이 마운트할 때 거부하는 환경 변수 값은 [알려진 차이](./compatibility#behavior-that-is-not-reproduced)입니다.

`difftest/apps/schedule`(케이스 17개)이 레지스트리와 작업이 한 일을 HTTP로 확인하고, `difftest/schedule.mjs`가 `sample-27-scheduling`(포트 말고는 샘플 소스 그대로), `schedule-jobs`, `schedule-shutdown`의 작업이 쓰는 줄을 두 프로그램을 같은 순간에 시작해 비교합니다([검증](./verification#scheduled-jobs)). 두 모드에서. M17b는 `schedule-dynamic`(케이스 18개: 실행 중에 만드는 작업, 레지스트리, `DateTime`, 환경 변수 형태)과 그 `schedule.mjs` 시나리오 두 개(cron의 `[Cron] error in callback` 줄, `SIGTERM` 때의 레지스트리)를 더합니다.

### 애플리케이션의 cron과 luxon {#cron}

0.14.0(M17b)부터. `cron`을 직접 가져오는(`import { CronJob, CronTime } from 'cron'`) 애플리케이션은 실행 중에 작업을 만들고, 흔히 `SchedulerRegistry`에 넣습니다:

```ts [difftest/apps/schedule-dynamic/src/jobs.controller.ts]
const job = new CronJob('* * * * * *', () => {
  this.ticks += 1;
}, null, true);
this.registry.addCronJob('a', job);
const next = job.nextDate();
```

- 시간으로 cron 표현식을, `onTick`으로 그 자리에 쓴 화살표 함수(`async`도)를 받는 `new CronJob(cronTime, onTick, onComplete, start, timeZone, context, runOnInit, utcOffset, unrefTimeout, waitForCompletion, errorHandler, name, threshold)`와 `CronJob.from({ ... })`. `onComplete`, `context`, `errorHandler`는 `null`이나 `undefined`만;
- cron 4.4처럼 실행하는 작업의 `start()`, `stop()`, `lastDate()`, `fireOnTick()`, `nextDate()`, `nextDates(n)`, `setTime(new CronTime(...))`, `isActive`, `isCallbackRunning`. `onTick`이 던진 것(또는 그 promise의 거부)은 Nest의 로거가 아니라 cron 자신의 `console.error('[Cron] error in callback', error)`가 출력하고, 작업은 계속됩니다;
- `sendAt()`, `getNextDateFrom(date, timeZone)`, `getTimeout()`을 갖는 `new CronTime(source, timeZone, utcOffset)`과 cron의 오류(`You can't specify both timeZone and utcOffset`, `Invalid timezone.`, `ERROR: You specified an invalid date.`, 8년 메시지);
- cron이 돌려주는 luxon `DateTime`과 `toISO()`, `toJSDate()`, `toMillis()`, `valueOf()`, `toJSON()`, `toString()`, 템플릿과 JSON에서는 ISO 텍스트. luxon 자체는 애플리케이션 패키지가 아닙니다. `DateTime.now()`, `DateTime.fromISO()`와 luxon의 다른 메서드는 [`NU0010`](./diagnostics#nu0010)으로 거부합니다.

**아직 아님:** `onTick`인 명령(cron이 실행함), 시간인 `Date`나 `DateTime`(한 번만 실행되는 작업), 애플리케이션 데이터를 거쳐 넘기는 함수 값, `CronTime.validateCronExpression()`, 작업의 `cronTime`, 문자열로 쓴 `CronJob`이나 `CronTime`, `DateTime` 출력(luxon의 `util.inspect` 형식은 호스트의 로캘을 담습니다. 객체나 배열 안에 든 것도 타입이 보여 주는 곳에서 위치를 알려 줍니다). `difftest/apps/schedule-dynamic`(케이스 18개, cron 4.4.0)과 `schedule-cron-442`(케이스 3개, `@nestjs/schedule` 없이 자기 `cron` 4.4.2: 시드니와 뉴욕의 DST 시각, `start()`/`stop()`을 쓰는 `CronJob.from()`)가 두 모드에서, Node.js 22.24.0에서도 일치하고, `crates/nest-ultrafast-runtime/tests/cron.rs`가 Node에서 포팅을 cron 4.4.0, 4.4.1, 4.4.2와 비교합니다.

## @nestjs/throttler {#nestjs-throttler}

0.12.0(M17)부터. 메모리 저장소를 쓰는 `ThrottlerGuard`를, 애플리케이션이 설치한 릴리스에 맞춰 6.6.0~6.8.x가 응답하는 대로:

```ts [difftest/apps/throttler-named/src/app.module.ts]
@Module({
  imports: [
    ThrottlerModule.forRootAsync({
      imports: [],
      useFactory: async () => ({
        throttlers: [
          { name: 'long', ttl: 60_000, limit: 3 },
          { name: 'short', ttl: 20_000, limit: 2, blockDuration: 15_000 },
          { name: 'quiet', ttl: 60_000, limit: 1, setHeaders: false },
        ],
        errorMessage: 'Slow down',
      }),
    }),
    LimitsModule,
  ],
  controllers: [QuietController],
  providers: [{ provide: APP_GUARD, useClass: ThrottlerGuard }],
})
export class AppModule {}
```

- `ThrottlerModule.forRoot(throttlers)`와 `forRoot({ throttlers, setHeaders, errorMessage, ipv6SubnetPrefix })`(문자열 `errorMessage`), `forRootAsync({ imports, inject, useFactory })`. 각 throttler의 `name`, `ttl`, `limit`, `blockDuration`, `setHeaders`;
- `APP_GUARD`와 `@UseGuards()`의 `ThrottlerGuard`, 그리고 이를 상속해 `getTracker`, `generateKey`, `shouldSkip`, `throwThrottlingException`, `getErrorMessage`, `canActivate`를 재정의하고 `super.canActivate(context)`, `super.getTracker(req)`, `super.throwThrottlingException(...)`을 부르는 클래스;
- 컨트롤러와 핸들러의 `@Throttle({ name: { limit, ttl, blockDuration } })`와 `@SkipThrottle()`(`{ name: false }`도), 상수로. `seconds()`~`weeks()` 포함;
- Nest의 본문과 `Retry-After`, `X-RateLimit-Limit`, `-Remaining`, `-Reset` 헤더(`default`가 아니면 throttler 이름이 접미사로 붙음)를 갖춘 429 `ThrottlerException`. 헤더는 429 응답에도 남습니다. 애플리케이션이 던지고 `instanceof`로 확인하는 `ThrottlerException`;
- 설치된 릴리스의 기본 tracker: 6.7.0 전에는 `req.ip` 그대로, 6.7.0부터 IPv4-mapped IPv6은 IPv4로, 그 밖의 IPv6은 `ipv6SubnetPrefix` 비트(/64)로 마스킹, 6.8.0부터 NAT64도 IPv4로. 애플리케이션이 설정한 `trust proxy` 아래에서.

**아직 아님**(쓴 곳에서 [`NU0010`](./diagnostics#nu0010)): `storage`(Redis와 애플리케이션 저장소. 바이너리는 메모리 저장소만 유지), `@InjectThrottlerStorage()`, `@InjectThrottlerOptions()`, 옵션 `skipIf`, `getTracker`, `generateKey`, `ignoreUserAgents`, 함수인 `errorMessage`(대신 가드의 메서드를 재정의), `@Throttle()`의 상수가 아닌 값, 빈 throttler 목록, `useClass`/`useExisting`, 가드를 상속하는 클래스의 생성자, 가드의 다른 멤버([`NU0007`](./diagnostics#nu0007)). 히트의 만료는 6.6.0과 6.7.0의 타이머가 늦게 돌 때만 다릅니다([알려진 차이](./compatibility#scheduled-jobs-and-rate-limiting)).

`difftest/apps/throttler`(케이스 46개), `throttler-named`(19개), `throttler-guard`(16개)가 두 모드에서, 6.8.0과 6.6.0, 6.7.0, 6.7.1로 바꿔 넣은 상태에서 확인합니다.

## zod와 valibot {#zod-and-valibot}

0.17.0(M21)부터. Nest의 `StandardSchemaValidationPipe`와 `StandardSchemaSerializerInterceptor`가 쓰는 스키마입니다([기능](./features#standard-schema)). 공식 샘플 `35-zod-validation`과 `36-valibot-serializer`는 이렇게 씁니다:

```ts [sample/36-valibot-serializer/src/schemas/user-response.schema.ts]
export const UserResponseSchema = v.pipe(
  v.object({
    id: v.number(),
    firstName: v.string(),
    lastName: v.string(),
    role: v.object({ id: v.number(), name: v.string() }),
  }),
  v.transform(input => ({
    id: input.id,
    firstName: input.firstName,
    lastName: input.lastName,
    fullName: `${input.firstName} ${input.lastName}`,
    role: input.role.name,
  })),
);
```

- 스키마는 애플리케이션을 빌드할 때, `@Body({ schema })`, `@Query()`, `@Param()`, `@SerializeOptions({ schema })`나 인터셉터의 옵션이 가리키는 최상위 `const`에서 읽습니다. shape의 값은 다른 스키마 `const`를 가리킬 수 있습니다.
- **zod**(클래식 API, `import { z } from 'zod'`): `z.object()`, `z.string()`, `z.number()`, `z.boolean()`, `z.array()`, `z.enum([...])`, `z.literal()`, `.int()`, `.min(n)`, `.max(n)`, `.optional()`, `.nullable()`. zod의 영어 메시지, 코드 포인트 단위 길이, 모르는 키 제거.
- **valibot**: `v.object()`, `v.string()`, `v.number()`, `v.pipe(schema, v.transform(arrow))`. valibot의 메시지와 받은 값을 찍는 방식, 배열을 객체로 받음.

**아직 아님**(쓴 위치의 [`NU0010`](./diagnostics#nu0010)): 다른 빌더(`z.coerce`와 `z.iso`의 것도), 메서드, 액션, 사용자 메시지, `z.config()`와 valibot의 전역 설정, 코드로 만들거나 `let`에 담은 스키마, `?.`, `z['string']()`, 펼친 인수, 모든 객체가 상속하는 키, async transform, 핸들러 코드가 부르는 zod나 valibot(`.parse()`, `.safeParse()`).

`crates/nest-ultrafast-runtime/tests/zod.rs`와 `valibot.rs`가 생성한 값 39,600개와 36,300개로 이식을 패키지와(Nest의 메시지까지) 비교합니다. `difftest/apps/sample-35-zod-validation`(20 케이스), `sample-36-valibot-serializer`(3), `standard-schema-zod`(54), `standard-schema-valibot`(22)이 두 모드에서 @nestjs/common 12.6.3과 12.0.0, 12.4.2, 12.7.6으로 확인합니다.

## hbs {#hbs}

0.17.0(M22)부터. `app.setViewEngine('hbs')`의 뷰 엔진입니다([기능](./features#views)). 공식 샘플 `15-mvc`는 이렇게 씁니다:

```ts [sample/15-mvc/src/main.ts]
app.useStaticAssets(join(__dirname, '..', 'public'));
app.setBaseViewsDir(join(__dirname, '..', 'views'));
app.setViewEngine('hbs');
```

- 애플리케이션은 hbs를 import하지 않고 Express가 로드합니다. 빌드는 같은 복사본을 찾아 그것과 handlebars의 버전을 확인하고, 라우트가 가리키는 뷰와 `layout.hbs`를 그 handlebars로 파싱합니다.
- 4.1.1은 이식이 재현하는 프로토타입 접근 옵션으로 렌더링하는 첫 릴리스입니다.

**아직 아님**(템플릿 안의 [`NU0010`](./diagnostics#nu0010)): 파셜, 애플리케이션의 헬퍼, 헬퍼 인자, <code v-pre>{{#with}}</code>, <code v-pre>{{lookup}}</code>, <code v-pre>{{log}}</code>, 블록 파라미터, `@root`, 리터럴과 하위 식, 데코레이터, raw 블록. hbs 자체의 호출(`registerPartials()`, `registerHelper()`)은 쓴 위치에서, 다른 뷰 엔진도 거부합니다([`NU0006`](./diagnostics#nu0006)).

`crates/nest-ultrafast-runtime/tests/hbs.rs`가 생성한 템플릿 7,000개(각각 컨텍스트 여섯 개)와 무작위 템플릿 토큰 문자열 30,000개로 이식을 패키지와 비교하고(렌더링 38,490번), 빌드의 검사를 이식 자신의 거부와 비교합니다. `difftest/apps/sample-15-mvc`(9 케이스), `views`(31), `views-production`(7), `views-extension`(11)이 두 모드에서 hbs 4.4.0과 4.1.1, 4.3.1로 확인합니다.

## `@nestjs/platform-fastify` {#nestjs-platform-fastify}

0.18.0(M23)부터. Nest의 Fastify 어댑터를 쓰는 애플리케이션입니다. 공식 샘플 `10-fastify`와 `17-mvc-fastify`가 이렇게 씁니다:

```ts [src/main.ts]
const app = await NestFactory.create<NestFastifyApplication>(
  AppModule,
  new FastifyAdapter(),
);
await app.listen(3000, '0.0.0.0');
```

- Fastify 위의 Nest처럼 응답하며, Express와는 다릅니다. 경로는 대소문자를 구분하고 끝의 슬래시도 구분합니다. 본문은 1 MiB까지 받고 넘으면 `413`(Express에서는 100 KiB까지), JSON·폼·텍스트가 아닌 content type은 `415`이며, 응답에 `X-Powered-By`와 `ETag`가 없습니다.
- `app.listen(port)`는 Fastify처럼 `localhost`에서만 listen합니다. 컨테이너에서는 호스트 `'0.0.0.0'`을 쓰세요.
- 하한은 Nest 12.6.2입니다. 그보다 오래된 릴리스는 형식이 잘못된 URL, 맞는 라우트가 없는 요청, 폼, `205`에 다르게 응답하므로, 설치된 릴리스를 밝히는 [`NU0010`](./diagnostics#nu0010)으로 거부합니다.
- **정적 파일**: `app.useStaticAssets({ root, prefix })`와 `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, 밀리초 단위의 `maxAge`, `immutable`, `acceptRanges`, `decorateReply`. 애플리케이션의 더 구체적인 라우트가 먼저이고, 디렉터리는 리디렉션 없이 index로 응답합니다.
- **뷰**: `app.setViewEngine({ engine: { handlebars }, templates })`와 `@Render('name')`. 템플릿은 [`hbs`](#hbs)가 지원하는 것과 같고, 기본 레이아웃은 없습니다. 뷰는 요청마다 읽으며, `NODE_ENV=production`에서는 컴파일한 템플릿을 유지합니다.
- 위의 패키지 중 `@nestjs/config`, `@nestjs/jwt`, `@nestjs/event-emitter`, `@nestjs/schedule`, `cron`, `@nestjs/typeorm`, `@prisma/client`, zod, valibot, `@nestjs/swagger`의 데코레이터를 Fastify 위의 Nest와 비교합니다.

**아직 안 되는 것**(각각 이유와 함께 위치가 표시된 진단): `@Res()`, `@Sse()`, 미들웨어, `app.enableCors()`, `app.register()`, `app.enableShutdownHooks()`, `app.getHttpAdapter()`, 어댑터의 옵션, 업로드, `SwaggerModule`, 그리고 Express가 응답하는 방식으로 재현한 패키지인 `@nestjs/serve-static`, `@nestjs/throttler`, `@nestjs/passport`, `@nestjs/cache-manager`, `@nestjs/observe`, helmet, cookie-parser, multer, hbs. 메시지까지 포함한 전체 목록: [Applications on Fastify](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#applications-on-fastify).

차등 테스트 앱 `sample-10-fastify`, `sample-17-mvc-fastify`와 `fastify-*` 앱 열 개가 두 모드에서, `difftest/wire.mjs`가 연결을 확인합니다([검증](./verification#raw-connections)).

## 게이트웨이: `@nestjs/websockets` {#gateways}

`main`에 있고(M24) 아직 배포하지 않았습니다. Express의 게이트웨이는 Nest의 기본값인 Socket.IO나 ws 위에서 실행됩니다. 공식 샘플 `02-gateways`와 `16-gateways-ws`가 이렇게 씁니다:

```ts [src/main.ts]
const app = await NestFactory.create(AppModule);
app.useWebSocketAdapter(new WsAdapter(app)); // 빼면 Socket.IO
await app.listen(3000);
```

- 하한은 Nest 12.5.0입니다. 그보다 오래된 릴리스는 핸드셰이크에 응답하고 클라이언트를 닫는 방식이 달라, 설치된 릴리스를 밝히는 [`NU0010`](./diagnostics#nu0010)으로 거부합니다. `@nestjs/websockets`와 어댑터 패키지는 `@nestjs/core`와 버전이 같아야 합니다.
- 애플리케이션의 소스는 그대로이고, `socket.io-client`, 브라우저, 그 밖의 WebSocket 클라이언트도 그대로 씁니다.
- `ws`, `engine.io`, `socket.io`는 실행하지 않고 런타임에 이식했습니다. 범위 안에서 릴리스마다 바뀐 것은 설치된 릴리스를 따릅니다.
- `serveClient`는 Nest에서처럼 켜져 있습니다. 브라우저용 번들을 바이너리가 Socket.IO의 경로 아래에서 제공합니다.

**아직 안 되는 것**(각각 이유와 함께 위치가 표시된 진단): Fastify의 게이트웨이, 애플리케이션이 직접 만든 어댑터 클래스(`RedisIoAdapter`)와 모든 Redis 어댑터, `perMessageDeflate`, 게이트웨이와 서비스 사이의 `forwardRef()`, 메시지 앞의 `AuthGuard()`와 횟수를 세는 `ThrottlerGuard`. 영역별로 지원하는 것과 거부하는 것: [호환성](./compatibility#gateways).

`difftest/io.mjs`와 `difftest/ws.mjs`가 두 샘플을 포함한 앱 열네 개를 두 모드에서 실제 Nest와 비교합니다([검증](./verification#gateways)).

## 계층마다 패키지 모듈 하나 {#one-module-per-package-in-each-half}

| 위치 | 파일 | 아는 것 |
| --- | --- | --- |
| frontend | `frontend/lib/packages/<name>.mjs` | 다루는 export, 지원하는 버전, 호출 옵션을 읽고 검사하는 방법 |
| translate | `crates/nest-ultrafast-translate/src/packages/<name>.rs` | 패키지가 프로그램에 갖는 의미: 프로그램 전체에 대한 검사, 모듈이 제공·export하는 것, 마운트·생성·구독하는 Rust 코드 |
| runtime | `crates/nest-ultrafast-runtime/src/packages/<name>/` | 앱이 실행되는 동안 패키지가 하는 일 |

각 절반에는 **레지스트리**가 있습니다(`frontend/lib/packages/index.mjs`와 `crates/nest-ultrafast-translate/src/packages/mod.rs`의 `PACKAGES`). 코어는 레지스트리에 묻기만 하고 패키지 이름을 직접 쓰지 않으며, 런타임 코어는 패키지가 아니라 확장 지점(`middleware::Layer`, 컨테이너 팩토리, 인터셉터)을 제공합니다.

옵션은 빌드가 읽을 수 있는 리터럴이어야 합니다. 문자열, 숫자, 불리언, `null`, `undefined`, 이들의 배열·객체 리터럴, 이를 담은 `const`, 경로라면 `__dirname`, `import.meta.url`, `process.cwd()` 위의 `join`/`resolve`/`dirname`입니다. 지원하지 않는 옵션은 각각 이름을 밝힌 별도의 진단이 됩니다.

## 패키지 추가하기 {#adding-a-package}

1. `frontend/lib/packages/<name>.mjs`: `{ specifier, versions, runtime, help, modules }`를 export합니다. `versions`는 차등 테스트한 버전부터 다음 메이저 전까지이고, `runtime`의 패키지마다 범위를 적습니다([버전 정책](#version-policy)). 각 옵션을 읽으며 지원하지 않는 옵션은 이름을 밝혀 모두 보고합니다. `PACKAGES`에 추가합니다.
2. `crates/nest-ultrafast-translate/src/packages/<name>.rs`: `Package`를 구현하고, 옵션을 `deny_unknown_fields`가 붙은 타입 구조체로 파싱하고, `PACKAGES`에 추가합니다.
3. `crates/nest-ultrafast-runtime/src/packages/<name>/`: 코어의 확장 지점 위에 동작을 구현합니다. npm 코드를 옮긴 헬퍼는 `tests/` 파일에서 Node와 비교합니다.
4. 지원하는 모든 옵션을 쓰는 차등 테스트 앱, 코퍼스 앱의 케이스, 그리고 진단 레퍼런스의 패키지 행.
