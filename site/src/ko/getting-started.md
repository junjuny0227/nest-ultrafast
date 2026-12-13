---
title: 시작하기
description: 체크아웃에서 nest-ultrafast CLI를 빌드하고, NestJS 애플리케이션을 네이티브 실행 파일로 번역해 실행합니다.
---

# 시작하기

nest-ultrafast는 저장소의 소스 체크아웃에서 사용합니다. CLI인 `nest-ultrafast`는 Node.js로 TypeScript 프론트엔드를 실행하고 그 결과를 한 번 낮춥니다(lowering). 기본 빌드는 그것을 Rust로 출력해 cargo로 빌드하고, `--engine`은 cargo 없이 미리 빌드한 엔진에 붙입니다.

## 준비물 {#prerequisites}

- **Rust 1.88** 이상(워크스페이스의 `rust-version`이며 CI에서 확인합니다).
- **Node.js 22** 이상(`engines`의 최소 버전).
- 의존성이 설치된 NestJS 애플리케이션. 프론트엔드는 `nest build`처럼 프로그램 전체를 타입 검사합니다.

## 설치 {#installation}

저장소를 클론하고, Node 쪽 의존성(프론트엔드용 TypeScript 6.0.3과 테스트 애플리케이션용 NestJS)을 설치한 뒤 CLI를 빌드합니다.

```bash
git clone https://github.com/junjuny0227/nest-ultrafast.git
cd nest-ultrafast
npm install                      # TypeScript 6.0.3 for the frontend, NestJS for the difftest apps
cargo build -p nest-ultrafast-cli     # builds ./target/debug/nest-ultrafast
```

```bash
$ ./target/debug/nest-ultrafast --version
nest-ultrafast 0.0.1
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

번역하고 빌드합니다. 릴리스 빌드이며 결과물은 `<app>/dist/app`에 생깁니다.

```bash
$ ./target/debug/nest-ultrafast build --app difftest/apps/hello-world
nest-ultrafast: built /path/to/nest-ultrafast/difftest/apps/hello-world/dist/app
```

## 바이너리 실행 {#run-the-binary}

실행 파일은 그 자체로 완결됩니다. 포트는 앱 코드가 읽는 방식(`process.env.PORT ?? 3000`) 그대로 읽습니다.

```bash
$ PORT=3000 ./difftest/apps/hello-world/dist/app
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
`--emit`은 빌드하지 않고 IR과 생성된 Rust 코드를 출력하므로(`--engine`과 함께 쓰면 IR과 LIR) 각 단계의 결과를 볼 수 있습니다. `--debug`는 생성된 크레이트를 `--release` 없이 빌드해 더 빨리 컴파일됩니다.
:::

## 엔진 모드 {#engine-mode}

`--engine`(M6, 옵트인)은 같은 애플리케이션을 Rust 컴파일러 없이 빌드합니다. 앱의 lowering된 프로그램(LIR)을 미리 빌드한 엔진(런타임과 바이트코드 VM)의 복사본에 붙이며, 빌드는 TypeScript 프론트엔드와 비슷한 시간이 걸립니다. 체크아웃에서 엔진을 한 번 빌드한 뒤 다음처럼 씁니다.

```bash
cargo build --release -p nest-ultrafast-engine     # target/release/nest-ultrafast-engine
./target/debug/nest-ultrafast build --engine --app difftest/apps/hello-world
```

결과물은 같은 `<app>/dist/app`이고, 같은 방식으로 실행하며, 네이티브 빌드와 똑같이 응답합니다. 차등 테스트 앱 열 개 모두가 두 방식에서 실제 Nest와 일치합니다. `NEST_ULTRAFAST_ENGINE`으로 다른 엔진을 지정할 수 있습니다. 엔진이 없거나, 다른 LIR 버전의 엔진이거나, 엔진이 아닌 파일이면 무엇이 문제인지 밝히는 메시지와 함께 빌드가 실패하며, 몰래 cargo로 대신 빌드하지 않습니다. [동작 원리](./how-it-works#engine-mode)를 참고하세요.

::: info 참고
M6에서 엔진 모드는 옵트인입니다. M7에서 기본 빌드가 되고, 지금의 cargo 빌드는 `--native`로 남습니다.
:::

## 내 애플리케이션 빌드 {#your-own-application}

`--app`에 애플리케이션의 `tsconfig.json`이 있는 디렉터리를 지정합니다.

```bash
./target/debug/nest-ultrafast build --app path/to/your-app
./target/debug/nest-ultrafast build --emit --app path/to/your-app     # IR + generated Rust, no build
./target/debug/nest-ultrafast build --debug --app path/to/your-app    # without optimizations
./target/debug/nest-ultrafast build --engine --app path/to/your-app   # engine mode, no cargo
```

| 옵션 | 의미 |
| --- | --- |
| `--app <APP>` | 애플리케이션 루트, `tsconfig.json`이 있는 디렉터리(기본값 `.`) |
| `--out <OUT>` | 실행 파일을 둘 위치(기본값 `<app>/dist/app`) |
| `--emit` | IR과 생성된 Rust 코드(`--engine`과 함께면 LIR)를 출력하고 빌드하지 않음 |
| `--debug` | 생성된 크레이트를 `--release` 없이 빌드 |
| `--engine` | 엔진 모드(M6, 옵트인): Rust를 컴파일하지 않고 앱의 lowering된 프로그램을 미리 빌드한 엔진에 붙임 |

프로젝트는 `nest build`와 같은 방식으로 읽습니다. `tsconfig.build.json`(없으면 `tsconfig.json`)과, `nest-cli.json`의 `sourceRoot`, `entryFile`(기본값 `src`, `main`)을 사용합니다. 생성된 Cargo 프로젝트는 자체 `target/`과 함께 `<app>/.nest-ultrafast/`에 만들어집니다.

CLI는 자신의 소스 체크아웃을 기준으로 `frontend/index.mjs`와 `crates/nest-ultrafast-runtime`을 찾습니다. 다른 위치를 쓰려면 `NEST_ULTRAFAST_FRONTEND` 또는 `NEST_ULTRAFAST_RUNTIME`을 설정하세요.

## 빌드가 실패할 때 {#when-the-build-fails}

nest-ultrafast가 번역할 수 없는 것을 사용하는 애플리케이션은 바이너리를 얻지 못합니다. 빌드는 문제마다 rustc 형식의 진단을 하나씩 출력하고 상태 코드 1로 종료합니다. 다음은 테스트 픽스처 `crates/nest-ultrafast-cli/tests/fixtures/unsupported`를 실제로 빌드했을 때 처음 나오는 진단들입니다.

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
