---
title: 기여하기
description: nest-ultrafast 개발 방법. 저장소 구조, 실행할 검사, 차등 테스트 케이스·앱·패키지·문서를 추가하는 방법.
---

# 기여하기

nest-ultrafast는 [GitHub](https://github.com/junjuny0227/nest-ultrafast)에서 개발하며 **Apache-2.0** 라이선스입니다.

## 문제 보고하기 {#reporting-a-problem}

[New issue](https://github.com/junjuny0227/nest-ultrafast/issues/new/choose)에는 양식이 두 개 있습니다.

- **[Unsupported API or construct](https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml)**: `nest build`로는 빌드되는 애플리케이션의 빌드를 막는 `NU` 진단 하나. 직접 열 일은 드뭅니다. 실패한 `check`나 `build`가 코드, 위치, 메시지, 패키지, 소스 줄, 버전을 채운 링크를 출력하기 때문입니다([진단 보고하기](./diagnostics#reporting-a-diagnostic)).
- **[Different from NestJS](https://github.com/junjuny0227/nest-ultrafast/issues/new?template=difference.yml)**: 빌드한 바이너리가 같은 애플리케이션을 Nest로 실행했을 때와 다르게 요청에 응답하는 경우. 아무 경고도 없기 때문에 이 프로젝트에서 가장 심각한 종류의 버그입니다. 프로젝트의 규칙은 근사하지 말고 빌드를 실패시키는 것입니다. 요청, 두 응답, 빌드 모드, 그리고 최소 애플리케이션이나 저장소 링크를 적어 주세요.

질문(사용법, 무엇이 지원되는지, 진단이 무슨 뜻인지)은 [Discussions](https://github.com/junjuny0227/nest-ultrafast/discussions/categories/q-a)에 남겨 주세요. 그 밖의 것, 예를 들어 CLI나 프론트엔드의 충돌, 설치 문제, 이 문서의 오류는 빈 이슈로 열어도 됩니다.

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
                                  fastify/ (Nest on Fastify), wire.rs and payload.rs (a
                                  connection's bytes and a request's body, as Node reads them),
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
difftest/schedule.mjs             the lines @nestjs/schedule's jobs write, both programs started at one instant
difftest/wire.mjs                 the bytes of raw connections against Nest (its rows are in wire-rows.mjs)
difftest/ws.mjs, io.mjs           WebSocket gateways on ws and on Socket.IO (rows in ws-rows.mjs and io-rows.mjs)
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

### 모듈 맵 {#module-map}

저장소의 각 부분이 무엇인지, 그 주 파일 링크와 함께 정리했습니다.

| 경로 | 내용 |
|---|---|
| [`crates/nest-ultrafast-cli`](https://github.com/junjuny0227/nest-ultrafast/blob/main/crates/nest-ultrafast-cli/src/main.rs) | `nest-ultrafast` 바이너리: 프론트엔드를 실행하고, 진단을 출력하고, 번역기를 호출하고, 프로그램을 엔진에 붙여 서명하거나(`engine.rs`), `--native`에서는 `<app>/.nest-ultrafast/`를 쓰고 `cargo build`를 실행합니다(`build.rs`). `check`(`check.rs`), `--target` 플랫폼(`target.rs`), 설치본이나 체크아웃에서 프론트엔드·엔진·런타임의 위치(`paths.rs`) |
| [`crates/nest-ultrafast-translate`](https://github.com/junjuny0227/nest-ultrafast/blob/main/crates/nest-ultrafast-translate/src/lib.rs) | IR 타입(`ir.rs`), Nest의 의미(`nest.rs`), DI 와이어링 검사(`wiring.rs`), 두 백엔드를 위한 LIR로의 lowering(`lower.rs`), LIR에서 출력하는 네이티브 백엔드의 Rust(`codegen.rs`, 본문은 `codegen/body.rs`), `packages/` |
| [`crates/nest-ultrafast-lir`](https://github.com/junjuny0227/nest-ultrafast/blob/main/crates/nest-ultrafast-lir/src/lib.rs) | 두 백엔드가 공유하는 lowering된 프로그램(LIR): 타입, 버전 검사를 갖춘 JSON 코덱, `verify`, 그리고 그것을 엔진에 붙이는 페이로드 형식(`payload.rs`, Mach-O 서명 처리 포함) |
| [`crates/nest-ultrafast-engine`](https://github.com/junjuny0227/nest-ultrafast/blob/main/crates/nest-ultrafast-engine/src/lib.rs) | 기본 빌드의 미리 빌드한 엔진: 런타임과 바이트코드 VM(`vm.rs`), LIR로 앱을 조립하는 부분(`app.rs`), 지원하는 패키지의 엔진 쪽(`packages/`) |
| [`crates/nest-ultrafast-runtime`](https://github.com/junjuny0227/nest-ultrafast/blob/main/crates/nest-ultrafast-runtime/src/lib.rs) | 엔진이 담고 `--native` 앱이 링크하는 것: `js/`(값, promise, 타이머, `JSON`, `util.inspect`, RxJS `map`/`tap`), `realm.rs`, `di.rs`, `router.rs`, `body.rs`, `querystring.rs`, `express.rs`, `exception.rs`, `pipeline.rs`, `pipes.rs`, `validation.rs`, `serializer.rs`, `middleware.rs`, `cors.rs`(`app.enableCors()`의 `cors` 미들웨어), `server.rs`(hyper), `io.rs`(하나뿐인 tokio 런타임, 데이터베이스 I/O), `pg/`(node-pg처럼 동작하는 Postgres 클라이언트), `signal.rs`, `env.rs`(`process.env`), `log.rs`(Nest의 `Logger`와 그 레벨, M15부터 애플리케이션 자체의 로거도), `boot.rs`(M15: 애플리케이션 값, 연산으로서의 `NestFactory.create()`와 `app.*`), `settings.rs`(M15: Express의 설정, proxy-addr을 쓰는 `trust proxy`), `packages/`(M15부터 cookie-parser도). 0.18.0(M23)부터 `fastify/`(Express의 것과 나란히 있는 Fastify의 라우팅, 바디 파서, 쿼리, 응답, listen, 정적 파일, 뷰), `wire.rs`(소켓과 hyper 사이: 헤드와 본문 프레이밍을 Node의 파서처럼 검사하고, Node가 거부하는 것에 응답하고, 연결을 끝냄), `payload.rs`(요청 본문을 읽는 유일한 곳: 파서나 multer가 요구할 때 읽고 그 제한까지만 보관) |
| [`frontend/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/frontend/index.mjs) | TypeScript 프론트엔드(Node, typescript 6.0.3): `project.mjs`(`nest build`처럼 로드하고, TypeScript 5 앱의 tsconfig는 TypeScript 5의 규칙으로 읽음), `symbols.mjs`, `collect.mjs`, `loadorder.mjs`, `handler.mjs`, `bootstrap.mjs`, `fastify.mjs`(M23: 어떤 애플리케이션이 Fastify에서 실행되는지, 거기서 무엇을 거부하는지), `diagnostics.mjs`, `packages/` |
| [`difftest/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/difftest.md) | `run.mjs`(차등 테스트, 기본은 엔진 모드, cargo 빌드는 `--native`), `lib.mjs`(코퍼스와 공유), `wiring.mjs`, `shutdown.mjs`, `observe.mjs`(`@nestjs/observe`의 로그 줄), `startup.mjs`(시작할 때 `main.ts`가 하는 일), `logs.mjs`(애플리케이션의 `Logger` 줄), `schedule.mjs`(예약 작업이 쓰는 줄, M17부터), `wire.mjs`(원시 연결의 바이트, 행은 `wire-rows.mjs`에, M23부터), `apps/<app>/`(코드를 바꾸지 않은 Nest 앱 111개, 케이스가 있는 것 100개, 0.18.0(M23)부터; M22에서는 91개와 84개, M17에서는 73개와 69개, M16에서는 66개와 65개), `cases/<app>.json`과 `cases/<app>.env.json`(앱의 프로세스 변수) |
| [`corpus/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/README.md) | nestjs/nest 샘플 39개: `apps.toml`, `run.mjs`(`--mode engine`, `native`, `both`), `cases/`, 생성되는 `results.json` |
| [`corpus/real/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md) | 실제 앱 코퍼스: `apps.toml`에 커밋으로 고정한 GitHub 앱 42개(M15부터 저장소 밖의 캐시로 가져옴: `~/.cache/nest-ultrafast/corpus-real`, 또는 `NEST_ULTRAFAST_REAL_CACHE`, `XDG_CACHE_HOME`, `run.mjs --cache <dir>`; 전에는 `corpus/.cache/real`), `run.mjs`(가져오기, Nest 11 버전 올리기, 설치, `check --json`, 검사가 `NU0000`에서 멈추는 곳에서는 앱 자체의 `tsc`), `attribute.mjs`, `analyze.mjs`(순위를 매긴 블로커), `test.mjs`, 생성되는 `results.json` |
| [`bench/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md) | Node, 네이티브, 엔진 빌드의 벤치마크: `run.mjs`, `config.json`, `results/` |
| [`compat/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/compat/README.md) | nestjs/nest 자체 테스트를 포팅하는 계획. 아직 포팅한 것 없음 |
| [`spikes/js-interop/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/spikes/js-interop/README.md) | JS 인터롭 스파이크의 프로토타입: Rust 호스트 안의 QuickJS, Boa, V8을 Node와 비교, 자체 Cargo 워크스페이스, CI 밖([보고서](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/design/js-interop-spike.md)) |
| [`docs/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md) | 아키텍처, 진단, difftest, 벤치마크, 릴리스; `design/`(JS 인터롭 스파이크) |
| [`npm/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/npm/nest-ultrafast/package.json) | npm 패키지: `nest-ultrafast`(런처 `bin/nest-ultrafast.mjs`, `lib/platform.mjs`, 플랫폼 표 하나뿐인 `lib/platforms.json`)와 `@nest-ultrafast/<platform>` 템플릿; `test/launcher.test.mjs` |
| [`scripts/npm/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/npm/pack.mjs) | `pack.mjs`는 `dist-bin/<platform>/`에서 패키지 일곱 개를 조립해 묶으며 모든 바이너리를 검사합니다. `registry.mjs`는 쓰고 버리는 로컬 레지스트리(verdaccio)를 실행합니다 |
| [`scripts/release/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/release/publish.mjs) | 릴리스의 단계: `stage.sh`, `version.mjs`, `publish.mjs`(릴리스 워크플로 밖에서는 dry run), `e2e.sh`와 `compare.mjs`(설치, Rust 없이 빌드, 실제 Nest와 비교), `docker-e2e.sh` |
| [`scripts/ci/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/ci/nest-new.mjs) | `nest-new.mjs`: 새 `nest new` 앱을 만들어 검사하고, 두 모드로 빌드하고, 실제 Nest와 비교합니다. `drift.mjs`: 지원하는 각 범위 안의 최신 버전을 설치하고 두 모드에서 check와 차등 테스트를 실행합니다 |
| [`examples/docker/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/examples/docker/README.md) | distroless 위의 바이너리 하나인 Nest 앱: `Dockerfile`(이미지 안에서 빌드)과 `Dockerfile.target`(`--target` 빌드를 복사) |
| [`.github/workflows/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/.github/workflows/ci.yml) | `ci.yml`(모든 push), `nest-new.yml`(모든 push와 pull request, 그리고 매일 새 `nest new` 앱), `drift.yml`(범위 안의 최신 버전, 매일), `release.yml`(빌드, 패키징, 테스트, 배포; [docs/releasing.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/releasing.md)), `pages.yml`(문서 사이트) |

## 검사 {#checks}

CI는 `main`에 대한 모든 push와 모든 pull request에서 이 명령을 실행합니다. 매일 또는 수동으로 실행한다고 표시한 것은 예외입니다.

```bash
cargo test --workspace                                      # unit + end-to-end tests (needs npm install)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
npm run difftest                                            # = node difftest/run.mjs: all 103 apps with cases against real Nest, engine mode (builds the release engine first)
node difftest/run.mjs hello-world                           # one app
node difftest/wiring.mjs                                    # NU0009 against Nest's startup errors
node difftest/shutdown.mjs                                  # enableShutdownHooks() against Nest (Unix)
node difftest/observe.mjs                                   # @nestjs/observe's log lines against Nest's
node difftest/startup.mjs                                   # main.ts at startup: stdout, Logger lines, exit status, hosts
node difftest/logs.mjs                                      # the application's Logger lines against Nest's
node difftest/schedule.mjs                                  # the lines scheduled jobs write against Nest's (M17)
node difftest/wire.mjs                                      # raw connections against Nest's: heads, bodies, closing (M23)
node difftest/ws.mjs                                        # gateways on ws (M24)
node difftest/io.mjs                                        # gateways on Socket.IO (M24)
node difftest/run.mjs --native                              # the same eight with build --native
node difftest/wiring.mjs --native
node difftest/shutdown.mjs --native
node difftest/observe.mjs --native
node difftest/startup.mjs --native
node difftest/logs.mjs --native
node difftest/schedule.mjs --native
node difftest/wire.mjs --native
node difftest/ws.mjs --native
node difftest/io.mjs --native
node scripts/ci/nest-new.mjs --cli 12 --mode both           # a fresh nest new app, both modes (the nest new workflow)
node scripts/ci/drift.mjs                                   # daily, not per push: the newest in-range versions in a scratch copy, both modes (the drift workflow; network, ~4.5 min on an M5)
node --test npm/test/launcher.test.mjs                      # the npm launcher (= npm run npm:test)
npm run corpus                                              # = node corpus/run.mjs: by hand: all 39 samples in both modes (network on first run; rewrites corpus/results.json; CI rebuilds the matching apps)
node corpus/run.mjs --app 01-cats-app --mode engine         # by hand: one app, one mode (engine, native or both)
node --test corpus/real/test.mjs                            # the real-app corpus harness (no network; in CI too)
node --test difftest/jwt.test.mjs                           # the JWT comparison and its negative controls (9 tests; in CI too)
node corpus/real/run.mjs                                    # by hand: the 42 real GitHub apps (network, ~47 GB of disk; rewrites corpus/real/results.json)
node corpus/real/analyze.mjs --write                        # by hand: the blocker tables of corpus/real/README.md, from results.json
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
