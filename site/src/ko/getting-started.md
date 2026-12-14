---
title: 시작하기
description: nest-ultrafast를 NestJS 애플리케이션의 devDependency로 설치해, 검사하고, 하나의 실행 파일로 빌드해 실행합니다. 체크아웃에서 CLI를 빌드하는 방법도 다룹니다.
---

# 시작하기

nest-ultrafast는 NestJS 애플리케이션의 devDependency입니다. CLI인 `nest-ultrafast`는 Node.js로 TypeScript 프론트엔드를 실행하고 그 결과를 한 번 낮춰(lowering) 자체 프로그램으로 만듭니다. 기본 빌드는 이 프로그램을 npm이 내 머신에 맞게 설치한, 미리 빌드한 **엔진**에 붙이며, Rust 컴파일러가 필요 없습니다. `--native`를 주면 저장소 체크아웃에서 대신 Rust로 출력해 cargo로 빌드합니다.

::: warning 아직 npm에 없습니다
npm 패키지는 빌드되어 있고, 로컬 레지스트리에서 새 애플리케이션에 설치해 CI에서 테스트하며, `npm publish --dry-run`도 통과합니다. 하지만 첫 릴리스는 프로젝트의 npm 계정이 생길 때까지 기다리고 있습니다. 그때까지 `npm i -D nest-ultrafast`로는 아무것도 설치되지 않습니다. CLI를 [체크아웃에서 빌드](#from-source)하거나, [Docker 예제](https://github.com/junjuny0227/nest-ultrafast/blob/main/examples/docker/README.md#before-nest-ultrafast-is-on-npm)처럼 패킹한 tarball을 설치하세요.
:::

## 준비물 {#prerequisites}

- **Node.js 22** 이상(`engines`의 최소 버전).
- arm64 또는 x64의 **macOS나 Linux**. Linux는 glibc와 musl 모두 지원합니다([플랫폼](./deployment#platforms)). Windows는 아직 지원하지 않으니 WSL2나 Docker를 쓰세요.
- 의존성이 설치된 NestJS 애플리케이션. 프론트엔드는 `nest build`처럼 프로그램 전체를 타입 검사합니다.
- Rust는 필요 없습니다. `--native` 빌드에만 Rust 툴체인과 체크아웃이 필요합니다.

## 설치 {#installation}

```bash
npm i -D nest-ultrafast
```

npm은 `nest-ultrafast`(작은 런처, TypeScript 프론트엔드, 그리고 함께 테스트한 `typescript` 6.0.3)와 `@nest-ultrafast/<platform>` 패키지 하나를 설치합니다. 후자는 머신의 `os`, `cpu`, `libc`에 맞는 것이며 CLI와 미리 빌드한 엔진이 들어 있습니다. 그다음 Nest 스타터 `package.json`의 두 스크립트, `nest build`와 `node dist/main`을 바꿉니다.

```json [package.json]
{
  "scripts": {
    "build": "nest-ultrafast build",
    "start:prod": "./dist/app"
  }
}
```

## 애플리케이션 빌드 {#build-an-application}

저장소의 `difftest/apps/`에는 코드를 바꾸지 않은 작은 Nest 애플리케이션들이 있습니다. 가장 간단한 것은 `hello-world`입니다.

```ts [difftest/apps/hello-world/src/app.controller.ts]
import { Controller, Get } from '@nestjs/common';

@Controller()
export class AppController {
  @Get()
  getHello(): string {
    return 'Hello World!';
  }

  @Get('info')
  getInfo() {
    return {
      name: 'nest-ultrafast',
      version: 1,
      ratio: 0.5,
      tags: ['rust', 'nest'],
      nested: { ok: true, nothing: null },
      10: 'integer keys come first in JavaScript',
    };
  }
}
```

이 앱의 복사본에 nest-ultrafast를 로컬 레지스트리에서 설치하고 `PATH`에 `cargo`도 `rustc`도 없는 상태로(macOS arm64, 2026-12-14) 실행하면, `check`가 빌드할 수 있는지 알려 주고 빌드는 `dist/app`을 씁니다. cargo는 실행되지 않으며, 빌드는 TypeScript 프론트엔드와 비슷한 시간이 걸립니다.

```bash
$ npx nest-ultrafast check
nest-ultrafast: /path/to/app is supported (1 module, 3 controllers, 0 providers, 13 routes); `nest-ultrafast build` builds it
$ npm run build
nest-ultrafast: built /path/to/app/dist/app (engine /path/to/app/node_modules/@nest-ultrafast/darwin-arm64/bin/nest-ultrafast-engine, 8250 bytes of program)
```

`check`는 아무것도 빌드하지 않고 엔진도 필요 없습니다. [검사, 타깃, Docker](./deployment#check-without-building)를 참고하세요.

## 바이너리 실행 {#run-the-binary}

실행 파일은 그 자체로 완결되며 Node.js도 `node_modules`도 필요 없습니다. 포트는 앱 코드가 읽는 방식(`process.env.PORT ?? 3000`) 그대로 읽습니다.

```bash
$ PORT=3000 npm run start:prod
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

$ curl http://localhost:3000/info
{"10":"integer keys come first in JavaScript","name":"nest-ultrafast","version":1,"ratio":0.5,"tags":["rust","nest"],"nested":{"ok":true,"nothing":null}}
```

헤더는 Express의 것(`X-Powered-By`, weak `ETag`, `res.send`가 고르는 content type)이고, JSON은 JavaScript의 프로퍼티 순서를 지킵니다. `JSON.stringify`가 그렇듯 정수처럼 보이는 키 `10`이 맨 앞에 옵니다.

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

`nest-ultrafast check`는 `--app`만 받습니다. 프로젝트는 `nest build`와 같은 방식으로 읽습니다. `tsconfig.build.json`(없으면 `tsconfig.json`)과, `nest-cli.json`의 `sourceRoot`, `entryFile`(기본값 `src`, `main`)을 사용합니다.

설치된 CLI는 프론트엔드를 `nest-ultrafast` 패키지에서, 엔진을 자기 옆, 즉 `@nest-ultrafast/<platform>`에서 찾으며, 두 패키지의 버전이 같아야 합니다. 체크아웃에서 빌드한 CLI는 그 체크아웃의 `frontend/index.mjs`, 엔진 `target/release/nest-ultrafast-engine`, 그리고 `--native`일 때 `crates/nest-ultrafast-runtime`을 찾습니다. 다른 위치를 쓰려면 `NEST_ULTRAFAST_FRONTEND`, `NEST_ULTRAFAST_ENGINE`, `NEST_ULTRAFAST_RUNTIME`을 설정하세요. 엔진이 없거나, 다른 LIR 버전의 엔진이거나, 엔진이 아닌 파일이면 무엇이 문제이고 어떻게 고치는지 밝히는 메시지와 함께 빌드가 실패하며, 몰래 cargo로 대신 빌드하지 않습니다.

## 네이티브 빌드 {#the-native-build}

`--native`는 M7 이전의 모든 빌드와 같은 방식으로 애플리케이션을 빌드합니다. lowering된 프로그램을 Rust로 출력해 `<app>/.nest-ultrafast/`(자체 `target/` 포함)에 쓰고, 런타임 크레이트에 대해 cargo로 컴파일합니다. Rust 툴체인과 런타임 소스가 필요한데, npm 패키지에는 런타임 소스가 없습니다. 그래서 npm으로 설치한 CLI에서 `--native`를 쓰면, `--native` 없이 빌드하거나 [체크아웃](#from-source)에서 빌드하라는 메시지와 함께 멈춥니다.

```bash
./target/debug/nest-ultrafast build --native --app difftest/apps/hello-world
./target/debug/nest-ultrafast build --native --debug --app difftest/apps/hello-world   # without optimizations
```

결과물은 같은 `<app>/dist/app`이고, 같은 방식으로 실행하며, 똑같이 응답합니다. 차등 테스트 앱 열 개 모두가 두 모드에서 실제 Nest와 일치합니다. 두 빌드는 하나의 lowering에서 나오므로 lowering이 표현하지 못하는 것은 어느 쪽에서든 [`NU0011`](./diagnostics#nu0011)로 실패하며, 한쪽이 다른 쪽으로 대신 넘어가는 일은 없습니다.

**언제 쓰나.** [벤치마크](./benchmarks)에서 네이티브 바이너리는 더 작았고(2.65~2.70 MiB 대비 1.35~1.60 MiB), 메모리를 절반 정도만 썼으며(유휴 시 6.5~7.1 MiB 대비 3.0~3.3 MiB), 1.6~3.0 ms 더 빨리 준비됐습니다. 엔진은 초당 처리한 요청이 네이티브 빌드보다 0~14% 적었고, 요청당 애플리케이션 코드가 가장 많은 라우트에서 차이가 가장 컸습니다. 대가는 Rust 툴체인과 앱마다의 cargo 빌드입니다. 엔진 빌드가 0.5초 남짓인 데 비해, 처음에는 7.7~9.3초, 변경 뒤에는 0.9~1.6초가 걸립니다.

## 소스에서 빌드 {#from-source}

기여자, `--native`, 그리고 첫 릴리스 전까지를 위한 방법입니다. 저장소를 클론하고, Node 쪽 의존성(프론트엔드용 TypeScript 6.0.3과 테스트 애플리케이션용 NestJS)을 설치한 뒤 CLI와 엔진을 빌드합니다. 이때 한 번 **Rust 1.88** 이상(워크스페이스의 `rust-version`이며 CI에서 확인합니다)이 필요합니다.

```bash
git clone https://github.com/junjuny0227/nest-ultrafast.git
cd nest-ultrafast
npm ci                                                    # TypeScript 6.0.3 for the frontend, NestJS for the difftest apps
cargo build --locked -p nest-ultrafast-cli                # ./target/debug/nest-ultrafast
cargo build --release --locked -p nest-ultrafast-engine   # ./target/release/nest-ultrafast-engine
```

```bash
$ ./target/debug/nest-ultrafast --version
nest-ultrafast 0.1.0
```

엔진 빌드는 런타임을 릴리스 모드로 한 번 컴파일합니다. 그 뒤로 모든 애플리케이션은 엔진의 복사본에 자기 프로그램을 붙여 빌드됩니다.

```bash
$ ./target/debug/nest-ultrafast build --app difftest/apps/hello-world
nest-ultrafast: built /path/to/nest-ultrafast/difftest/apps/hello-world/dist/app (engine /path/to/nest-ultrafast/target/release/nest-ultrafast-engine, 8250 bytes of program)
$ PORT=3000 ./difftest/apps/hello-world/dist/app
nest-ultrafast: listening on port 3000
```

## 빌드가 실패할 때 {#when-the-build-fails}

nest-ultrafast가 번역할 수 없는 것을 사용하는 애플리케이션은 어느 모드에서도 바이너리를 얻지 못합니다. 빌드는(그리고 `check`도 글자 그대로 똑같이) 문제마다 rustc 형식의 진단을 하나씩 출력하고 상태 코드 1로 종료합니다. 다음은 테스트 픽스처 `crates/nest-ultrafast-cli/tests/fixtures/unsupported`를 실제로 빌드했을 때 처음 나오는 진단들입니다.

```txt
error[NU0006]: `app.enableCors();` is not supported yet
  --> src/main.ts:6:3
   = help: bootstrap supports `NestFactory.create(AppModule)`, `app.useGlobalPipes/Guards/Interceptors(new X())`, `app.setGlobalPrefix(prefix, { exclude })`, `app.enableShutdownHooks()`, `app.listen(port)` and, after it, statements such as `console.log(`...${await app.getUrl()}`)`
error[NU0007]: `static` fields are not supported yet
  --> src/cats.controller.ts:29:3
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
