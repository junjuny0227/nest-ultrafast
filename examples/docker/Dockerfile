# syntax=docker/dockerfile:1
#
# A NestJS application as one nest-ultrafast binary on a minimal image
# (examples/docker/README.md). Put this file and Dockerfile.dockerignore in the app's
# directory, next to package.json, and build there:
#
#   docker build -t my-app .
#   docker run --rm -p 3000:3000 my-app

# Build stage: Node on Alpine. Alpine is musl, so npm installs
# @nest-ultrafast/linux-<x64|arm64>-musl, whose engine is a static executable, and so is
# the application binary made from it: it needs no libc, no Node, nothing in the image.
FROM node:24-alpine AS build
WORKDIR /app

# The dependencies, in a layer of their own: rebuilt only when package*.json change.
# nest-ultrafast is a devDependency of the app; npm ci installs it with the binaries for
# this image's cpu. No Rust toolchain is involved anywhere.
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund

# Until nest-ultrafast is on npm: the tarballs from `node scripts/npm/pack.mjs` in
# ./nest-ultrafast-packages/ (the main package and linux-<cpu>-musl) are installed here.
# Without that directory this copies only package.json and installs nothing; once the
# app lists nest-ultrafast in its devDependencies, npm ci above is all it takes.
COPY package.json nest-ultrafast-package[s] /tmp/nest-ultrafast-packages/
RUN cd /tmp/nest-ultrafast-packages \
 && if ls nest-ultrafast-*.tgz > /dev/null 2>&1; then \
      case "$(uname -m)" in x86_64) cpu=x64 ;; aarch64) cpu=arm64 ;; *) echo "no nest-ultrafast package for $(uname -m)" >&2; exit 1 ;; esac \
      && cd /app \
      && npm install --no-save --no-audit --no-fund \
           /tmp/nest-ultrafast-packages/nest-ultrafast-[0-9]*.tgz \
           "/tmp/nest-ultrafast-packages/nest-ultrafast-linux-$cpu-musl-"*.tgz; \
    fi \
 && rm -rf /tmp/nest-ultrafast-packages

# The sources, then the build: TypeScript in, dist/app out (`nest-ultrafast build`
# reads the sources itself; no `nest build`/tsc step is needed).
COPY . .
RUN npx nest-ultrafast build

# Run stage: distroless static, no shell, no package manager, a non-root user
# (nonroot, uid 65532). The application binary is the only file added.
FROM gcr.io/distroless/static-debian13:nonroot
COPY --from=build /app/dist/app /app
USER nonroot:nonroot
# What main.ts passes to app.listen(): `process.env.PORT ?? 3000` in a Nest starter.
EXPOSE 3000
ENTRYPOINT ["/app"]
