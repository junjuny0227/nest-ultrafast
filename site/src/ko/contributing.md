---
title: 기여하기
description: nest-ultrafast 개발 방법. 저장소 구조, 실행할 검사, 차등 테스트 케이스·앱·패키지·문서를 추가하는 방법.
---

# 기여하기

nest-ultrafast는 [GitHub](https://github.com/junjuny0227/nest-ultrafast)에서 개발하며 **Apache-2.0** 라이선스입니다.

## 저장소 구조 {#repository-layout}

```txt
crates/nest-ultrafast-cli/        `nest-ultrafast` binary: runs the frontend and translator, attaches
                                  the program to the engine, or runs cargo (--native)
crates/nest-ultrafast-translate/  IR types, Nest semantics, the lowering to LIR (lower.rs),
                                  Rust code generation from LIR (codegen.rs, codegen/body.rs)
crates/nest-ultrafast-lir/        the lowered program both backends share: types, JSON codec
                                  with a version check, verify, the payload format
crates/nest-ultrafast-engine/     the prebuilt engine of the default build: the runtime plus a
                                  bytecode VM, and its side of the supported packages
crates/nest-ultrafast-runtime/    in the engine and linked by --native apps: JS values, promises, console,
                                  DI container, routing, body parsing, pipes, ValidationPipe,
                                  guards, interceptors, exceptions, serializer,
                                  Express res.send and middleware, CORS, Nest's Logger,
                                  packages/ (one module per supported package), hyper
                                  server, shutdown signals
frontend/                         TypeScript frontend (Node, typescript 6.0.3) → JSON IR or diagnostics
difftest/run.mjs                  differential test runner (engine mode; --native for the cargo build)
difftest/lib.mjs                  oracle/candidate comparison, shared with the corpus runner
difftest/wiring.mjs               NU0009 diagnostics against Nest's startup errors
difftest/shutdown.mjs             enableShutdownHooks() hook order and exit against Nest
difftest/observe.mjs              @nestjs/observe's log lines against Nest
difftest/startup.mjs              what main.ts does at startup against Nest (stdout, Logger lines, exit status)
difftest/logs.mjs                 the application's Logger lines at startup and per request against Nest
difftest/cases/<app>.json         requests per app (<app>.env.json: the process's variables)
difftest/apps/<app>/              unchanged NestJS apps
corpus/                           nestjs/nest sample apps: list, runner (run.mjs), results.json
corpus/real/                      real GitHub apps pinned by commit: apps.toml, run.mjs, analyze.mjs, results.json
bench/                            benchmark of Node, native and engine builds (run.mjs, results/)
compat/                           plan for porting nestjs/nest's own tests
npm/                              the npm packages: nest-ultrafast (launcher, platforms.json) and the
                                  @nest-ultrafast/<platform> template; launcher tests
scripts/npm/                      pack.mjs (assembles and packs the packages), registry.mjs (local registry)
scripts/release/                  the release's steps: stage, version, publish, e2e, docker-e2e
scripts/ci/                       nest-new.mjs: a fresh nest new app, checked, built and compared;
                                  drift.mjs: the newest versions inside the supported ranges, difftested
examples/docker/                  a Nest app as one binary on distroless
docs/                             architecture, diagnostics, difftest, benchmarks, releasing; design/js-interop-spike.md
spikes/js-interop/                the JS-interop spike's prototype (its own Cargo workspace, outside CI)
site/                             this documentation site (VitePress)
```

## 검사 {#checks}

CI는 `main`에 대한 모든 push와 모든 pull request에서 이 명령을 모두 실행합니다.

```bash
cargo test --workspace                                      # unit + end-to-end tests (needs npm install)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
npm run difftest                                            # = node difftest/run.mjs, engine mode (builds the release engine first)
node difftest/run.mjs hello-world                           # one app
node difftest/wiring.mjs                                    # NU0009 against Nest's startup errors
node difftest/shutdown.mjs                                  # enableShutdownHooks() against Nest (Unix)
node difftest/observe.mjs                                   # @nestjs/observe's log lines against Nest's
node difftest/startup.mjs                                   # main.ts at startup: stdout, Logger lines, exit status, hosts
node difftest/logs.mjs                                      # the application's Logger lines against Nest's
node difftest/run.mjs --native                              # the same six with build --native
node difftest/wiring.mjs --native
node difftest/shutdown.mjs --native
node difftest/observe.mjs --native
node difftest/startup.mjs --native
node difftest/logs.mjs --native
node scripts/ci/nest-new.mjs --cli 12 --mode both           # a fresh nest new app, both modes (the nest new workflow)
node scripts/ci/drift.mjs                                   # daily, not per push: the newest in-range versions, both modes (the drift workflow)
node --test npm/test/launcher.test.mjs                      # the npm launcher (= npm run npm:test)
npm run corpus                                              # = node corpus/run.mjs, both modes (network on first run)
node --test corpus/real/test.mjs                            # the real-app corpus harness (no network; in CI too)
node corpus/real/run.mjs                                    # the 42 real GitHub apps (network, ~47 GB of disk)
```

## 프로젝트의 규칙 {#rules-of-the-project}

- **근사하지 말고 빌드를 실패시킵니다.** 정확히 번역할 수 없는 구문은 최선의 추측이 아니라 위치가 표시된 `NUxxxx` 진단을 받습니다.
- **코드는 재사용하지 않습니다.** 새로운 종류의 문제는 다음 미사용 번호를 받고, 지원하게 된 구문의 코드는 더 이상 나오지 않을 뿐입니다.
- **추정하지 말고 측정합니다.** 문서의 결과는 실행에서 나옵니다(`corpus/results.json`, 차등 테스트 출력, `bench/results/`). 상태는 언제나 실행이 정하며 손으로 정하지 않습니다.
- **지식마다 한 곳.** 프로그램의 사실은 프론트엔드에, Nest의 의미는 번역기에, 네트워크에서의 동작은 런타임에 둡니다. [동작 원리](./how-it-works)를 참고하세요.

## 차등 테스트 케이스 추가 {#adding-difftest-cases}

`difftest/cases/<app>.json`에 객체를 추가합니다. 케이스에는 기대 응답을 적지 않으며, 매 실행마다 oracle이 만듭니다.

```json [difftest/cases/hello-world.json]
{ "name": "matching If-None-Match is 304", "method": "GET", "path": "/",
  "headers": { "If-None-Match": "W/\"c-Lve95gjOVATpfV8EL5X4nxwjKHE\"" } }
```

| 필드 | 필수 | 의미 |
| --- | --- | --- |
| `name` | 예 | 출력에 표시 |
| `method` | 예 | HTTP 메서드, 그대로 보냄 |
| `path` | 예 | 원래 요청 대상, 다시 인코딩하지 않고 보냄 |
| `headers` | 아니요 | 요청 헤더(배열 값은 헤더를 두 번 보냄) |
| `body` | 아니요 | 요청 본문 문자열 |
| `concurrent` | 아니요 | n개를 동시에 보내고 multiset으로 비교 |
| `stdout` | 아니요 | `true`: 각 서버가 stdout에 출력한 것도 비교 |
| `mask` | 아니요 | 양쪽 응답에서 치환할 정규식. 매 실행마다 달라지는 값에만 사용 |

## 차등 테스트 앱 추가 {#adding-a-difftest-app}

1. `difftest/apps/<app>/`를 평범한 Nest 앱(`package.json`, `tsconfig.json`, `tsconfig.build.json`, `nest-cli.json`, `src/main.ts`)으로 만들고, `hello-world`처럼 `@nestjs/*`와 `typescript` 버전을 고정합니다. nest-ultrafast를 위한 것은 아무것도 추가하지 않습니다. 앱을 바꾸지 않는 것이 핵심입니다.
2. 러너가 `PORT`로 포트를 지정하므로 포트는 `PORT`에서 읽습니다(`app.listen(process.env.PORT ?? <n>)`, 또는 `ConfigService`의 `get('PORT')`).
3. 루트에서 `npm install`을 실행합니다. `difftest/apps/*` glob으로 앱이 npm 워크스페이스가 됩니다.
4. `difftest/cases/<app>.json`을 추가합니다.
5. 앱에 프로세스 환경 변수(env 파일 외에 배포 환경이 설정하는 변수)가 필요하면 문자열 객체 하나로 된 `difftest/cases/<app>.env.json`을 추가합니다. 두 서버 모두에 주어집니다([검증](./verification#variables-of-the-process)).

## 패키지 추가 {#adding-a-package}

[패키지: 패키지 추가하기](./packages#adding-a-package)를 참고하세요. 프론트엔드, 번역기, 런타임에 각각 모듈 하나, 차등 테스트 앱 하나, 그리고 진단 레퍼런스의 패키지 행이 필요합니다.

## 이 사이트 {#this-site}

문서 사이트는 자체 `package.json`을 가진 `site/`에 있습니다(저장소의 npm 워크스페이스가 아닙니다).

```bash
cd site
npm ci
npm run dev          # local preview with hot reload
npm run build        # static site in site/.vitepress/dist
npm run check-links  # every internal link and #anchor of the build
```

영어 페이지는 `site/src/`에, 한국어 번역은 `site/src/ko/`에 있습니다. 페이지를 바꾸는 pull request는 번역도 함께 바꾸는 것이 좋습니다. 사이트는 `.github/workflows/pages.yml`이 GitHub Pages에 배포합니다.

## 릴리스 {#releases}

릴리스는 메인테이너가 만듭니다. `v<version>` 태그를 push하면 `.github/workflows/release.yml`이 여섯 플랫폼 모두의 CLI와 엔진을 빌드하고, npm 패키지 일곱 개를 패킹하고, 모든 플랫폼에서 설치해 실행해 본 뒤에야 배포하고 GitHub Release를 만듭니다. 워크플로를 `dry_run`으로 직접 실행하면 배포만 `npm publish --dry-run`으로 바꿔 나머지를 모두 실행합니다. 처음 한 번 하는 npm 설정과 모든 단계는 [docs/releasing.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/releasing.md)에 있습니다.
