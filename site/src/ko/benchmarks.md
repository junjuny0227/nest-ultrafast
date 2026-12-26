---
title: 벤치마크
description: PostgreSQL(Prisma, TypeORM)을 쓰는 같은 앱을 Node.js 위의 실제 Nest, 엔진 빌드, 네이티브 빌드로 비교합니다. 시작 시간, 메모리, 크기, 처리량, 지연 시간, 빌드 시간과 측정 방법, 한계.
---

# 벤치마크

벤치마크는 Node.js 위의 실제 Nest를 같은 애플리케이션의 두 빌드와 비교합니다. `nest-ultrafast build`(기본값인 엔진 모드: 미리 빌드한 엔진에 프로그램을 붙임)와 `nest-ultrafast build --native`(프로그램에서 출력한 Rust를 cargo로 컴파일)입니다. 하네스, 측정 방법, 모든 표와 원시 결과는 [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md)에 있고, 이 페이지는 그 요약입니다.

```bash
cargo install oha --version 1.17.0 --locked               # the load generator, once
npm ci
node bench/run.mjs                                        # the db suite, about 15 minutes; --quick checks the harness
node bench/charts.mjs bench/results/<date>-<rev>-db.json  # one SVG chart per metric
```

## 측정하는 것 {#what-is-measured}

`bench/run.mjs`는 커밋된 리비전을 `git archive`으로 꺼내 그곳에서 CLI와 엔진을 릴리스 모드로 빌드하고, difftest 앱 세 개를 세 방식으로 빌드합니다. 이 앱들의 응답, SQL 문, 테이블 내용은 이미 [차등 테스트](./verification)가 Node 위의 Nest와 비교합니다. `orm-prisma-relations`(Prisma 7.10.1: 관계를 include한 `findMany`, 중첩 관계를 읽는 `findUnique`), `orm-typeorm-qb`(TypeORM 1.1.3: 쿼리 빌더 inner join, `getManyAndCount`를 쓰는 left join), `orm-typeorm-write`(목록, `UPDATE`가 되는 `findOneBy` + `save`, `INSERT ... RETURNING`이 되는 `save(create())`)입니다.

PostgreSQL 18.7(`embedded-postgres`)은 같은 머신에서 `fsync=off`로 실행되고, 서버를 띄울 때마다 앱의 시드 데이터베이스를 새로 복사해 씁니다. 앱마다 연결 10개짜리 풀을 쓰며, `pg_stat_activity`로 보니 부하 중 세 빌드 모두 연결 10개를 열었습니다. 고친 곳은 하나입니다. Prisma 앱의 `max: 1`(difftest가 문장 로그 순서를 고정하려고 둔 값)을 세 빌드 모두에서 `max: 10`으로 바꿨습니다. 측정 전에 모든 라우트는 각 빌드에서 Node와 같은 상태 코드, `content-type`, 본문으로 응답해야 합니다.

