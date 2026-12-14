# A NestJS app in Docker, as one nest-ultrafast binary

`Dockerfile` builds an unchanged NestJS application with nest-ultrafast and ships it on
[distroless static](https://github.com/GoogleContainerTools/distroless): an image of about
11 MB holding the application binary and nothing to run it with. There's no Node, no
`node_modules`, no shell and no package manager, and it runs as a non-root user.

```
# in the app's directory, next to package.json
cp path/to/nest-ultrafast/examples/docker/Dockerfile path/to/nest-ultrafast/examples/docker/Dockerfile.dockerignore .
npm i -D nest-ultrafast
docker build -t my-app .
docker run --rm -p 3000:3000 my-app
```

## How it works

| Stage | Image | What happens |
|---|---|---|
| `build` | `node:24-alpine` | `npm ci` installs the app's dependencies, `nest-ultrafast` among its devDependencies. Alpine uses musl, so npm picks `@nest-ultrafast/linux-x64-musl` or `linux-arm64-musl`, whichever matches the build machine's cpu. `npx nest-ultrafast build` turns the TypeScript sources into `dist/app`. |
| final | `gcr.io/distroless/static-debian13:nonroot` | Only `dist/app` is copied in. The musl engine is a static executable, so the app binary is too and needs no libc. It runs as `nonroot` (uid 65532) and listens on 3000, the port the Nest starter's `app.listen(process.env.PORT ?? 3000)` uses. |

There's no Rust toolchain anywhere. The npm package already contains the prebuilt engine,
and the build attaches the app's compiled program to it. You also don't need a `nest
build` or `tsc` step, because `nest-ultrafast build` reads the TypeScript sources itself.

`Dockerfile.dockerignore` sits next to the Dockerfile, and Docker uses it in place of a
`.dockerignore`. It keeps `node_modules`, `dist`, `.git` and `.env` files out of the build
context.

The image gets the build machine's cpu. `docker build --platform linux/amd64` (or
`linux/arm64`) asks for the other one: the build stage then runs under emulation, and its
npm installs the musl package for that cpu.

`docker stop` sends SIGTERM. As PID 1, the binary handles it only if the app calls
`enableShutdownHooks()`, in which case its hooks run as they do in Nest. Otherwise the
signal is ignored, as it is for `node` as PID 1, and Docker kills the container when the
stop timeout runs out (exit 137). To stop on SIGTERM without hooks, use `docker run
--init`; in our test that stopped hello-world in 0.1 s with exit 143.

## The lockfile

`npm ci` installs exactly what `package-lock.json` lists. A lockfile written by npm 11
against the npm registry lists all six `@nest-ultrafast/<platform>` packages, whichever
machine wrote it, so a lockfile committed on a Mac works in this Linux build. If `npm ci`
reports `Missing: @nest-ultrafast/linux-…-musl from lock file`, the lockfile was written
against a registry that lacked that package; run `npm install` once against the npm
registry and commit the result.

This was checked with 0.1.0 from the npm registry: a `package-lock.json` written on
macOS by npm 11.20.0 listed all six platform packages, and `npm ci` from it in
`node:24-alpine` (linux-arm64-musl) and `node:24-bookworm-slim` (linux-arm64-gnu)
installed exactly the matching package and built and served `hello-world` with no cargo.

## Testing unreleased packages

The normal path is `npm ci` with `nest-ultrafast` in the app's devDependencies. To try a
build that is not on npm, the Dockerfile also takes packed tarballs:

```
# in a nest-ultrafast checkout: build the musl binaries for the cpu (on Linux, or in a
# rust container), stage them in dist-bin/linux-<cpu>-musl/, then
node scripts/npm/pack.mjs --platforms linux-arm64-musl
# into the app, without listing nest-ultrafast in its package.json
mkdir path/to/app/nest-ultrafast-packages
cp target/npm/nest-ultrafast-0.1.0.tgz target/npm/nest-ultrafast-linux-arm64-musl-0.1.0.tgz path/to/app/nest-ultrafast-packages/
```

When `nest-ultrafast-packages/` exists, the step after `npm ci` installs the main package
and the musl package for the image's cpu from it. Without the directory the step does
nothing, so the same Dockerfile serves both paths. `scripts/release/docker-e2e.sh` is the
tarball path end to end; CI runs it on Linux x64, and the release workflow runs it on x64
and arm64 before publishing.

## The other way: build on the host with `--target`

`nest-ultrafast build --target <platform>` attaches the program to another platform's
prebuilt engine, so the Linux binary can be made on a Mac or a glibc Linux box. In that
case the image only has to receive the file. `Dockerfile.target` does exactly that (FROM,
COPY, ENTRYPOINT), and `Dockerfile.target.dockerignore` sends nothing else to Docker:

```
npx nest-ultrafast build --target linux-x64-musl   # linux-arm64-musl for arm64 hosts
docker build -f Dockerfile.target -t my-app .
```

The target platform's engine comes from its npm package. If that package isn't installed,
the CLI prints the npm command that installs it. Choose a `-musl` target for distroless
static or `scratch`. A `-gnu` binary needs glibc, so it needs an image that has it, such as
`gcr.io/distroless/cc-debian13`.
