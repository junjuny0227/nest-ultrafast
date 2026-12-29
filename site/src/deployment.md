---
title: Check, targets and Docker
description: The platforms nest-ultrafast ships for, nest-ultrafast check, cross builds with --target, and a NestJS application as one binary in a distroless Docker image.
---

# Check, targets and Docker

Once nest-ultrafast is a devDependency ([Getting started](./getting-started#installation)), three more things come with it: a check that reports without building, builds for another platform, and images that hold nothing but the binary.

## Platforms

| Platform | npm package | Release build |
| --- | --- | --- |
| macOS arm64 | `@nest-ultrafast/darwin-arm64` | on a macOS arm64 runner, signed ad hoc |
| macOS x64 | `@nest-ultrafast/darwin-x64` | on a macOS Intel runner, signed ad hoc |
| Linux x64, glibc | `@nest-ultrafast/linux-x64-gnu` | on Ubuntu 22.04, so glibc 2.35 or newer is enough |
| Linux arm64, glibc | `@nest-ultrafast/linux-arm64-gnu` | on Ubuntu 22.04 (arm64), likewise |
| Linux x64, musl | `@nest-ultrafast/linux-x64-musl` | static: Alpine, distroless, `FROM scratch` |
| Linux arm64, musl | `@nest-ultrafast/linux-arm64-musl` | static, likewise |

The `nest-ultrafast` package lists all six as optional dependencies, and npm downloads only the one whose `os`, `cpu` and `libc` match the machine, the way esbuild, Biome and SWC ship their binaries. When `npx nest-ultrafast` runs, its launcher makes the same choice (on Linux it tells glibc from musl the way npm does) and starts that package's CLI with the same arguments. If the package is missing, because of `--omit=optional` or a `node_modules` copied from another machine, the launcher names it and exits 2.

::: info Windows
Windows is not supported yet. The runtime does not handle shutdown signals there, so `enableShutdownHooks()` would silently never run the application's hooks, a difference from Nest the project does not allow. On Windows the launcher says so and points to **WSL2**, where the Linux packages work, or **Docker**.
:::

## Check without building

```bash
npx nest-ultrafast check            # or --app path/to/app
```

`check` runs everything `build` runs before it writes anything: the frontend's type check and diagnostics, the DI wiring check, the lowering, and the Rust `--native` would print. Then it stops: no engine, no cargo, nothing written. It fits a CI step or a pre-commit hook.

| Exit status | Meaning |
| --- | --- |
| 0 | `build` will succeed; prints a summary such as `` nest-ultrafast: /path/to/app is supported (1 module, 3 controllers, 0 providers, 13 routes); `nest-ultrafast build` builds it `` (packages, if any, are listed after the routes) |
| 1 | `build` would fail; prints the same located [diagnostics](./diagnostics) a build prints, word for word |
| 2 | nest-ultrafast could not look at the application: no directory at `--app`, no Node.js, no frontend, or a usage error |

Since 0.3.0, `check --json` prints the same outcome as one JSON document on stdout, with the same exit status, for tools that read it: see [machine-readable output](./diagnostics#machine-readable-output).

## Build for another platform

A build only attaches the program to an engine, and the program is the same for every platform. So building for another platform needs that platform's engine and nothing else: no cross compiler, no cargo. A Mac or a glibc Linux CI runner can make the static Linux binary a minimal container runs.

```bash
npm ci
npm i --no-save --force @nest-ultrafast/linux-x64-musl@0.19.0   # the version of your nest-ultrafast
npx nest-ultrafast build --target linux-x64-musl --out dist/app-linux
```

The target's engine comes from its `@nest-ultrafast/<platform>` package, which npm installs only for the machine it runs on. The install line is the one form that works:

- `npm i -D @nest-ultrafast/linux-x64-musl` fails with `EBADPLATFORM`, and so does adding `--os`, `--cpu` or `--libc`: npm applies those to optional dependencies only.
- `npm i -D --force` installs it but saves it in `package.json`, and then every later `npm install` and `npm ci` fails with `EBADPLATFORM`.
- `npm i --no-save --force` changes neither `package.json` nor the lockfile. The next plain `npm install` removes the package again, so in CI run it after `npm ci`.

When the package is missing, the build's error prints that command with the exact version, which must equal the CLI's. `NEST_ULTRAFAST_ENGINE` can name an engine file instead.

- The six platforms above are the possible values; anything else is a usage error that lists them.
- The engine found must be an executable of the target (Mach-O or ELF, the cpu, glibc or musl), or the build stops before writing anything; a musl engine is not taken for a `-gnu` target.
- `darwin-*` targets need a macOS host, because the output must be signed with `codesign`.
- `--target` cannot be combined with `--native`: the cargo build compiles for its own machine.
- Pick a `-musl` target for distroless static or `scratch` images; a `-gnu` binary needs an image with glibc, such as `gcr.io/distroless/cc-debian13`.
- Only npm was tried for installing another platform's package; with pnpm, its `supportedArchitectures` setting is the likely route, untested.

Built with `--target` on a Mac, `hello-world` for `linux-x64-musl` and `linux-arm64-musl` answered all 28 of its difftest cases like real Nest inside `alpine:3` and `gcr.io/distroless/static-debian12` containers, and the arm64 build also ran in a `FROM scratch` image of 4.08 MB.

## Docker

[`examples/docker`](https://github.com/junjuny0227/nest-ultrafast/tree/main/examples/docker) builds a Nest application into an image that holds only its binary:

| Stage | Image | What happens |
| --- | --- | --- |
| build | `node:24-alpine` | `npm ci` installs the app's dependencies, `nest-ultrafast` among them; Alpine uses musl, so npm picks `@nest-ultrafast/linux-x64-musl` or `linux-arm64-musl` for the build machine's cpu. `npx nest-ultrafast build` writes `dist/app`. |
| final | `gcr.io/distroless/static-debian13:nonroot` | Only `dist/app`, copied to `/app`, running as `nonroot` and listening on 3000. The musl engine is static, so the binary needs no libc. |

```bash
# in the app's directory, next to package.json
cp path/to/nest-ultrafast/examples/docker/Dockerfile path/to/nest-ultrafast/examples/docker/Dockerfile.dockerignore .
docker build -t my-app .
docker run --rm --init -p 3000:3000 my-app
```

The `hello-world` image was 10.7 MB, with no Node.js, no `node_modules`, no shell and no package manager. There is no Rust toolchain anywhere and no `nest build` step: the CLI reads the TypeScript sources itself.

- **`docker stop`.** As PID 1, the binary handles `SIGTERM` only if the application calls `enableShutdownHooks()`, and then runs its hooks as Nest does. Since 0.18.0 (M23) it goes on answering while they run, and with `@nestjs/platform-express` 12.7.0 or later those answers carry `Connection: close`. Otherwise the signal is ignored, as it is for `node` as PID 1, and Docker kills the container when the stop timeout runs out (exit 137). Run it with `docker run --init`: in the test, `hello-world` then stopped in 0.13 s with exit 143.
- **Applications on Fastify** (M23, since 0.18.0). `app.listen(port)` listens on `localhost` only, as Fastify does, so nothing outside the container reaches it: write `app.listen(port, '0.0.0.0')`. `enableShutdownHooks()` is refused there, so stop it with `--init`.
- **The lockfile.** A `package-lock.json` written by npm 11 against the npm registry lists all six platform packages, whichever machine wrote it, so a lockfile committed on a Mac works in this Linux build. With 0.1.0 from the registry, a lockfile written on macOS by npm 11.20.0 gave `npm ci` in `node:24-alpine` (linux-arm64-musl) and `node:24-bookworm-slim` (linux-arm64-gnu) exactly the matching package, and both built and served `hello-world` with no cargo.
- **The other cpu.** `docker build --platform linux/amd64` (or `linux/arm64`) runs the build stage under emulation, and npm installs the musl package for that cpu.
- **Building on the host.** `Dockerfile.target` only copies a binary in: build it with `--target linux-x64-musl` (or `linux-arm64-musl`) on the host, then `docker build -f Dockerfile.target -t my-app .`.
- **Unreleased builds.** To try a build that is not on npm, the Dockerfile also installs packed tarballs from a `nest-ultrafast-packages/` directory when it exists; without the directory that step does nothing and `npm ci` is all it takes. See the example's [README](https://github.com/junjuny0227/nest-ultrafast/blob/main/examples/docker/README.md#testing-unreleased-packages).