- **시작 시간과 유휴 메모리**: spawn부터 데이터베이스를 읽는 라우트의 첫 정상 응답까지. 빌드마다 한 번 버린 뒤 10번 실행하며, 준비 500 ms 뒤의 RSS.
- **크기**: 바이너리. Node는 `dist/`와 앱이 실행 중에 필요한 `node_modules`(Node.js 자체는 세지 않음).
- **부하**: [oha](https://github.com/hatoo/oha) 1.17.0, 연결 50개, keep-alive, 워밍업 2초와 측정 5초, 라우트와 빌드마다 새 서버와 새 데이터베이스로 3번 반복하며 빌드 순서를 돌립니다. 처리량, p50·p99 지연 시간, 최대 RSS, 서버가 쓴 CPU 코어 수.
- **빌드 시간**: `tsc`, 엔진 빌드, 처음 하는 네이티브 빌드와 다시 하는 네이티브 빌드.

## 결과 {#results}

리비전 `374c06a`에서 한 번 실행한 결과입니다([표](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-17-374c06a-db.md), [원시 JSON](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-17-374c06a-db.json)). Apple M5(10코어, 32 GiB, macOS 27.2.1), Node.js v26.13.0이며, 그동안 다른 빌드나 테스트는 돌리지 않았습니다. 중앙값이고, 범위는 세 앱에 걸친 값, 처리량은 같은 라우트의 Node 대비 비율입니다.

|  | Node.js(실제 Nest) | 엔진(`nest-ultrafast build`, 기본값) | 네이티브(`--native`) |
| --- | ---: | ---: | ---: |
| spawn 후 준비까지(첫 DB 읽기 포함) | 233~247 ms | 18~19 ms | 14~17 ms |
| 유휴 RSS | 107~133 MiB | 23~28 MiB | 5~14 MiB |
| 부하 중 최대 RSS | 277~290 MiB | 32~37 MiB | 15~22 MiB |
| 결과물 크기 | 36.6~96.7 MiB(`dist/` + `node_modules`), 그리고 Node.js | 12.30~12.38 MiB | 3.07~9.58 MiB |
| 처리량, Node 대비 배수 | 1 | 0.85~1.54 | 0.87~1.53 |
| 부하 중 서버 CPU 코어 | 1.0~1.1 | 1.6~3.0 | 1.6~3.0 |
| 빌드 | `tsc` 0.47~0.59초 | 0.64~0.75초 | 처음 15~51초, 다시 빌드 1.4~2.1초 |

| 라우트 | Node req/s | 엔진 req/s | 네이티브 req/s | p50 / p99 ms (Node, 엔진, 네이티브) |
| --- | ---: | ---: | ---: | ---: |
| `orm-prisma-relations` `GET /workspaces/o1/members` | 10,489 | 12,983 | 13,250 | 3.3 / 10.3, 3.7 / 6.8, 3.7 / 6.7 |
| `orm-prisma-relations` `GET /boards/1` | 5,438 | 8,377 | 8,313 | 6.7 / 18.7, 5.8 / 10.4, 5.8 / 10.4 |
| `orm-typeorm-qb` `GET /qb/articles/by-category/1` | 16,022 | 13,681 | 13,905 | 2.1 / 6.3, 3.3 / 6.2, 3.2 / 6.1 |
| `orm-typeorm-qb` `GET /qb/blogs/paged` | 8,208 | 8,345 | 8,261 | 3.9 / 10.9, 6.1 / 8.2, 6.2 / 8.6 |
| `orm-typeorm-write` `GET /notes` | 17,275 | 19,651 | 19,356 | 2.1 / 6.2, 2.4 / 4.9, 2.4 / 5.1 |
| `orm-typeorm-write` `PUT /notes/1/vote` | 5,830 | 6,990 | 6,824 | 6.0 / 18.5, 7.1 / 10.8, 7.3 / 11.0 |
| `orm-typeorm-write` `POST /notes` | 12,032 | 14,873 | 14,271 | 3.0 / 9.0, 3.3 / 4.7, 3.4 / 4.8 |

![Startup to the first good response: orm-prisma-relations node 247, engine 19, native 17; orm-typeorm-qb node 238, engine 19, native 16; orm-typeorm-write node 233, engine 18, native 14 ms](../../../bench/results/2026-12-17-374c06a-db-startup.svg)

![Idle RSS: orm-prisma-relations node 133, engine 28, native 14; orm-typeorm-qb node 109, engine 23, native 5; orm-typeorm-write node 107, engine 23, native 5 MiB](../../../bench/results/2026-12-17-374c06a-db-idle-rss.svg)

![Peak RSS under load: orm-prisma-relations node 290, engine 37, native 22; orm-typeorm-qb node 277, engine 32, native 15; orm-typeorm-write node 282, engine 35, native 18 MiB](../../../bench/results/2026-12-17-374c06a-db-load-rss.svg)

![Artifact size (Node: dist + node_modules): orm-prisma-relations node 96.7, engine 12.4, native 9.6; orm-typeorm-qb node 36.6, engine 12.3, native 3.1; orm-typeorm-write node 36.6, engine 12.3, native 3.1 MiB](../../../bench/results/2026-12-17-374c06a-db-size.svg)

![Requests per second: orm-prisma-relations GET /workspaces/o1/members node 10,489, engine 12,983, native 13,250; orm-prisma-relations GET /boards/1 node 5,438, engine 8,377, native 8,313; orm-typeorm-qb GET /qb/articles/by-category/1 node 16,022, engine 13,681, native 13,905; orm-typeorm-qb GET /qb/blogs/paged node 8,208, engine 8,345, native 8,261; orm-typeorm-write GET /notes node 17,275, engine 19,651, native 19,356; orm-typeorm-write PUT /notes/1/vote node 5,830, engine 6,990, native 6,824; orm-typeorm-write POST /notes node 12,032, engine 14,873, native 14,271](../../../bench/results/2026-12-17-374c06a-db-throughput.svg)

![p50 / p99 latency in ms: orm-prisma-relations GET /workspaces/o1/members node 3.3/10.3, engine 3.7/6.8, native 3.7/6.7; orm-prisma-relations GET /boards/1 node 6.7/18.7, engine 5.8/10.4, native 5.8/10.4; orm-typeorm-qb GET /qb/articles/by-category/1 node 2.1/6.3, engine 3.3/6.2, native 3.2/6.1; orm-typeorm-qb GET /qb/blogs/paged node 3.9/10.9, engine 6.1/8.2, native 6.2/8.6; orm-typeorm-write GET /notes node 2.1/6.2, engine 2.4/4.9, native 2.4/5.1; orm-typeorm-write PUT /notes/1/vote node 6.0/18.5, engine 7.1/10.8, native 7.3/11.0; orm-typeorm-write POST /notes node 3.0/9.0, engine 3.3/4.7, native 3.4/4.8](../../../bench/results/2026-12-17-374c06a-db-latency.svg)

- **기본 빌드의 결과물.** 12.3 MiB 파일 하나가 spawn 후 18~19 ms 만에 첫 데이터베이스 쿼리에 응답하고(Node: 233~247 ms), 유휴 시 23~28 MiB(Node: 107~133 MiB), 부하 중 최대 32~37 MiB(Node: 277~290 MiB)를 씁니다. Node에는 37~97 MiB의 `dist/`와 `node_modules`, 그리고 Node.js가 필요합니다.
- **처리량은 데이터베이스가 정합니다.** PostgreSQL이 서버, 부하 생성기와 10코어를 나눠 쓰고, 모든 빌드가 연결 10개로 접속합니다. 초당 요청 수는 Node의 0.85~1.54배(엔진)로, 라우트 7개 중 5개에서 앞서고 하나에서 같으며 TypeORM의 inner join에서는 뒤집니다. 바이너리의 이점은 처리량보다 시작 시간, 메모리, 크기에서 드러납니다.
- **0.17.2, 0.17.1과 0.17.0 비교.** 위 결과는 그보다 앞선 리비전의 것입니다. Node의 쿼리 순서를 지키면서(0.17.1) 처리량이 줄었고, 0.17.2가 대부분 되찾습니다. 같은 머신에서 버전마다 한 번 실행했을 때, 0.17.0과 비교한 기본 빌드의 초당 요청 수 중앙값은 0.17.1과 0.17.2 순서로 `POST /notes` -11.6%와 +1.1%, `PUT /notes/1/vote` -14.9%와 -0.9%, `GET /qb/blogs/paged` -14.8%와 +1.1%, `GET /boards/1` -10.4%와 -4.4%입니다. 나머지 라우트 세 개는 0.17.2에서 0.17.0과 1.6% 이내로 같습니다. 여기서 1~2% 차이는 오차입니다. 두 번째 실행은 0.17.0을 재는 동안 방해를 받아(Node의 처리량도 최대 30% 감소) 넣지 않았습니다.
- **엔진과 네이티브.** 부하 중에는 모든 라우트에서 서로 4.2% 이내입니다. 네이티브 바이너리는 1.5~3 ms 빨리 시작하고 메모리를 15~18 MiB 덜 쓰며, 크기는 12.3 MiB 대신 3.1 MiB(TypeORM) 또는 9.6 MiB(쿼리 컴파일러를 넣은 Prisma)입니다. 대가는 cargo 빌드입니다(처음 빌드 시 TypeORM 15초, Prisma 51초).
- **지연 시간.** p99는 모든 라우트에서 두 바이너리가 더 낮고(4.7~10.4 ms 대 6.2~18.7 ms), p50은 Prisma의 `GET /boards/1`에서만 더 낮고 나머지에서는 0.3~2.3 ms 높습니다.

## 보여 주지 않는 것 {#what-it-does-not-show}

- **데이터베이스까지 한 머신.** oha, PostgreSQL, 서버가 도는 동안 1분 부하 평균은 4.8~8.0이었습니다. 절대 수치는 다른 머신으로 옮겨 가지 않으며, 비율도 대략적으로만 옮겨 갑니다. 데이터베이스가 따로 있는 머신에서 `fsync`를 켜고 테이블이 더 크면 쿼리가 느려지고, 서버 자체의 속도는 더 덜 중요해집니다.
- **풀 크기 하나**(10)에 클라이언트 연결 50개, 처리 시간이 아니라 포화 상태의 지연 시간, 기본 설정으로 프로세스 하나에서 실행한 Node, 그리고 몇 퍼센트 차이는 가려낼 수 없는 5초짜리 실행.
- **앱 세 개, 라우트 일곱 개.** Prisma 쓰기는 없습니다(실행 한 번에 Prisma 스키마 하나).

이유를 포함한 전체 목록은 [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md#what-the-numbers-do-not-show)에 있습니다.

## 기록: 데이터베이스 없이 실행한 2026-12-13 결과 {#history-the-2026-12-13-run-without-a-database}

첫 실행은 I/O 없는 앱 네 개(`hello-world`, `params`, `pipeline`, nestjs/nest의 `01-cats-app`, 지금은 `node bench/run.mjs --suite http`)를 리비전 `1f3fc26`에서 측정했습니다. M14가 엔진에 Prisma의 쿼리 컴파일러를 넣기 전이고, Node.js v24.21.0이었으며, 다른 에이전트가 머신에 부하를 주고 있었습니다([표](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-13-1f3fc26.md)). 네 앱에 걸친 중앙값입니다.

| | Node.js | 네이티브(`--native`) | 엔진(기본값) |
| --- | ---: | ---: | ---: |
| spawn 후 준비까지 | 160~194 ms | 6.0~6.9 ms | 8.3~9.4 ms |
| 유휴 RSS | 99~107 MiB | 3.0~3.3 MiB | 6.5~7.1 MiB |
| 부하 중 최대 RSS(`pipeline` 제외) | 133~158 MiB | 4.7~5.0 MiB | 8.3~8.6 MiB |
| 처리량, Node 대비 배수 | 1 | 0.97~1.55 | 0.84~1.47 |
| 부하 중 서버 CPU 코어 | 1.01~1.04 | 1.39~2.63 | 1.33~2.61 |
| 빌드 | `tsc` 0.34~0.39초 | 처음 7.7~9.3초, 다시 빌드 0.9~1.6초 | 0.51~0.57초 |
| 결과물 | JavaScript 8.6~37.5 KiB, 그리고 Node.js와 `node_modules` | 1.35~1.60 MiB | 2.65~2.70 MiB |

데이터베이스가 없을 때 두 바이너리는 요청이 대부분 HTTP, 라우팅, 파라미터, JSON인 곳에서 Node의 1.17~1.55배를 처리했고, `pipeline`(요청마다 가드 세 개, 인터셉터 세 개)에서는 Node보다 많이 처리하지 못했습니다. 자세한 내용은 [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md#earlier-run-the-http-suite-2026-12-13)에 있습니다.
