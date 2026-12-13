---
title: 벤치마크
description: 같은 앱을 Node.js 위의 실제 Nest, 네이티브 빌드, 엔진 빌드로 비교합니다. 시작 시간, 메모리, 처리량, 지연 시간, 빌드 시간과 측정 방법, 한계.
---

# 벤치마크

벤치마크는 Node.js 위의 실제 Nest를 같은 애플리케이션의 두 빌드와 비교합니다. `nest-ultrafast build --native`(프로그램에서 출력한 Rust를 cargo로 컴파일)와 `nest-ultrafast build`(기본값인 엔진 모드: 미리 빌드한 엔진에 프로그램을 붙임)입니다. 하네스, 측정 방법, 모든 표와 원시 결과는 [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md)에 있고, 이 페이지는 그 요약입니다.

```bash
cargo install oha --version 1.17.0 --locked               # the load generator, once
npm ci
node corpus/run.mjs --app 01-cats-app --mode engine       # once: fetches the corpus app
node bench/run.mjs                                        # about 12 minutes; --quick checks the harness in 2 to 3
```

## 측정하는 것 {#what-is-measured}

`bench/run.mjs`는 커밋된 리비전을 `git archive`로 꺼내 그곳에서 CLI와 엔진을 릴리스 모드로 빌드하고, 애플리케이션 네 개를 세 방식으로 빌드합니다. difftest 앱 `hello-world`, `params`, `pipeline`과 nestjs/nest의 `01-cats-app` 샘플입니다(샘플은 포트와 tsconfig `types` 두 곳을 고쳤고, 세 빌드 모두 같은 소스를 씁니다). 앱마다 라우트 두 개로, 문자열 응답부터 가드 세 개, 인터셉터 세 개, `ValidationPipe` 실패까지 다룹니다. 측정 전에 모든 라우트는 각 빌드에서 Node와 같은 상태 코드, `content-type`, 본문으로 응답해야 합니다.

