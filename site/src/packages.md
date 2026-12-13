---
title: Packages
description: The official NestJS packages nest-ultrafast supports, their pinned versions, what is translated, and how a package is added.
---

# Packages

Since M5, official packages are supported one by one, each by a module of its own. Three are supported today:

| Package | Versions | What runs with it (pinned) |
| --- | --- | --- |
| `@nestjs/serve-static` | 12.1.1 | `express` (any 5.x, as the core), `serve-static` 2.2.1, `send` 1.2.1, `mime-types` 3.0.2, `mime-db` 1.54.0 |
| `@nestjs/cache-manager` | 12.0.5 | `cache-manager` 7.2.9, `keyv` 5.6.0 |
| `@nestjs/event-emitter` | 12.0.3 | `eventemitter2` 6.4.9 |

Every other package fails the build with [`NU0005`](./diagnostics#nu0005) where it is used.

## Version policy

A package's support is written against, and difftested with, **exact versions**. The frontend reads the installed `package.json` next to the declaration it resolved, and also the packages the support reproduces, resolved the way Node loads them. Any other version fails the build with [`NU0010`](./diagnostics#nu0010) at the call, rather than produce a binary that may answer differently:

```txt
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports 12.1.1
  --> src/app.module.ts:4:21
   = help: nest-ultrafast supports @nestjs/serve-static 12.1.1
```

::: warning Lockless installs
A sample installed without a lockfile resolves its dependencies' ranges again. A version the support does not list (for example a `keyv` 5.6.1 under `cache-manager`'s `^5.6.0`) then fails that app's build with `NU0010`. Supporting a new version means rerunning the difftest against it and adding it to the list.
:::

## @nestjs/serve-static

`ServeStaticModule.forRoot(...options)` with `rootPath` (also computed from `__dirname` or `import.meta.url`), `serveRoot`, `useGlobalPrefix`, `exclude` and the `serveStaticOptions` of `express.static` (`fallthrough`, `redirect`, `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge`, `immutable`, `acceptRanges`).

The runtime reproduces serve-static 2.2.1 and `send` 1.2.1 byte for byte: content types, `ETag`, `Last-Modified`, `Cache-Control`, conditional requests, ranges, `HEAD`, index files, extensions, dotfiles, directory redirects, path traversal, the `index.html` fallback with `exclude`, and how its errors reach Nest's exception filter or Express's 404. The middleware is mounted where Nest mounts it: after the routes, in `ServeStaticModule`'s `onModuleInit`.

**Not yet:** `forRootAsync()`, `renderPath`, `setHeaders`, `transformIndexHtml`, regular expressions in `exclude`.

## @nestjs/cache-manager

```ts [difftest/apps/cache-manager/src/app.module.ts]
@Module({
  // A global cache whose entries live a minute unless a handler says otherwise.
  imports: [CacheModule.register({ isGlobal: true, ttl: 60_000 }), ItemsModule, StoreModule, LocalModule],
})
export class AppModule {}
```

- `CacheModule.register()` with `ttl` (milliseconds) and `isGlobal`; each `register()` call is a cache of its own.
- The in-memory cache injected as `@Inject(CACHE_MANAGER)` or by the `Cache` class, with `get`, `set`, `del` and `clear`. TTLs and expiry are computed as Keyv computes them.
- `CacheInterceptor` on controllers, handlers or as `APP_INTERCEPTOR` (by class), and `@CacheTTL()` and `@CacheKey()`. Keys come from `request.originalUrl` of `GET` requests; the interceptor sets `X-Cache: HIT` or `MISS`.

**Not yet:** `registerAsync()`, cache stores (`stores`), other `register()` options (`max`, `namespace`, `refreshThreshold`, ...), a `@CacheKey()` factory.

## @nestjs/event-emitter

- `EventEmitterModule.forRoot()` (global by default) with `global`.
- `emit` and `emitAsync` of the injected `EventEmitter2`.
- `@OnEvent()` listeners in providers and controllers with a string event, `priority` and `prependListener`, subscribed at bootstrap in the real loader's order. Each listener is wrapped so that its error is logged and stops nothing.

**Not yet:** wildcards and the other emitter options, `async`/`nextTick`/`promisify` listeners, `suppressErrors: false`, array or symbol events.

## One module per package, in each half

| Half | File | What it knows |
| --- | --- | --- |
| frontend | `frontend/lib/packages/<name>.mjs` | which exports it handles, which versions are supported, how the call's options are read and checked |
| translate | `crates/nest-ultrafast-translate/src/packages/<name>.rs` | what the package means to the program: whole-program checks, what its modules provide and export, the Rust code for what it mounts, creates and subscribes |
| runtime | `crates/nest-ultrafast-runtime/src/packages/<name>/` | what the package does while the app runs |

Each half has a **registry** (`PACKAGES` in `frontend/lib/packages/index.mjs` and in `crates/nest-ultrafast-translate/src/packages/mod.rs`). The core asks the registry and never names a package; the runtime core provides extension points (`middleware::Layer`, container factories, interceptors), not packages.

Options must be literals the build can read: a string, number, boolean, `null` or `undefined`, an array or object literal of them, a `const` holding one, or for a path, `join`/`resolve`/`dirname` over `__dirname`, `import.meta.url` or `process.cwd()`. Each unsupported option is a diagnostic of its own, naming it.

## Adding a package

1. `frontend/lib/packages/<name>.mjs`: export `{ specifier, versions, runtime, help, modules }`, read each option and report every one you do not support, naming it. Add it to `PACKAGES`.
2. `crates/nest-ultrafast-translate/src/packages/<name>.rs`: implement `Package`, parse the options into a typed struct with `deny_unknown_fields`, and add it to `PACKAGES`.
3. `crates/nest-ultrafast-runtime/src/packages/<name>/`: the behavior, against the core's extension points; compare its helpers with Node in a `tests/` file where they are ports of npm code.
4. A difftest app that uses every supported option, the corpus app's cases, and the package's row in the diagnostics reference.
