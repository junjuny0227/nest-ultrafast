---
title: 검사, 타깃, Docker
description: nest-ultrafast가 배포하는 플랫폼, nest-ultrafast check, --target 크로스 빌드, 그리고 distroless Docker 이미지에 바이너리 하나로 담은 NestJS 애플리케이션.
---

# 검사, 타깃, Docker

nest-ultrafast를 devDependency로 설치하면([시작하기](./getting-started#installation)) 세 가지가 더 따라옵니다. 빌드하지 않고 보고하는 검사, 다른 플랫폼용 빌드, 그리고 바이너리 말고는 아무것도 없는 이미지입니다.

## 플랫폼 {#platforms}

| 플랫폼 | npm 패키지 | 릴리스 빌드 |
| --- | --- | --- |
| macOS arm64 | `@nest-ultrafast/darwin-arm64` | macOS arm64 러너에서, ad hoc 서명 |
| macOS x64 | `@nest-ultrafast/darwin-x64` | macOS Intel 러너에서, ad hoc 서명 |
| Linux x64, glibc | `@nest-ultrafast/linux-x64-gnu` | Ubuntu 22.04에서 빌드하므로 glibc 2.35 이상이면 충분 |
| Linux arm64, glibc | `@nest-ultrafast/linux-arm64-gnu` | Ubuntu 22.04(arm64)에서, 위와 같음 |
| Linux x64, musl | `@nest-ultrafast/linux-x64-musl` | 정적 링크: Alpine, distroless, `FROM scratch` |
| Linux arm64, musl | `@nest-ultrafast/linux-arm64-musl` | 정적 링크, 위와 같음 |

`nest-ultrafast` 패키지는 여섯 개 모두를 optional dependency로 나열하고, npm은 머신의 `os`, `cpu`, `libc`에 맞는 하나만 내려받습니다. esbuild, Biome, SWC가 바이너리를 배포하는 방식과 같습니다. `npx nest-ultrafast`를 실행하면 런처가 같은 선택을 하고(Linux에서는 npm과 같은 방법으로 glibc와 musl을 구분합니다) 그 패키지의 CLI를 같은 인자로 실행합니다. `--omit=optional`로 설치했거나 다른 머신의 `node_modules`를 복사해서 패키지가 없으면, 런처는 빠진 패키지 이름을 알려 주고 상태 코드 2로 종료합니다.

::: info Windows
Windows는 아직 지원하지 않습니다. 런타임이 Windows의 종료 시그널을 처리하지 않아서 `enableShutdownHooks()`가 애플리케이션의 훅을 조용히 실행하지 않게 되는데, 이는 프로젝트가 허용하지 않는 Nest와의 차이입니다. Windows에서 런처는 그렇게 알리고 Linux 패키지가 동작하는 **WSL2**나 **Docker**를 안내합니다.
:::

## 빌드 없이 검사 {#check-without-building}

```bash
npx nest-ultrafast check            # or --app path/to/app
```

`check`는 `build`가 무언가를 쓰기 전까지 하는 일을 모두 실행합니다. 프론트엔드의 타입 검사와 진단, DI 연결 검사, lowering, 그리고 `--native`가 출력할 Rust까지입니다. 거기서 멈추므로 엔진도 cargo도 쓰지 않고 아무것도 쓰지 않습니다. CI 단계나 pre-commit 훅에 알맞습니다.

| 종료 상태 | 의미 |
| --- | --- |
| 0 | `build`가 성공합니다. `` nest-ultrafast: /path/to/app is supported (1 module, 3 controllers, 0 providers, 13 routes); `nest-ultrafast build` builds it `` 같은 요약을 출력합니다(패키지가 있으면 라우트 뒤에 나열) |
| 1 | `build`가 실패합니다. 빌드가 출력하는 것과 글자 그대로 같은, 위치가 표시된 [진단](./diagnostics)을 출력합니다 |
| 2 | 애플리케이션을 살펴볼 수 없습니다. `--app`에 디렉터리가 없거나, Node.js나 프론트엔드가 없거나, 사용법 오류입니다 |

0.3.0부터 `check --json`이 같은 결과를 같은 종료 상태로 stdout에 JSON 문서 하나로 출력해, 도구가 읽을 수 있습니다. [기계가 읽는 출력](./diagnostics#machine-readable-output)을 참고하세요.

## 다른 플랫폼용 빌드 {#build-for-another-platform}

빌드는 프로그램을 엔진에 붙일 뿐이고, 프로그램은 모든 플랫폼에서 같습니다. 그래서 다른 플랫폼용으로 빌드할 때는 그 플랫폼의 엔진만 있으면 되고, 크로스 컴파일러도 cargo도 필요 없습니다. Mac이나 glibc Linux CI 러너에서 최소 컨테이너가 실행할 정적 Linux 바이너리를 만들 수 있습니다.

```bash
npm ci
npm i --no-save --force @nest-ultrafast/linux-x64-musl@0.17.2   # the version of your nest-ultrafast
npx nest-ultrafast build --target linux-x64-musl --out dist/app-linux
```

타깃의 엔진은 그 플랫폼의 `@nest-ultrafast/<platform>` 패키지에서 오는데, npm은 실행 중인 머신의 것만 설치합니다. 위의 설치 명령이 동작하는 유일한 형태입니다.

- `npm i -D @nest-ultrafast/linux-x64-musl`은 `EBADPLATFORM`으로 실패하고, `--os`, `--cpu`, `--libc`를 붙여도 마찬가지입니다. npm은 이 옵션을 optional dependency에만 적용합니다.
- `npm i -D --force`는 설치는 되지만 `package.json`에 저장하므로, 이후의 모든 `npm install`과 `npm ci`가 `EBADPLATFORM`으로 실패합니다.
- `npm i --no-save --force`는 `package.json`도 lockfile도 바꾸지 않습니다. 다음번 일반 `npm install`이 그 패키지를 다시 지우므로, CI에서는 `npm ci` 다음에 실행하세요.

패키지가 없으면 빌드 오류가 정확한 버전과 함께 이 명령을 출력하며, 그 버전은 CLI의 버전과 같아야 합니다. 대신 `NEST_ULTRAFAST_ENGINE`으로 엔진 파일을 지정할 수도 있습니다.

- 가능한 값은 위의 여섯 플랫폼이며, 그 밖의 값은 여섯 개를 나열하는 사용법 오류입니다.
- 찾은 엔진은 타깃의 실행 파일(Mach-O 또는 ELF, cpu, glibc 또는 musl)이어야 하며, 아니면 아무것도 쓰기 전에 빌드가 멈춥니다. `-gnu` 타깃에 musl 엔진을 쓰지도 않습니다.
- `darwin-*` 타깃은 결과물을 `codesign`으로 서명해야 하므로 macOS 호스트가 필요합니다.
- `--target`은 `--native`와 함께 쓸 수 없습니다. cargo 빌드는 자기 머신용으로만 컴파일합니다.
- distroless static이나 `scratch` 이미지에는 `-musl` 타깃을 고르세요. `-gnu` 바이너리에는 `gcr.io/distroless/cc-debian13`처럼 glibc가 있는 이미지가 필요합니다.
- 다른 플랫폼의 패키지 설치는 npm으로만 해 봤습니다. pnpm에서는 `supportedArchitectures` 설정이 유력한 방법이지만 테스트하지 않았습니다.

Mac에서 `--target`으로 빌드한 `hello-world`는 `linux-x64-musl`과 `linux-arm64-musl` 모두 `alpine:3`과 `gcr.io/distroless/static-debian12` 컨테이너 안에서 차등 테스트 케이스 28개 전부를 실제 Nest와 똑같이 응답했고, arm64 빌드는 4.08 MB의 `FROM scratch` 이미지에서도 실행됐습니다.

## Docker {#docker}

[`examples/docker`](https://github.com/junjuny0227/nest-ultrafast/tree/main/examples/docker)는 Nest 애플리케이션을 그 바이너리만 담은 이미지로 빌드합니다.

| 단계 | 이미지 | 하는 일 |
| --- | --- | --- |
| build | `node:24-alpine` | `npm ci`가 `nest-ultrafast`를 포함한 앱의 의존성을 설치합니다. Alpine은 musl을 쓰므로 npm은 빌드 머신의 cpu에 맞춰 `@nest-ultrafast/linux-x64-musl`이나 `linux-arm64-musl`을 고릅니다. `npx nest-ultrafast build`가 `dist/app`을 씁니다. |
| final | `gcr.io/distroless/static-debian13:nonroot` | `/app`으로 복사한 `dist/app`만 담고, `nonroot`로 실행하며 3000번 포트에서 대기합니다. musl 엔진은 정적 링크라서 바이너리에 libc가 필요 없습니다. |

```bash
# in the app's directory, next to package.json
cp path/to/nest-ultrafast/examples/docker/Dockerfile path/to/nest-ultrafast/examples/docker/Dockerfile.dockerignore .
docker build -t my-app .
docker run --rm --init -p 3000:3000 my-app
```

`hello-world` 이미지는 10.7 MB였고, Node.js도 `node_modules`도 셸도 패키지 매니저도 없습니다. 어디에도 Rust 툴체인이 없고 `nest build` 단계도 없습니다. CLI가 TypeScript 소스를 직접 읽습니다.

- **`docker stop`.** PID 1인 바이너리는 애플리케이션이 `enableShutdownHooks()`를 호출할 때만 `SIGTERM`을 처리하고, 그때는 Nest처럼 훅을 실행합니다. `main`에서는(M23) 훅이 실행되는 동안에도 계속 응답하며, `@nestjs/platform-express` 12.7.0부터는 그 응답에 `Connection: close`가 붙습니다. 그렇지 않으면 PID 1인 `node`와 마찬가지로 시그널을 무시하고, Docker는 stop 타임아웃이 지나면 컨테이너를 강제 종료합니다(exit 137). `docker run --init`으로 실행하세요. 테스트에서 `hello-world`는 그때 0.13초 만에 exit 143으로 멈췄습니다.
- **Fastify 애플리케이션**(M23, `main`에 있음). `app.listen(port)`는 Fastify처럼 `localhost`에서만 listen하므로 컨테이너 밖에서 닿을 수 없습니다. `app.listen(port, '0.0.0.0')`으로 쓰세요. 거기서는 `enableShutdownHooks()`가 거부되므로 `--init`으로 멈추세요.
- **lockfile.** npm 11이 npm 레지스트리를 상대로 쓴 `package-lock.json`은 어느 머신에서 썼든 여섯 플랫폼 패키지를 모두 나열하므로, Mac에서 커밋한 lockfile이 이 Linux 빌드에서도 동작합니다. 레지스트리의 0.1.0으로 확인했을 때, macOS에서 npm 11.20.0이 쓴 lockfile로 `node:24-alpine`(linux-arm64-musl)과 `node:24-bookworm-slim`(linux-arm64-gnu)에서 `npm ci`를 하면 각각 맞는 패키지만 설치됐고, 둘 다 cargo 없이 `hello-world`를 빌드해 서비스했습니다.
- **다른 cpu.** `docker build --platform linux/amd64`(또는 `linux/arm64`)는 build 단계를 에뮬레이션으로 실행하고, npm은 그 cpu의 musl 패키지를 설치합니다.
- **호스트에서 빌드.** `Dockerfile.target`은 바이너리를 복사해 넣기만 합니다. 호스트에서 `--target linux-x64-musl`(또는 `linux-arm64-musl`)로 빌드한 뒤 `docker build -f Dockerfile.target -t my-app .`을 실행하세요.
- **배포 전 빌드.** npm에 없는 빌드를 시험하려면, `nest-ultrafast-packages/` 디렉터리가 있을 때 Dockerfile이 거기서 패킹한 tarball도 설치합니다. 디렉터리가 없으면 그 단계는 아무것도 하지 않고 `npm ci`만으로 충분합니다. 예제의 [README](https://github.com/junjuny0227/nest-ultrafast/blob/main/examples/docker/README.md#testing-unreleased-packages)를 참고하세요.