- **빌드 시간과 크기**: `tsc`, 엔진 빌드, 처음 하는 네이티브 빌드와 다시 하는 네이티브 빌드.
- **시작 시간과 유휴 메모리**: spawn부터 첫 정상 응답까지. 빌드마다 한 번 버린 뒤 10번 실행하며, 준비 500 ms 뒤의 RSS.
- **부하**: [oha](https://github.com/hatoo/oha) 1.17.0, 연결 50개, keep-alive, 워밍업 2초와 측정 5초, 라우트와 빌드마다 새 서버로 3번 반복하며 빌드 순서를 돌립니다. 처리량, p50·p99 지연 시간, 최대 RSS, 서버가 쓴 CPU 코어 수.

## 결과 {#results}

리비전 `1f3fc26`에서 한 번 실행한 결과입니다([표](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-13-1f3fc26.md), [원시 JSON](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-13-1f3fc26.json)). 네 앱에 걸친 중앙값이며, 처리량은 같은 라우트의 Node 대비 비율입니다.

| | Node.js | 네이티브(`--native`) | 엔진(기본값) |
| --- | ---: | ---: | ---: |
| spawn 후 준비까지 | 160~194 ms | 6.0~6.9 ms | 8.3~9.4 ms |
| 유휴 RSS | 99~107 MiB | 3.0~3.3 MiB | 6.5~7.1 MiB |
| 부하 중 최대 RSS(`pipeline` 제외) | 133~158 MiB | 4.7~5.0 MiB | 8.3~8.6 MiB |
| 처리량, Node 대비 배수 | 1 | 0.97~1.55 | 0.84~1.46 |
| 부하 중 서버 CPU 코어 | 1.01~1.04 | 1.39~2.63 | 1.33~2.61 |
| 빌드 | `tsc` 0.34~0.39초 | 처음 7.7~9.3초, 다시 빌드 0.9~1.6초 | 0.51~0.57초 |
| 결과물 | JavaScript 8.6~37.5 KiB, 그리고 Node.js와 `node_modules` | 1.35~1.60 MiB | 2.65~2.70 MiB |

| 라우트 | Node req/s | 네이티브 req/s | 엔진 req/s |
| --- | ---: | ---: | ---: |
| `hello-world` `GET /` | 60,986 | 94,703 | 88,783 |
| `hello-world` `GET /info` | 55,329 | 70,122 | 70,362 |
| `params` `GET /users/42/posts/7` | 53,931 | 63,232 | 62,984 |
| `params` `POST /body` | 47,467 | 69,945 | 69,978 |
| `pipeline` `GET /items`(가드 3개, 인터셉터 3개) | 42,731 | 41,589 | 35,791 |
| `pipeline` `POST /items`(`ValidationPipe` 400) | 27,877 | 28,611 | 27,065 |
| `01-cats-app` `GET /cats/1` | 40,831 | 45,894 | 42,972 |
| `01-cats-app` `POST /cats`(가드 403) | 45,047 | 62,837 | 58,582 |

- **시작 시간과 메모리.** 두 바이너리 모두 Node보다 17~32배 빨리 준비되고 메모리를 약 15~35분의 1만 씁니다. 엔진은 네이티브 빌드보다 1.6~3.0 ms 늦게 시작하고 약 3.5 MiB를 더 쓰는데, 런타임 전체와 지원하는 모든 패키지를 담고 시작할 때 프로그램을 디코딩하기 때문일 가능성이 큽니다(프로파일링하지 않음).
- **처리량.** 요청이 대부분 HTTP, 라우팅, 파라미터, JSON인 곳에서는 두 바이너리 모두 Node보다 많이 처리합니다. 요청마다 가드 세 개, 인터셉터 세 개, (`POST`는) DTO 검증까지 실행하는 `pipeline`에서는 Node보다 빠르지 않습니다.
- **엔진과 네이티브.** 라우트에 따라 0~14% 느립니다. 시간이 공유 런타임에서 쓰이는 곳(`/info`, `params`의 두 라우트)에서는 같고, `hello-world` `GET /`와 cats 라우트에서 6~7%, `pipeline` `POST`에서 5%, `pipeline` `GET /items`에서 14% 느립니다. 네이티브 빌드는 컴파일된 코드를 실행하지만 엔진은 프로그램을 VM에서 해석하므로, 요청당 애플리케이션 코드가 많을수록 차이가 커집니다.
- **코어.** 서버는 10코어 중 최대 2.6코어를 썼습니다. HTTP·본문 파싱과 라우팅은 병렬로 실행되지만, 요청의 핸들러, 파이프, 가드, 인터셉터는 [realm](./how-it-works#concurrency-promises-and-the-realm-lock)이라는 락 하나 아래에서 Node의 이벤트 루프처럼 한 번에 한 요청씩 실행됩니다.
- **지연 시간.** p99는 `pipeline`의 `POST`(셋 모두 6% 이내)를 뺀 모든 라우트에서 두 바이너리가 더 낮고, p50은 더 낮지 않습니다. `pipeline`은 앱의 설계상(`TraceService`가 모든 이벤트를 보관) 세 빌드 모두에서 메모리가 늘어납니다.

## 보여 주지 않는 것 {#what-it-does-not-show}

- **다른 작업과 함께 쓴 머신 한 대.** Apple M5(성능 코어 4개, 효율 코어 6개), 32 GiB, macOS 27.2.1, Node.js v24.21.0, rustc 1.98.1. 클라이언트와 서버가 같은 머신에서 loopback으로 통신했고, 그동안 다른 에이전트가 빌드와 테스트를 돌렸습니다(1분 부하 평균 2.4~6.2). Node가 가장 크게 흔들렸습니다. `hello-world`와 `params`에서 Node의 첫 반복은 나머지 두 번보다 13~51% 빨랐습니다. 절대 수치는 다른 머신으로 옮겨 가지 않으며, 비율도 대략적으로만 옮겨 갑니다.
- **포화 상태이지 처리 시간이 아님.** 닫힌 루프의 연결 50개에서 지연 시간은 대부분 대기 시간입니다.
- **I/O 없는 작은 앱**, 기본 설정으로 프로세스 하나에서 실행한 Node, 그리고 몇 퍼센트 차이는 가려낼 수 없는 5초짜리 실행.

이유를 포함한 전체 목록은 [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md#what-the-numbers-do-not-show)에 있습니다.
