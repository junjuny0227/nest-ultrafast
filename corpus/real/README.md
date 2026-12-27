# Real-app corpus

The sample corpus (`corpus/apps.toml`, the 39 nestjs/nest samples) measures nest-ultrafast
against small apps written to show one feature each. This corpus measures it against
**real NestJS applications from GitHub**: products and services people run, pinned by
commit. Its purpose is data for ordering the next work: which packages and core features
block the most real apps, and whether supporting Nest 11 is worth a milestone.

Nothing here is committed from those repositories. `apps.toml` holds the repository URL,
the commit SHA, the license and what the app uses; `run.mjs` fetches each app into
`<cache>/<name>`, a cache directory outside this repository (see "Cache outside the
repository"), and writes what it measured to `results.json`.

## The apps

42 apps: **20 on Nest 12** (measured as they are) and **22 on Nest 11** (measured with
only their dependency versions bumped to Nest 12, marked `upgraded`). npm downloads of
`@nestjs/core` in the week before 2026-12-14 were 56% Nest 11, 28% Nest 12, 13% Nest 10, so
both matter. Licenses: MIT 18, AGPL-3.0 14, Apache-2.0 7, GPL-3.0 1, NOASSERTION 2 (twenty:
AGPL-3.0 except files marked Enterprise; e-invoice-eu: WTFPL). Sizes (non-test `.ts` lines
under the entry's `src`): S 6, M 17, L 11, XL 8, from 894 lines (e-invoice-eu) to 868k
(twenty). Adapters: Express 35, Fastify 7. Package managers: pnpm 19, npm 18, yarn 4 (one
Yarn 4), bun 1. 20 sit in a workspace or monorepo. The table under "Results" links each
app at its pinned commit.

Two `install_root`s differ from the scout's list, because the repository root is not a
workspace of the app: ToolJet installs in `server/`, corvo-nfse in `api/` (comments in
`apps.toml`). No app was dropped. competition-factory-server cannot be installed from its
repository alone (its pnpm overrides link three packages to sibling checkouts of the
author's, `link:../factory/...`), so it is recorded as `install_error` with that reason
rather than replaced.

Selection (by hand from GitHub repository searches on 2026-12-14): `@nestjs/core` in the
app's dependencies and a `NestFactory.create(` call; pushed in 2026, not archived, not a
fork; a product or service, not a library, framework, starter, tutorial or Nest sample (two
starter-like apps are kept and marked `starter = true` in `apps.toml`); installable without
a private registry; OSI licenses preferred (two NOASSERTION apps are kept on purpose, see
their notes); a spread of sizes, both adapters, ESM and CommonJS, and every package manager.
Nest 12 apps are measured as they are. Nest 11 apps get only their dependency versions
bumped to Nest 12 and are marked `upgraded`. Nest 10 and older are out of scope.

Each app's row in `apps.toml` also records its package manager and lockfile, the declared
`@nestjs/core` range, the adapter, its size, the packages it uses and the external services
its module wiring connects to at start (`needs`, a static judgement): only 3 of the 42 start
without a database or Redis, so this corpus stops at `check` and `build`. It has no
differential cases: an app whose real Nest dies without its database cannot match, and none
of the three that need no services builds yet (see "Results").

## Running it

```sh
node corpus/real/run.mjs                 # every app (5-6 min with checkouts and installs cached;
                                         # about an hour from scratch, network-bound)
node corpus/real/run.mjs --app kan       # one app (repeat --app for more); other results are kept
node corpus/real/run.mjs --no-build      # check only
node corpus/real/run.mjs --cache <dir>   # another cache directory
node corpus/real/analyze.mjs             # the blocker tables below, from results.json (and,
                                         # for before -> after, the previous one from git)
node corpus/real/analyze.mjs --write     # ... written into this README
node --test corpus/real/test.mjs         # the harness's own tests and negative controls
```

Prerequisites: `git`, `npm`, Node.js with `corepack` (pnpm and yarn come through it), `bun`
for the one bun app, the Rust toolchain, `npm install` at the repository root, network
access (GitHub and the npm registry) and disk: the checkouts with their `node_modules`
take about 47 GB for the 42 apps. Delete the cache directory to start over; delete one
app's directory to refetch it. This corpus is not part of per-push CI (42 external repositories, network-bound
installs, about an hour). CI runs only `node --test corpus/real/test.mjs` (the harness's
tests and negative controls, no network) in the `tests, rustfmt, clippy` job; there is no
scheduled workflow for the corpus itself, because a GitHub runner has about 14 GB of free
disk and the checkouts with their dependencies need about 47.

## Cache outside the repository

The cache is `$NEST_ULTRAFAST_REAL_CACHE`, else `nest-ultrafast/corpus-real` in the XDG
cache directory (`$XDG_CACHE_HOME`, else `~/.cache`); `--cache <dir>` overrides both, and
`results.json` writes it as `<cache>`. Until M15 it was `corpus/.cache/real`, inside this
repository, and that measured the repository too: TypeScript and Node look for a package in
every ancestor `node_modules` of an app, so a package an app does not install (or installs
without types) was found in the repository's own `node_modules`, and whatever
nest-ultrafast's difftest workspaces installed there changed the apps' results (M14: 4
NU0000 in dyrectorio, tooljet and hoppscotch).

Before it measures, `run.mjs` walks the cache's real path and its ancestors: a
`node_modules` there that holds `@types/*` or a package any app imports (`imports.packages`
in `results.json`) stops the run; one with other packages is a warning. On the measuring
machine the only one is an empty `~/node_modules`.

### Before → after the move

Before: the M14 measurement (`57473f4`, cache inside the repository). After: `969caaf`, the
cache moved with `mv` to `~/.cache/nest-ultrafast/corpus-real` (same disk; nothing was
reinstalled: every app's installed versions and `install.cached` are the same in both
files). Two code changes ship with the move. The version check (`frontend/lib/versions.mjs`)
now follows a package's dependencies from its real path, as Node does: under pnpm,
`node_modules/<pkg>` links to `node_modules/.pnpm/<pkg>@<version>/node_modules/<pkg>`, whose
siblings are its dependencies; the walk from the link missed them and found whatever an
ancestor `node_modules` held, the repository's own while the cache was inside it. And a rerun
removes incremental build state (git-ignored `*.tsbuildinfo` and `.rollup.cache`), so
workspace packages are built as in a fresh checkout (e-invoice-eu below).

40 apps without twenty: 1,202 → 1,211 diagnostics; NU0000 137 → 140, NU0010 272 → 273.
twenty is unchanged (70,717 NU0000). The same apps reach their modules (7). Changed apps:

| app | before → after | what changed |
|---|---:|---|
| dyrectorio | 2 → 1 | **gone** NU0000 `src/domain/utils.ts:4` TS2305 (`JsonNull` of the repository's typed `prisma` 7.10.1 over the app's untyped 5.1.0). Its own `tsc` now passes; the NU0000 left is the TS 5 → 6 checker difference. |
| hoppscotch | 8 → 7 | **gone** NU0000 `src/prisma/prisma.service.ts:34` TS2345 (two `@types/pg`, one the repository's) |
| tooljet | 20 → 18 | **gone** 2 NU0000 TS2617 in `src/modules/roles/{service,util.service}.ts` (the repository's `@types/lodash`) |
| ghostfolio | 2 → 9 | **new** 7 NU0000 TS2339 in `src/services/redis-cache/redis-cache.service.ts` (`stores`, `get`, `set`, `del`, `mdel`, `clear` on `Cache`). True: the Nest 12 bump installs `@nestjs/cache-manager` 12 without its `cache-manager` peer, and the repository's `cache-manager` 7.2.9 had filled the gap. The bump adds no packages, so this stays. |
| bookorbit, lemuria, nest-admin | +1 each | **new** NU0010 at `NestFactory.create()`: `@nestjs/core needs @nestjs/platform-express, which is not installed where Node would load it from`. True: Fastify / `@nestjs/platform-node` apps that do not install it; the repository's copy hid it. |
| orderrestro, scrape-dojo | 15 → 14, 226 → 225 | **gone, false before** NU0010 `@nestjs/core runs express 5.2.1`: Node loads express 5.3.0 beside `@nestjs/platform-express`'s real path (checked with `createRequire` from there); the walk from the link found the express 5.2.1 that the app installs for itself. Fixed by the real-path change. |
| e-invoice-eu | 29 → 34 | Its workspace package `@e-invoice-eu/core` (`rimraf dist && rollup -c`, `incremental: true`) is now built cold and has declarations: 3 NU0004 ``new` is supported for classes of this application only`` became 2 NU0004 on `this.logger` and 6 NU0007 "methods of `FormatFactoryService`/`MappingService`/`InvoiceService` are not supported yet" (located in `packages/core/dist/*.d.ts`). Before, the previous run's tsbuildinfo made the rebuild emit nothing it took as unchanged (no `.d.ts`: 0 warm, 37 cold, measured), so the package was untyped; after the move, the path-keyed `.rollup.cache` made the build fail (rollup parsed raw TypeScript) and the app stopped at 6 NU0000 TS2307 in a first run. |

Not there: the false `passport-jwt needs jsonwebtoken` / `passport-local needs passport-strategy`
NU0010 that the move alone produced in scrape-dojo and openclockwork (measured on clones
before the real-path fix): Node finds both beside the strategies' real paths.

## What `run.mjs` does

For each app:

1. **Fetch** `repo@commit` into `<cache>/<name>`: `git init`, a depth-1 fetch of
   the pinned commit, checkout; no submodules (ToolJet's private `server/ee` submodule is
   not fetched). A rerun resets the tracked files to the commit and keeps `node_modules`.
2. **Bump** (Nest 11 apps only): in every tracked `package.json` under the app's
   `install_root` (dependencies, devDependencies, peerDependencies, optionalDependencies,
   overrides, resolutions, pnpm.overrides) and `pnpm-workspace.yaml` catalogs, the version
   of each `@nestjs/*` package becomes its Nest 12 release: `^12.6.3` (the Nest the
   repository and the difftest install) for the packages released with `@nestjs/core`
   (common, core, testing, microservices, websockets, platform-*), and for the others
   (swagger, config, jwt, cli, ...) the newest release whose peer `@nestjs/common` range
   admits 12.6.3, read from the npm registry. Nothing else changes: no other package, no
   source file, no tsconfig. Every rewrite is recorded per file in `results.json`
   (`bump.files`), and a package without a Nest 12 release would be recorded in
   `bump.kept` (none was).
3. **Install** at `install_root` with the app's package manager and **without lifecycle
   scripts** (`--ignore-scripts`, Yarn Berry `--mode=skip-build`): a type check needs no
   native addon, and a corpus run should not execute 42 repositories' install hooks. First
   the lockfile-exact install (`npm ci`, `pnpm install --frozen-lockfile`, `yarn --immutable`
   / `--frozen-lockfile`, `bun install --frozen-lockfile`); for upgraded apps, whose
   package.json no longer matches the lockfile, and as a fallback, the install that may
   update the lockfile; npm finally retries with `--legacy-peer-deps`. An attempt that
   fails on the app's `engines.node` (newer or older than this machine's Node.js) is
   repeated at once with the engine check off. pnpm and yarn run through `corepack` (the
   version in `packageManager`). Every attempt is recorded. A dependency linked to a
   directory outside the checkout (`link:../other-repo`) makes the install an
   `install_error`. Then it records the installed `@nestjs/*`, TypeScript, express, rxjs
   and fastify versions, and every direct dependency whose peer range on `@nestjs/*` (or
   TypeScript, rxjs, ...) excludes the installed version (`peerMismatches`).
4. **Prepare**: `prisma generate` for every tracked Prisma schema under `install_root`
   (a placeholder `DATABASE_URL`, nothing connects); for a pnpm app with `workspace:`
   dependencies, `pnpm --filter <app>^... run --if-present build` (the workspace packages it
   depends on, in dependency order, since their exports often point at build output;
   packages whose build is napi, cargo or node-gyp are left out); and the optional
   `prepare` commands of `apps.toml`. One app needs them: shipkeep's workspace packages
   have no `build` script; its Nx build compiles each with `tsc --build
   tsconfig.lib.json`, and `prepare` runs that. The packages the app's source imports at
   run time are recorded too (`imports`, see "Attributing" below).
5. **Check** with `nest-ultrafast check --json --app <app_dir>` and the debug CLI built at
   the start, on the app as it is (see the next section). `--json` prints every diagnostic
   with its location and the stage that reported it (frontend, wiring or lowering). Each
   diagnostic is attributed to a package by `attribute.mjs`.
6. **Build** where the check passes: `nest-ultrafast build --app <app_dir>` (engine mode),
   then `--native`.

Statuses: `install_error` (fetch or install failed), `unsupported` (located diagnostics),
`builds`, `build_error` (a check that crashed or timed out, or a failed build after a
passing check: a nest-ultrafast bug).

## One pass: the drop-in check

The app is checked as it is (Nest 11 apps with the dependency bump only): the honest
drop-in number. The frontend type-checks with **its own TypeScript 6.0.3**, not the app's,
but since `e0aa360` it reads the tsconfig of an app that installs TypeScript 5 with
TypeScript 5's defaults and rules (`strict`, `types`, `esModuleInterop`, module
resolution, the inferred `rootDir`, `ignoreDeprecations`; `TYPESCRIPT_5` in
`frontend/lib/project.mjs`), and since `e55df76` it picks the tsconfig and the entry file
the way `nest build` and `nest start` do (`tsConfigPath`, solution-style tsconfigs, the
entry mapped from the build output, Nest monorepo projects).

Where the check reports NU0000 (TypeScript), the app's own TypeScript also runs (`tsc
--noEmit`, its installed version) on the tsconfig `nest build` compiles with, chosen by
the same rules (`buildTsconfig` in `run.mjs`), to tell "the app does not type-check" from
"it type-checks with its TypeScript but not with nest-ultrafast's".

**The `ts6-config` pass is retired.** It edited compiler options (TypeScript 5's defaults
and the migrations TypeScript 6 asks for) to get TypeScript 5 tsconfigs past NU0000. The
frontend now does that itself, from the TypeScript major the app installs, so the pass
would change nothing for a TypeScript 5 app. It also picked `tsconfig.build.json`, else
`tsconfig.json`, in the app directory by itself. On 6 apps that is not the tsconfig their
build reads (measured with `buildTsconfig`): abc-user-feedback's nest-cli.json names
`tsconfig.json` in `tsConfigPath` although a `tsconfig.build.json` exists; shipkeep,
openclockwork, ghostfolio and goat-it-api have a solution-style `tsconfig.json` whose
program is the referenced `tsconfig.app.json`; and swetrix is a Nest
monorepo project whose tsconfig the workspace's nest-cli.json names. There it would have
edited a file the frontend does not read, and on a TypeScript 6 app TypeScript 5's
defaults are wrong. The previous measurement's ts6-config numbers stay in the before →
after table.

## Attributing a diagnostic to a package

Diagnostics carry no package field. `attribute.mjs` attributes each one, in this order: its
file is inside `node_modules/<package>`; its message names the package (`… of @nestjs/swagger
is not supported yet`, version messages); the symbol at its location (a decorator, the callee
of a call, `new X`, a type, or `this.member` through the member's declared type) is imported
in that file from a package installed in `node_modules`. Anything else has no package: the
application's own symbols (relative imports and path aliases included) and statements with
nothing to resolve. Those stay in their own bucket instead of being guessed; the analysis
names them as core features by code and message. A workspace package of the same
repository counts as application code.

The frontend stops at the first NU0000 or at a `main.ts` it cannot read, so diagnostics
alone undercount packages. `runtimeImports` (same file) therefore scans every non-test `.ts`
file under the app's source root for imports of installed packages used outside type
positions (decorators, calls, `new`, values; `import type` and type-only uses do not
count). Its result is `imports` in `results.json`, and the analysis counts each such
package that nest-ultrafast does not reproduce as a blocker of that app.

## Results

**No real app builds yet: 0 of 42.** The latest measurement is of nest-ultrafast `47e89fe`
(M20, server-sent events, on `main`, to be released in 0.16.0), on 2026-12-24 KST with
Node.js v26.15.0 on darwin arm64 (Apple M5, 32 GB): 11,473 diagnostics in the 39 apps that
installed, 21 apps reach their modules, none gets past the frontend ([M20: before →
after](#m20-server-sent-events-before--after)). M19's, of `82e1cab`, counted 11,486 ([M19:
before → after](#m19-standalone-application-contexts-before--after)). The one before is of `af8ffbf`
(the load-time check following `applyDecorators` held in the application's `const`s,
destructuring and conditionals, and passing decorators that return `null` or a call of the
application's function that returns nothing, on `main`, to be released in 0.15.0), on
2026-12-23 KST with Node.js v26.15.0 (the oracle Node, `~/.cache/nest-ultrafast/node`) on
darwin arm64 (Apple M5, 32 GB), a full run of 4 minutes on a clean tree with the installs of
the previous run (every app's `versions` the same): 11,478 diagnostics in the 39 apps that
installed, 21 apps reach their modules, and none gets past the frontend; its tables are
generated below. Every diagnostic (code, file, line, column, message) is the same as in the
previous run, of `61d7f90` (`results.json` recorded `b0f6919`, a docs-only commit made
during that run), and that run's were the same as `51807df`'s and `d16353f`'s: no corpus app
holds `applyDecorators` in a local binding, has an application decorator that returns a
value without an effect already refused, returns `null` from a decorator, or has a
binding-pattern default with an effect. Only install and prepare error texts moved (npm's
`before` timestamp, hoppscotch's pnpm output, the first line rollup reports in
openathlete's prepare). M17 (`8edcd0e`), M18 (`3f9733b`), M17b
(`ffb3f35`: 11,237 diagnostics in 41 apps), the dotenv refusal (`cd85c83`: 11,233 in 39), the
top-level code refusal (`22a6fca`: 11,339 in 39), the static initializers (`cd47d1d`: 11,340
in 39), the built-in calls and decorators (`193ec39`: 11,444 in 39), the default-deny check
(`31fb6a2`: 11,478 in 39) and the third verification's fixes (`51807df`: 11,478 in 39) were
measured the same way (with Node.js v26.13.0); their numbers are on the site's
verification page. The prose that follows describes the M16
measurement, whose structure still holds. That measurement is at nest-ultrafast `a68bfa5` (M16's
last build commit: e-invoice-eu's Nest layer, i.e. the 12.5.0 floors, Swagger setup at build
time, ExceptionsZone, multer and its config and logger forms; see "M16" below), on 2026-12-17
at 15:39 KST (`results.json` records the UTC date, 2026-12-17) with Node.js v26.13.0
(`/opt/homebrew/bin/node`) on darwin arm64 (Apple M5, 32 GB); the full `node
corpus/real/run.mjs` took 4 minutes 37 seconds with checkouts and
installs cached (check and build only, no port bound). 41 apps
were measured (one could not be installed from its repository,
see above); every one stops at `check` with located diagnostics, all from the frontend: no
app got past it to the wiring check or the lowering (NU0011). The 3 NU0009 in this file come
from the frontend itself: `app.get(X)` in `main.ts` of a provider Nest would not find
(bloom-backend, uhq-panel-os). So none was built in
engine or native mode, and none was compared with real Nest (the three apps that start
without services, e-invoice-eu, lemuria and wikidocs, do not pass the check either).

### M20 (server-sent events): before → after

Before: `results.json` as committed before (measured at `82e1cab`). After: one full run at
`47e89fe` (Node.js v26.15.0, 4 minutes with the cached installs, every app's `versions` and
install status the same). 11,486 → 11,473 diagnostics in 12 apps; compared app by app on
code, file, line, column and message, no other app changed, and every new diagnostic was
read against the app's source. 21 apps still reach their modules and none builds.

- **Calls that pass now: 30.** 19 `node:path` calls under @types/node 25 and 26, whose
  `namespace path` the frontend now reads (16 in idenplane, one each in bookorbit, canvhq
  and ever-traduora), and 11 `readFileSync()` (idenplane 5, orderrestro 2, ever-traduora,
  siftgate, openclockwork, scrape-dojo); `__dirname` passes at 7 sites. bookorbit (18 → 17)
  and openclockwork (265 → 264) lose one diagnostic each and nothing surfaces behind it.
- **`fs` named: 72.** "this call is not supported yet" on an `fs` function became
  "`fs.existsSync()` is not supported yet" (and `mkdirSync`, `statSync`, `readdirSync`,
  `rmSync`, `openSync`, `writeFileSync`, `watch`, `createReadStream`, ...) at the same call,
  in idenplane, uhq-panel-os, siftgate, scrape-dojo, orderrestro, canvhq, currencyinfo,
  veganify-api and wikidocs.
- **Surfaced behind them:** `Handlebars.compile()` (idenplane, ever-traduora), comment-json's
  `parse()` (scrape-dojo), `filter()` without an arrow function (ever-traduora,
  uhq-panel-os), a typeorm class under `new` and extended (ever-traduora), a function
  value in an object (orderrestro), `object[key]` and `sep` imported by name (idenplane;
  `import { sep } from 'path'` is refused under every @types/node release), and three
  calls.
- **`@Sse`:** the three sites the corpus reaches (canvhq, siftgate, scrape-dojo) are
  refused in their handler instead of at the decorator: each returns a service's
  Observable (`an @Sse() handler returns an Observable of interval(), timer(), of(), from()
  or EMPTY here`) or one built from `interval()` and kept in a variable (siftgate). As the
  scope report found, the real apps' `@Sse` handlers use Subjects and `new Observable()`,
  outside M20's subset, so M20 moves no real app; it moves the samples (14 of 39 pass
  `check`).
- Two idenplane diagnostics from before M20 changed with `47e89fe`: `path.sep` under
  @types/node 26.6.12 (`src/upgrade/database-backup.service.ts`) passes, and a call of
  `promisify(generateKeyPair)` is "this call is not supported yet" instead of
  "`crypto.__promisify__()` is not supported yet".

Per app: idenplane 1,863 → 1,855, siftgate 2,127 → 2,124, scrape-dojo 247 → 246,
uhq-panel-os 537 → 536, ever-traduora 609 → 611 (its `__dirname` and two calls hid five
forms); canvhq, currencyinfo, veganify-api, wikidocs and orderrestro keep their counts.

### M19 (standalone application contexts): before → after

Before: `results.json` as committed before (measured at `af8ffbf`). After: one full
run at `82e1cab` (Node.js v26.15.0, beside a gate run, every app's
`versions` and install status the same). 11,478 → 11,486 diagnostics, in one app; compared
app by app on code, file, line, column and message, no other app changed. shipkeep, 1003 →
1011: its `src/main.ts:91:21` NU0004 (`this call is not supported yet` on
`NestFactory.createApplicationContext(AppModule, { logger: ['error', 'warn'] })`, the
operator CLI branch behind `process.argv`) is gone, and the code that refusal hid now
reports 9: a second `NestFactory.create()` (`src/bootstrap.ts:64:29`, NU0006: one
application per binary), `app.get<CertificateAuthority>(CERTIFICATE_AUTHORITY)` of a
`Symbol` token (`src/operator.ts:343:46`, NU0006), two `.catch()`, a `new Promise()` of
another shape, two `throw new OperatorUsageError()` of a class that is no HttpException and
two calls (NU0004), each checked against shipkeep's source. As the scope report found, of
the 24 code files in 13 apps that call `createApplicationContext()`, only shipkeep's
`main.ts` is reached from an entry the corpus measures (the rest are scripts, workers and
migrations), so M19 moves no real app; it moves the samples (13 of 39 pass `check`).

### Default-deny load-time check: before → after

Before: `results.json` at `014c2f1` (measured at `193ec39`). After: one full run at `31fb6a2`
on a clean tree with Node.js v26.13.0, 8 minutes (beside a gate run); every app's `versions`
and install status are the same as before, and the frontend before the change (`0edc5d7`) run
directly on the same installs gives the committed `results.json` diagnostic for diagnostic in
the 38 apps whose check stops at the frontend, twenty aside (run directly, outside `run.mjs`,
its frontend reads another set of files; in the full run its 200 diagnostics did not change),
so the change is the frontend's alone. `analyze.mjs`'s `BASELINE` stays `40bf871`;
`SUPPORTED` is unchanged.

**Diagnostics: 11,444 → 11,478; 0 of 42 build; 21 → 21 reach their modules; 39 apps
measured.** All +34 are new refusals, none went away, in 3 apps, each checked against the
cached source:

- nest-admin (14 → 45): 31 `` `@ApiResult()` is not supported yet: Node calls this decorator
  when `RoleController` is defined, which calls `queueMicrotask()`, ... ``: the decorator is
  `applyDecorators(...(model ? [ApiExtraModels(model)] : []), (target, key, descriptor) => {
  queueMicrotask(() => ApiResponse({ .. })(target, key, descriptor)) })`, whose last decorator
  queues Swagger metadata from a microtask, which the binary would have left out (it applies
  the decorators `applyDecorators()` is given since this change);
- invoicerr (37 → 39): 2 `` `@Processor()` is not supported yet: Node computes and applies
  this decorator of a package when `DocumentActionProcessor` is defined, which assigns
  `refusedConcurrencyValue`, ... ``: `{ concurrency: readDocumentActionConcurrency() }` reads
  the environment at decoration time and, for a bad value, records it and logs a warning
  (a package decorator's arguments are checked since this change);
- uhq-panel-os (536 → 537): `` `@Module()` is not supported yet: Node computes and applies
  this decorator of a package when `SecurityModule` is defined, which calls `mkdirSync()`, ...
  ``: `JwtModule.register({ secret: ensureJwtSecret() })` creates the runtime directory and
  writes a generated secret to a file on the first start, when the module class is defined.

A first run of the change (before `throw` was taken as pure, before a `.d.ts` outside
`node_modules` and an import of a package without types counted as a package's, and before
the arrays a function builds with `push()` were followed) refused 393 more: 339 `throw`s,
almost all checks of a decorator's arguments (174 bookorbit `@Auditable()`, 156 multiwa
`@Roles()` with `if (!roles.length) throw new Error(..)`, 9 in invoicerr, ever-traduora and
bloom-backend), 32 bookorbit `@NormalizeIdentifier()` calling a function of its workspace
library `@bookorbit/types` (built to `dist/*.d.ts`), 19 bloom-backend `@SecureInput()`
applying the class-validator decorators an application function pushes into an array, and 3
invoicerr `@UseInterceptors()` calling multer's `memoryStorage()` (multer ships no types):
true messages (`` can throw ``, `` (the binary cannot tell that this has no effect) ``), but
refusals of code with no effect on what an application that starts does. The samples' and the difftest
apps' frontend output did not change in either run (12 of 39 samples still pass `check`).

### Built-in calls, decorators and class definitions: before → after

Before: `results.json` at `b615ed5` (measured at `cd47d1d`). After: one full run at `193ec39`
on a clean tree with Node.js v26.13.0, 8 minutes (beside a gate run); every app's `versions`
and install status are the same as before, and HEAD's frontend before the change (`15e1b75`)
run on the same installs gives the committed `results.json` diagnostic for diagnostic, so the
change is the frontend's alone. `analyze.mjs`'s `BASELINE` stays `40bf871`; `SUPPORTED` is
unchanged.

**Diagnostics: 11,340 → 11,444; 0 of 42 build; 21 → 21 reach their modules; 39 apps
measured.** All +104 are new refusals, none went away, in 3 apps:

- kan (208 → 289): 81 `` `@McpResponse()` is not supported yet: Node calls this decorator
  when `AttachmentTools` is defined, which assigns `descriptor.value` ... `` (and the other tool
  classes), at every tool method of its MCP layer: the decorator replaces the method with one that parses its result with a zod schema,
  which the binary would have left out (the tool would return the unparsed result);
- scrape-dojo (225 → 247): 22 `` `@Action()` ... which calls `registeredActions.push()` ``, a
  registry decorator on each action class (the binary's registry would have stayed empty);
- siftgate (2,126 → 2,127): `` `PRICING_INDEX_PLANS` ... which calls `pricingIndexPlan()` of
  the application (through `(step.indexes ?? []).map()`) ``, an unread value whose `map()`
  calls the application's function.

A first run of the change (before the decorators' functions were followed and a package's
decorator called through a parameter or a package call's result counted as the package's
code) refused 65 more: 32 `Transform(..)(target, key)` in bookorbit's decorators, 19
bloom-backend `@SecureInput()`s, which apply class-transformer's and class-validator's
decorators, 5 goat-it-api `@Localization()`s calling a `createParamDecorator()` result, 6
`extends createPaginationDto()`-like bases (drive-server-wip, idenplane) and 3 decorator
arguments (bookorbit), all made by functions without an effect: true claims, but refusals
that were not needed.
The built-in rule adds no refusal in the corpus, and no sample or difftest app has any of
these forms: the frontend's output for the 39 samples and
the 77 difftest apps is byte for byte what it was at `15e1b75`, so still 12 of 39 samples pass
`check`.

### Static fields and `static { }` blocks: before → after

Before: `results.json` at `2faf50e` (measured at `22a6fca`, the top-level code refusal).
After: one full run at `cd47d1d` on a clean tree with Node.js v26.13.0, 7 minutes; every
app's `versions` and install status are the same as before, so the change is the frontend's
alone. `analyze.mjs`'s `BASELINE` stays `40bf871`; `SUPPORTED` is unchanged.

**Diagnostics: 11,339 → 11,340; 0 of 42 build; 21 → 21 reach their modules; 39 apps
measured.** The one new diagnostic: uhq-panel-os (535 → 536), ``the static block of
`RingBufferLogger` is not supported yet`` at `src/modules/logs/ring-buffer.logger.ts:43:3`
(the block calls `RingBufferLogger.emitter.setMaxListeners(0)` when the class is defined).
Every other diagnostic is the same, code, place and message. That class's
`static file = new FileAppender()` creates a class of the application, but the class's own
methods name `file` and the app has other diagnostics, so it is held back like an unread
module-level value. No sample and no difftest app has such a static: the frontend's output
for the 36 samples with a `tsconfig.json` and the 77 difftest apps is byte for byte what it
was at `22a6fca`, so still 12 of 39 samples pass `check`.

### Top-level code of files other than the entry file: before → after

Before: `results.json` at `93734bf` (measured at `cd85c83`, the dotenv refusal). After: one
full run at `22a6fca` on a clean tree with Node.js v26.13.0, 7 minutes; every app's
`versions` and install status are the same as before, so the change is the frontend's alone.
`analyze.mjs`'s `BASELINE` stays `40bf871`; `SUPPORTED` is unchanged.

**Diagnostics: 11,233 → 11,339; 0 of 42 build; 21 → 21 reach their modules; 39 apps
measured.** +88 are the new NU0004 refusals of top-level code in files other than the entry
file, in 14 apps: 87 statements (23 `dayjs.extend()`, 17 `registerHelper()` of handlebars,
13 Mongoose `Schema.index()`/`add()`, 6 `for...of` loops, 5 `if` and 4 `try` statements, 6
assignments, tracing and other setup calls such as `initTracing()`, `startTracing()`,
`redis.defineCommand()`, `morgan.token()`, `mailchimp.setConfig()`, `puppeteerExtra.use()`,
`x509.cryptoProvider.set()`) and 1 unread value (bloom-backend's `frontAppUid =
getEnv(...)`, named nowhere else). Every other unread value with an effect is named by code
that was refused, so the check holds it back until that code compiles: a first run at
`32d3786`, without that rule, reported 143 of them, among them bloom-backend's `firebase*`
constants and kan's `createLogger()` calls, whose readers were refused methods. A second run
at `be2a8dc` still refused dx-desk's `module.exports = { ... }` in a `.cjs` file, an export,
read since `22a6fca` like `export =`. +18 come from the shorthand fix (`return { list }` of a
module-level `const` read the property's symbol and was refused as "not a parameter or a
local"): in mdm-api two such refusals went and the methods behind them now compile far
enough to show 20 regular-expression literals; in bloom-backend `{ host }` is now refused as
the destructuring module-level declaration it is.

| App | before → after | new refusals |
| --- | ---: | --- |
| swetrix | 12 → 40 | 28: `dayjs.extend()` 20, `handlebars.registerHelper()` 4, `redis.defineCommand()` 2, a `for...of` and an `if` |
| scrape-dojo | 209 → 225 | 16: `Handlebars.registerHelper()` 13, `logger.log()`/`logger.debug()` in `actions.mapping.ts`, `puppeteerExtra.use()` |
| invoicerr | 30 → 37 | 7: 3 assignments in its generated Prisma client (`prisma/generated/prisma/internal/class.ts`, the `prisma-client` generator, refused already), `registerCoreFieldKinds()` 2, a `try`, `startTracing()` |
| currencyinfo | 69 → 75 | 6: Mongoose `TickerSchema.index()` 4, `TimestampSchema.index()`, a `try` in `src/global/version.ts` |
| goat-it-api | 10 → 16 | 6: Mongoose `index()` 4 and `add()` 2 (its `module: preserve` load order now holds 255 files, 1 before) |
| shipkeep | 997 → 1,003 | 6: 3 assignments in its generated Prisma client, 2 `for...of`, `x509.cryptoProvider.set()` |
| bloom-backend | 350 → 354 | 4 (+1 re-worded): `mailchimp.setConfig()`, an `if`, a `try`, `frontAppUid` |
| siftgate | 2,122 → 2,126 | 4: `loadLocalEnvFiles()`, 2 `if` and a `try` (tracing setup, SQLite) |
| drive-server-wip | 1,221 → 1,224 | 3: `dayjs.extend()` in `src/lib/time.ts` |
| idenplane | 1,860 → 1,863 | 3: 2 `for...of` in `server-messages.ts`, `initTracing()` |
| nestjs-boilerplate | 66 → 68 | 2: Mongoose `UserSchema.index()`, `SessionSchema.index()` |
| bookorbit, ever-traduora, multiwa | +1 each | a `for...of`, `morgan.token()`, an `if` in `src/instrument.ts` |
| mdm-api | 185 → 203 | none of this kind; the shorthand fix above |

kan (`module: preserve`, now 121 files in its load order instead of 1) has the same 208
diagnostics: its top-level code is unread values that refused methods name. The 39
nestjs/nest samples: still 12 pass `check` at `22a6fca`, and the other 27 report exactly what
they did (none has top-level code outside its entry file).

### dotenv outside `ConfigModule.forRoot()`: before → after

Before: `results.json` at `5216f6b` (measured at `ffb3f35`, M17b). After: one full run at
`cd85c83` on a clean tree with Node.js v26.13.0. The cache did NOT stay the same: `@nestjs/*`
12.7.x had been published since, so the 21 upgraded apps whose bump now resolves newer
releases were reinstalled (`@nestjs/core` 12.6.3 → 12.7.6, 12.7.4 in orderrestro and
daily-hot-api), and two of them no longer install: ghostfolio (npm: a peer conflict with
`@nestjs/microservices` 12.7.0, then `--legacy-peer-deps` finds no `@nestjs/bull@^12.1.0`
published before the date the app's npm configuration allows) and hoppscotch (pnpm's
`minimumReleaseAge` refuses `@nestjs/jwt` 12.0.6, published three hours before the run).
Every other diagnostic of the 39 apps that installed is the same, code, place and message,
as before. `analyze.mjs`'s `BASELINE` stays `40bf871`; `SUPPORTED` is unchanged.

**Diagnostics: 11,237 → 11,233; 0 of 42 build; 21 → 21 reach their modules; 41 → 39 apps
measured.** −16 are the two apps that did not install (ghostfolio 9, hoppscotch 7, both
stopped at NU0000 before). +12 are the new NU0006 refusals of env files loaded outside
`ConfigModule.forRoot()`, in 7 apps; drive-server-wip's `dotenv.config()` in `main.ts` was
refused before and is re-worded. Per app (all NU0006, at the import or the call):

| App | before → after | refused loads |
| --- | ---: | --- |
| mdm-api | 182 → 185 | `dotenv.config()` at the top level of `src/config/database.config.ts`, `src/config/doc.config.ts` and `src/constants/redact-strings.constant.ts` |
| swetrix | 10 → 12 | `import 'dotenv/config'` in `src/common/constants.ts` and `src/common/integrations/clickhouse.ts` |
| invoicerr | 28 → 30 | `import 'dotenv/config'` in `src/prisma/prisma.service.ts` and `src/lib/auth.ts` |
| bloom-backend | 348 → 350 | `dotenv.config({ quiet: true })` in `src/utils/constants.ts`, `config()` in `src/typeorm.config.ts` |
| ever-traduora | 607 → 608 | `dotenv.config({ path })` in `src/env.logger.ts` |
| uhq-panel-os | 534 → 535 | `dotenv.config()` at the top level of `src/app.module.ts` |
| nestjs-boilerplate | 65 → 66 | `import 'dotenv/config'` in `src/main.ts` |
| drive-server-wip | 1,221 → 1,221 | `dotenv.config({ path })` in `src/main.ts`, refused before as bootstrap code, now with the shared message |

Other apps whose sources mention dotenv gain nothing: idenplane, goat-it-api and orderrestro
load it only in files `node dist/main.js` never loads (`prisma.config.ts`, a seed, acceptance
tests); abc-user-feedback, corvo-nfse, ratingo, twenty, tooljet, libre-closet and
daily-hot-api stop at NU0000, which hides every other diagnostic (abc-user-feedback's
top-level `dotenv.config()` in three services and a config file among them);
competition-factory-server does not install, as before. The 39 nestjs/nest samples: still 12
pass `check` at `cd85c83` (none uses dotenv).

### M17b (jobs made at run time, Node's timer globals): before → after

Before: `results.json` at `40bf871` (measured at `3f9733b`, M18). After: two full cached runs on
clean trees with Node.js v26.13.0, the cache unchanged against `40bf871`'s file for all 42 apps
(versions, commit, own TypeScript, `install.cached`): `d20265c` (M17b's last build commit,
4.5 minutes, committed at `a20c5d3`) and `ffb3f35` (4.7 minutes, committed at `5216f6b`), which
also finds the timer globals where `@types/node` 25 and 26 declare them. `analyze.mjs`'s
`BASELINE` is `40bf871`; `cron` joined `SUPPORTED`, luxon did not: all five apps that import
luxon (immich, abc-user-feedback, corvo-nfse, bloom-backend, orderrestro) call luxon's own
functions, which stay refused, and listing it would drop those blockers from the tables.

**Diagnostics: 11,282 → 11,243 → 11,237; 0 of 42 build; 21 → 21 reach their modules.** At
`d20265c`, paired by file and line: 91 sites went (81 cleared, 10 re-reported on the same line)
and 42 surfaced. The timer-global sites the scope report counted with the same classifier (98,
11 apps, siftgate 44) are all cleared or refused precisely after `ffb3f35`; four apps on
`@types/node` 26.6 had kept 18 of them generic at `d20265c` (idenplane 10, ever-traduora 4,
mdm-api 3, bloom-backend 1), and `ffb3f35` cleared 16 and re-reported 2 as the `void` behind
them (with idenplane's two `setImmediate()` calls re-worded): 11,243 → 11,237. Per app:

| App | before → after | what changed |
| --- | ---: | --- |
| siftgate | 2,135 → 2,122 | 43 timer sites cleared, 1 re-reported as its `void`; 30 surfaced behind them (17 other calls, 9 `void p`, 4 promises left alone) |
| uhq-panel-os | 545 → 534 | 13 timer sites, the `cron` import, `existingJob.stop()` and `@Cron(REFRESH_CRON)` cleared; 3 re-reported (`process.exit()`, a `void`), 5 surfaced (fire-and-forget promises, the installed Prisma 5.22.0's version refusal) |
| scrape-dojo | 217 → 209 | 8 timer sites cleared |
| shipkeep | 999 → 997 | 4 timer sites cleared, 2 surfaced |
| bookorbit | 19 → 17 | its 2 `cron` imports (4.4.2) cleared, as the scope estimated |
| idenplane | 1,863 → 1,860 | timer sites cleared at `ffb3f35`; 4 unawaited promises and 3 `void` surfaced |
| ever-traduora | 609 → 607 | 4 timer sites at `ffb3f35`, 2 of them re-reported as their `void` |
| mdm-api | 183 → 182 | 3 timer sites in `main.ts` at `ffb3f35`; `Logger.flush()`/`attachBuffer()` surfaced |
| drive-server-wip, orderrestro, dx-desk | 1,222 → 1,221, 1,701 → 1,700, 128 → 127 | 3, 2 and 2 timer sites cleared; 2, 1 and 1 other refusals surfaced |
| pwa-rss-reader | 14 → 14 | `addInterval()` cleared; its `() => void this.refresh()` is refused instead |
| bloom-backend | 348 → 348 | 1 timer site cleared and an unawaited promise surfaced; its 5 `@Cron(..., { timeZone: reportingTimezone })` now refused with the `@nestjs/config` load-order message, a `luxon` `fromJSDate()` re-worded |

What surfaced most is the promise left alone (`void p`, a promise not awaited): fire-and-forget
promises, which the owner left to M17c. The 39 nestjs/nest samples: 12 pass `check` at
`d20265c`, the same 12 as in 0.13.0 (none makes jobs at run time or calls the timer globals).

### M16 (e-invoice-eu's Nest layer): before → after

Before: `results.json` measured at `920252b` (M15's last build commit; committed at `4582fe2`,
which is `analyze.mjs`'s `BASELINE` now). After: this measurement at `a68bfa5`, a clean tree
(no `changed-during-run`). The cache did not drift: every app's installed versions and
`install.cached` are the same in both files. Counted from every diagnostic in the two files, as in
M15: a "site" is a file, line and column; a site that went is "re-reported on the same line" when
a new diagnostic sits on its file and line; "bootstrap-stage" is an NU0006 anywhere or any
diagnostic in a file named `main.ts`.

M16 builds the Nest layer e-invoice-eu uses; its library (`@e-invoice-eu/core` and ~110k lines of
npm JavaScript) stays a located refusal. b0 (`0c6aa64`): floors at Nest 12.5.0 and
@nestjs/swagger 12.1.2, refusing what differs before its fix. b1 (`f28fc58`, `b143922`): Nest's
ExceptionsZone for `create()` and the application's methods. b2 (`8b6ce48`): `SwaggerModule.setup()`
computed at build time, and `array[index]` reads. b3 (`280f50b` … `c75c564`): multer and
`@UploadedFile(s)`. b4 (`7b5939d`, `90466e1`): e-invoice-eu's Nest forms (the request destructured,
`response.statusCode`, `array[i]` writes, `Logger` providers, `ConfigService` subclasses,
`res.send(Buffer)`), and library code named in its diagnostics.

**Apps that reach their modules: 21 → 21 of 41**, the same apps. No app's first stop changed.

**Diagnostics: 11,300 → 11,205 in the 40 apps without twenty** (twenty: 70,717 NU0000 on both
sides). Of the 11,300 sites, 10,202 stayed as they were, 791 stayed with another code or message,
307 went (47 of them re-reported on the same line) and 212 appeared. By code, in the 40 apps:
NU0004 6,772 → 5,953, NU0010 1,545 → 2,355, NU0001 1,183 → 1,168, NU0007 927 → 910, NU0003
367 → 350, NU0005 162 → 157, NU0006 146 → 114; NU0000 140, NU0002 55 and NU0009 3 are unchanged.
- **782 of the 791 are the same sites, reclassified**: an NU0004 "this call is not supported yet"
  (or a value or `new` the subset does not know) whose callee is declared by a library is now an
  NU0010 that names the package (`` `x()` is code of the package sequelize: calling it is not
  supported ``). 73 packages in 24 apps; the most: sequelize 331, @shipkeep/domain 78,
  nestjs-pino 59, uuid 38. The other 9 changed wording: 5 version floors now name `>=12.5.0` or
  `>=12.1.2`, 3 Swagger compiler plugins and 1 Swagger setup now say which form is refused.
- Library refusals now number 804 in 24 apps. They are reported in bootstrap helpers too
  (bookorbit's and goat-it-api's `fastify.addHook()`), which is why "reaches its modules" counts
  them only in an app without NU0006 (below).

| app | first stop | diagnostics | bootstrap-stage | library refusals (NU0010) now |
| --- | --- | --- | --- | --- |
| e-invoice-eu | modules (same) | 32 → 12 | 4 → 0 | 12 |
| idenplane | modules (same) | 1,914 → 1,902 | 32 → 32 | 32 |
| siftgate | modules (same) | 2,147 → 2,135 | 21 → 20 | 28 |
| openclockwork | modules (same) | 272 → 265 | 7 → 4 | 1 |
| orderrestro | modules (same) | 1,763 → 1,756 | 8 → 5 | 39 |
| drive-server-wip | modules (same) | 1,227 → 1,222 | 12 → 9 | 372 |
| wikidocs | modules (same) | 114 → 109 | 16 → 16 | 0 |
| bloom-backend | modules (same) | 359 → 355 | 6 → 3 | 11 |
| pwa-rss-reader | modules (same) | 20 → 16 | 3 → 1 | 2 |
| ever-traduora | modules (same) | 612 → 609 | 13 → 11 | 28 |
| scrape-dojo | modules (same) | 220 → 217 | 15 → 14 | 20 |
| canvhq | modules (same) | 96 → 94 | 8 → 6 | 10 |
| kan | modules (same) | 210 → 208 | 5 → 3 | 13 |
| nestjs-boilerplate | modules (same) | 67 → 65 | 7 → 5 | 8 |
| swetrix | modules (same) | 11 → 9 | 6 → 4 | 1 |
| uhq-panel-os | modules (same) | 554 → 552 | 31 → 30 | 20 |
| veganify-api | modules (same) | 63 → 61 | 6 → 4 | 13 |
| currencyinfo | modules (same) | 72 → 72 | 8 → 8 | 6 |
| dx-desk | modules (same) | 128 → 128 | 2 → 2 | 2 |
| mdm-api | modules (same) | 183 → 183 | 6 → 6 | 53 |
| shipkeep | modules (same) | 999 → 1,000 | 24 → 24 | 120 |
| invoicerr | bootstrap (same) | 29 → 28 | 9 → 9 | 0 |
| multiwa | bootstrap (same) | 20 → 19 | 11 → 10 | 3 |
| bookorbit | bootstrap (same) | 17 → 17 | 13 → 13 | 6 |
| goat-it-api | bootstrap (same) | 10 → 10 | 2 → 2 | 3 |
| lemuria | bootstrap (same) | 2 → 2 | 2 → 2 | 0 |
| nest-admin | bootstrap (same) | 14 → 14 | 10 → 10 | 0 |
| report-daily | bootstrap (same) | 5 → 5 | 5 → 5 | 1 |
| abc-user-feedback | NU0000 (same) | 2 → 2 | 0 → 0 | 0 |
| corvo-nfse | NU0000 (same) | 1 → 1 | 0 → 0 | 0 |
| daily-hot-api | NU0000 (same) | 1 → 1 | 0 → 0 | 0 |
| dyrectorio | NU0000 (same) | 1 → 1 | 0 → 0 | 0 |
| ghostfolio | NU0000 (same) | 9 → 9 | 0 → 0 | 0 |
| hoppscotch | NU0000 (same) | 7 → 7 | 0 → 0 | 0 |
| immich | NU0000 (same) | 3 → 3 | 0 → 0 | 0 |
| libre-closet | NU0000 (same) | 93 → 93 | 4 → 4 | 0 |
| openathlete | NU0000 (same) | 2 → 2 | 0 → 0 | 0 |
| ratingo | NU0000 (same) | 2 → 2 | 0 → 0 | 0 |
| tooljet | NU0000 (same) | 18 → 18 | 0 → 0 | 0 |
| twenty | NU0000 (same) | 70,717 → 70,717 | 0 → 0 | 0 |
| vela-server | NU0000 (same) | 1 → 1 | 0 → 0 | 0 |
| **41 apps** | modules 21 → 21 | 82,017 → 81,922 | 296 → 262 | 804 |

**e-invoice-eu: 32 → 12, every one a located refusal of its library**, as the scope report
expected. 26 sites went (b0 2: its core 12.5.0 and swagger 12.1.2; b2 4: the three Swagger setup
statements and the compiler plugin; b3 5: two `FileFieldsInterceptor`, two `@UploadedFiles`,
`MulterModule.registerAsync`; b4 15), 6 were reclassified as library refusals, and 6 appeared: the
`new` of three core classes (which replace the 6 NU0007 on core's `.d.ts` methods), valibot's
`v.parse()` in `validate`, and ajv's `instanceof ValidationError` twice (the scope report saw only
the one in `mapping.controller.ts`). Its `main.ts` has no diagnostic now. The 12:

- NU0010 `src/app.module.ts:23:12` `` `v.parse()` is code of the package valibot: `validate` of `ConfigModule.forRoot()` would call it at startup, which is not supported ``
- NU0010 `src/format/format.factory.service.ts:46:22` `` `FormatFactorCoreService` is a class of the package @e-invoice-eu/core, not of this application: `new` is supported for classes of this application only ``
- NU0010 `src/format/format.factory.service.ts:50:10` `` `this.coreService.listFormatServices()` is code of the package @e-invoice-eu/core: calling it is not supported ``
- NU0010 `src/format/format.factory.service.ts:55:11` `` `this.coreService.createFormatService()` is code of the package @e-invoice-eu/core: calling it is not supported ``
- NU0010 `src/format/format.factory.service.ts:62:10` `` `this.coreService.normalizeFormat()` is code of the package @e-invoice-eu/core: calling it is not supported ``
- NU0010 `src/mapping/mapping.service.ts:15:25` `` `CoreMappingService` is a class of the package @e-invoice-eu/core, not of this application: `new` is supported for classes of this application only ``
- NU0010 `src/mapping/mapping.service.ts:19:23` `` `yaml.load()` is code of the package js-yaml: calling it is not supported ``
- NU0010 `src/mapping/mapping.controller.ts:98:25` `` `ValidationError` is a class of the package ajv: `instanceof` with it is not supported ``
- NU0010 `src/invoice/invoice.controller.ts:251:25` `` `ValidationError` is a class of the package ajv: `instanceof` with it is not supported ``
- NU0010 `src/invoice/invoice.service.ts:118:30` `` `CoreInvoiceService` is a class of the package @e-invoice-eu/core, not of this application: `new` is supported for classes of this application only ``
- NU0010 `src/schema/schema.controller.ts:24:10` `` `mappingSchema` is a value of the package @e-invoice-eu/core: reading it is not supported ``
- NU0010 `src/schema/schema.controller.ts:37:10` `` `invoiceSchema` is a value of the package @e-invoice-eu/core: reading it is not supported ``

By package: @e-invoice-eu/core 8, ajv 2, valibot 1, js-yaml 1. NU0004 reports only the first
construct per method, so more may surface in these bodies once the library calls are lifted.

**What went, against the scope report's estimate.** Each site that went is sorted by its old
message and source line into the slice that supports the form. The scope report estimated
e-invoice-eu's diagnostics per slice and, for Swagger only, the corpus. "Cleared" = went and not
re-reported on the same line:

| slice | scope estimate | sites gone | re-reported on the same line | cleared |
| --- | --- | --- | --- | --- |
| b0: floors 12.5.0 / 12.1.2 | e-invoice-eu 2 | 4 (e-invoice-eu 2, kan 1, invoicerr 1) | 0 | 4 |
| b1: ExceptionsZone | none (behaviour, no diagnostic) | 0 | 0 | 0 |
| b2: Swagger setup; `array[index]` reads | 53 setup NU0006 in 21 apps and the plugin in 6; setup supported in 11 apps | 97 (52 setup NU0006, 2 plugin NU0010, 43 `array[index]` reads) | 7 | 90 |
| b3: multer, `@UploadedFile(s)` | e-invoice-eu 5 | 33 (15 NU0001 interceptors, 17 NU0003, 1 `MulterModule`) | 0 | 33 |
| b4: e-invoice-eu's Nest forms | e-invoice-eu 9 (validate 1, `ConfigService` 1, `Logger` 6, request 1) | 165 | 38 | 127 |
| not a slice's form (bodies that now compile further) | | 8 | 2 | 6 |
| **total** | | **307** | **47** | **260** |

- **b0 and b3 match** in e-invoice-eu (2 and 5); corpus-wide b3 cleared 33, all of them
  interceptors and parameters in 7 apps.
- **b2: Swagger setup is fully cleared in 6 apps, not the 11 estimated.** Swagger diagnostics
  (setup and plugin) went from 60 in 21 apps to 27 in 15. Cleared: bloom-backend,
  drive-server-wip, e-invoice-eu, openclockwork, orderrestro and pwa-rss-reader. Of the other five
  the estimate counted: canvhq passes the document to nestjs-zod's `cleanupOpenApiDoc()`,
  ever-traduora's and wikidocs' `DocumentBuilder` arguments are not literals (a concatenation, a
  `version` imported from `package.json`), siftgate's `operationIdFactory` function is refused, and idenplane serves
  a document its helper returns. The rest are the refused classes C and D, now with precise messages.
- **b4: 165 went, 133 of them `request can only be used for reading and writing its properties`**
  (the request destructured or passed to an app method). 38 were re-reported on the same line,
  36 of them at the `@Res()` response passed along with the request (idenplane's
  `this.formContext(realm, slug, body, req, res)`: `` `res` can only be used for calling its methods
  as a statement ``). e-invoice-eu's own 9 went as
  estimated; the 6 NU0007 on its library's `.d.ts` went too, replaced by 3 `new` refusals.

**Newly surfaced: 212 sites.** The most: 87 NU0004 `` `x` can only be used for calling its methods
as a statement `` (idenplane, siftgate, veganify-api: a response passed to an app method, behind
the formerly refused request); 23 NU0004 request property reads; 14 library refusals of @shipkeep/domain; 11
NU0004 this call; 9 `object[key]` with a non-number key; 8 NU0006 `DocumentBuilder` arguments that
are not literals (8 apps); 7 NU0004 injected provider used as a value; 7 NU0010 multer `fileFilter`
and 6 `storage` (bloom-backend, drive-server-wip, orderrestro); 4 NU0004 cookie names; 4 NU0006
OpenAPI documents read or changed by the app.

**How "reaches its modules" is counted now.** M15's rule counts the module reader's codes (NU0001,
NU0002, NU0003, NU0005, NU0007) outside the NU0006 files. b4 made e-invoice-eu's remaining
diagnostics library NU0010s, so that rule says 20. A library refusal is no proof by itself: the
bootstrap and its helpers are compiled as application code, and bookorbit and goat-it-api (which
never reach their root module) have `fastify.addHook()` refusals in helper files without an
NU0006. But every way the bootstrap reader stops before the root module reports an NU0006
(`frontend/lib/bootstrap.mjs`: a refused `NestFactory.create()`, or "the bootstrap code never calls
`NestFactory.create()`"), so an app without any NU0006 had its modules read. `hasModules` therefore
also counts a library refusal outside the NU0006 files when the app has no NU0006 (two apps have
none now, e-invoice-eu and pwa-rss-reader); `corpus/real/test.mjs` checks both cases. Both sides use the new rule (21 and 21).

**The build nodes' recounts.** b0: 11,300 → 11,296 (the 4 floor sites). b1: 11,296 → 11,296. b2
reported 11,200 → 11,143 and 20 apps reaching their modules: 96 diagnostics and one module-reaching
app short, which is canvhq (96 before, 94 after, listed in b2's changes but apparently not in its
totals: 11,143 + 94 = 11,237 against b3's 11,236 below). b3 and b4 counted competition-factory-server
too (65 diagnostics in their checkouts; `results.json` has it as an install failure):
b3 11,301 → 11,287, b4 11,287 → 11,270, which is 11,205 without it, this run's number. b4's
21 → 20 was M15's rule losing e-invoice-eu.

**What `analyze.mjs` lists as supported.** `multer` stays out of `SUPPORTED`: M16 ports it behind
@nestjs/platform-express's interceptors and reads `storage: memoryStorage()`, but of the 6 apps
that import it, immich calls `multer()` itself and swetrix and nestjs-boilerplate call
`diskStorage()`, both refused, and none of the three has a diagnostic there (immich stops at
NU0000, the other two before those modules). Listing it would drop those blockers silently.
`@nestjs/swagger` was listed already.

### M15 (bootstrap code in `main.ts`): before → after

Before: `results.json` measured at `969caaf` (N0, the cache outside the repository; committed at
`03d825e`, M15's `BASELINE` of `analyze.mjs`). After: the measurement at `920252b`, a clean
tree (no `changed-during-run`). The cache did not drift: every app's installed versions and
`install.cached` are the same in both files. Counted from every diagnostic in the two files, as in
M14: a "site" is a file, line and column, and a site that went is "re-reported on the same line"
when a new diagnostic sits on its file and line. "Bootstrap-stage" is the B nodes' recount
definition: an NU0006 anywhere, or any diagnostic located in `main.ts`.

M15 reads the bootstrap as application code. B1 (`10fd60a` … `029a54e`): the `app` value,
helpers, `if`/`try`/`let`, `createApp()`, entry shapes, the listen callback, any port or host
expression, CORS computed at startup. B2 (`69438c0`): Express settings, body parsers, `rawBody`,
`useStaticAssets`. B3 (`5929968`): the app's own LoggerService. B4 (`9e98947`, `920252b`):
`app.use(fn)`, helmet 8 and cookie-parser 1.4. Swagger setup, exception filters and versioning
are not in M15.

**Apps that reach their modules: 7 → 21 of 41**, the scope report's number, though not exactly its
set. The 14 new ones are bloom-backend, currencyinfo, drive-server-wip, dx-desk, ever-traduora,
idenplane, kan, mdm-api, orderrestro, shipkeep, siftgate, swetrix, uhq-panel-os and wikidocs.
- The scope report expected invoicerr and multiwa too. They do not reach their modules:
  - invoicerr's `createApp(module = AppModule)` takes the root module as a default parameter
    (NU0004 "`AppModule` is not a parameter or a local of this method"), so the bootstrap never
    calls `NestFactory.create()` with a known module.
  - multiwa's create takes a Fastify adapter.
- It did not expect currencyinfo and siftgate, which do reach them. currencyinfo's version floors
  are still reported but no longer stop the reader. siftgate's `RequestDrainingExpressAdapter` is
  refused, but the reader reads the root module past a refused create since `029a54e`.
- Still stopped in the bootstrap (7 apps):
  - a non-Express adapter: bookorbit, multiwa and report-daily (Fastify), lemuria and nest-admin
    (`@nestjs/platform-node`);
  - a bootstrap that never calls `NestFactory.create()` with a known module: invoicerr (above)
    and goat-it-api (`await main()` passes `AppModule` as a parameter).
- The 13 NU0000 apps still stop at TypeScript first.

**How "reaches its modules" is counted now.** `analyze.mjs` used to count any diagnostic outside
NU0000/6/8/10 that sits outside the files with an NU0006. Since B1, the bootstrap and every function
it calls are compiled as application code, so NU0004 in a helper file is no evidence that the
modules were read: bookorbit, goat-it-api, invoicerr and multiwa have them, and the old rule would
say 25. The frontend reads the modules exactly when the bootstrap reaches
`NestFactory.create(RootModule)` (`frontend/index.mjs`). So `hasModules` now counts only codes that
just the module reader reports (NU0001, NU0002, NU0003, NU0005, NU0007), outside the NU0006 files.
Both sides of the tables use the new rule; the before side stays at 7. The stop it describes is
renamed "bootstrap diagnostics only (main.ts and the functions it calls)".

**Diagnostics: 1,211 → 11,300 in the 40 apps without twenty** (twenty: 70,717 NU0000 on both sides).
The rise is the 14 newly reaching apps' module diagnostics, counted for the first time: 10,103
outside `main.ts`. The scope report's scratch run had estimated 9,950 for these 14 apps (its 9,578 was
for its own set of 14). By code, in the 40 apps: NU0004 383 → 6,772, NU0010 273 → 1,545, NU0001
31 → 1,183, NU0007 36 → 927, NU0003 10 → 367, NU0005 28 → 162, NU0002 9 → 55, NU0006 301 → 146, NU0000
140 → 140, NU0009 0 → 3.

| app | first stop | diagnostics | bootstrap-stage |
| --- | --- | --- | --- |
| bloom-backend | **bootstrap → modules** | 14 → 359 | 8 → 6 |
| currencyinfo | **bootstrap → modules** | 11 → 72 | 11 → 8 |
| drive-server-wip | **bootstrap → modules** | 18 → 1,227 | 15 → 12 |
| dx-desk | **bootstrap → modules** | 3 → 128 | 3 → 2 |
| ever-traduora | **bootstrap → modules** | 7 → 612 | 5 → 13 |
| idenplane | **bootstrap → modules** | 53 → 1,914 | 51 → 32 |
| kan | **bootstrap → modules** | 11 → 210 | 11 → 5 |
| mdm-api | **bootstrap → modules** | 9 → 183 | 3 → 6 |
| orderrestro | **bootstrap → modules** | 14 → 1,763 | 12 → 8 |
| shipkeep | **bootstrap → modules** | 5 → 999 | 2 → 24 |
| siftgate | **bootstrap → modules** | 27 → 2,147 | 27 → 21 |
| swetrix | **bootstrap → modules** | 9 → 11 | 8 → 6 |
| uhq-panel-os | **bootstrap → modules** | 34 → 554 | 33 → 31 |
| wikidocs | **bootstrap → modules** | 9 → 114 | 7 → 16 |
| canvhq | modules (same) | 82 → 96 | 2 → 8 |
| e-invoice-eu | modules (same) | 34 → 32 | 6 → 4 |
| nestjs-boilerplate | modules (same) | 69 → 67 | 9 → 7 |
| openclockwork | modules (same) | 272 → 272 | 7 → 7 |
| pwa-rss-reader | modules (same) | 20 → 20 | 3 → 3 |
| scrape-dojo | modules (same) | 225 → 220 | 19 → 15 |
| veganify-api | modules (same) | 64 → 63 | 7 → 6 |
| bookorbit | bootstrap (same) | 26 → 17 | 26 → 13 |
| goat-it-api | bootstrap (same) | 3 → 10 | 2 → 2 |
| invoicerr | bootstrap (same) | 15 → 29 | 13 → 9 |
| lemuria | bootstrap (same) | 4 → 2 | 4 → 2 |
| multiwa | bootstrap (same) | 11 → 20 | 3 → 11 |
| nest-admin | bootstrap (same) | 20 → 14 | 19 → 10 |
| report-daily | bootstrap (same) | 2 → 5 | 2 → 5 |
| abc-user-feedback | NU0000 (same) | 2 → 2 | 0 → 0 |
| corvo-nfse | NU0000 (same) | 1 → 1 | 0 → 0 |
| daily-hot-api | NU0000 (same) | 1 → 1 | 0 → 0 |
| dyrectorio | NU0000 (same) | 1 → 1 | 0 → 0 |
| ghostfolio | NU0000 (same) | 9 → 9 | 0 → 0 |
| hoppscotch | NU0000 (same) | 7 → 7 | 0 → 0 |
| immich | NU0000 (same) | 3 → 3 | 0 → 0 |
| libre-closet | NU0000 (same) | 93 → 93 | 4 → 4 |
| openathlete | NU0000 (same) | 2 → 2 | 0 → 0 |
| ratingo | NU0000 (same) | 2 → 2 | 0 → 0 |
| tooljet | NU0000 (same) | 18 → 18 | 0 → 0 |
| twenty | NU0000 (same) | 70,717 → 70,717 | 0 → 0 |
| vela-server | NU0000 (same) | 1 → 1 | 0 → 0 |
| **41 apps** | modules 7 → 21 | 71,928 → 82,017 | 322 → 296 |

No app's `main.ts` is free of diagnostics yet: every app that does not stop at NU0000 keeps at
least 2 bootstrap-stage diagnostics.

**Bootstrap-stage diagnostics: 322 → 296.**
- 290 sites went; 109 of them were re-reported on the same line, now with a precise message.
- 264 sites appeared:
  - 111 on lines that had a diagnostic before;
  - 153 at code the old reader never reached: statements after the first unsupported one, and
    `main.ts` compiled as application code, whose NU0004 now show.
- 32 stayed the same.
- By code: NU0006 301 → 146, NU0004 5 → 123, NU0010 12 → 20, NU0000 4 → 4, NU0009 0 → 3.

**Step by step.** Each build node recounted all 41 apps: `nest-ultrafast check --json` on the
cached apps, with an archive of the frontend before and after the slice, `results.json`
untouched. Those recounts include 12 bootstrap-stage NU0000 of twenty, which `results.json` does
not keep (it keeps twenty's first 200 TypeScript errors); they are left out here. B1's
first-stop changes are its own table at `deca309`. B2-B4 changed no app's first stop. The full run
gives B4's recount app for app (82,017 diagnostics).

| step | recounted at | bootstrap-stage (40 apps) | apps reaching their modules |
| --- | --- | --- | --- |
| before (`results.json`) | `969caaf` | 322 | 7 |
| B1: bootstrap as application code | `e007012` | 318 | 21 |
| B2: Express settings, parsers, static files | `f08fc38` | 315 | 21 |
| B3: the app's own LoggerService | `af12842` | 315 | 21 |
| B4: app middleware, helmet, cookie-parser | `920252b` | 296 | 21 |
| full run (this `results.json`) | `920252b` | 296 | 21 |

**What went, against the scope report's estimate.** The scope report (on the `57473f4` file)
estimated the bootstrap diagnostics each slice clears among the 317 visible ones (it had 456 with
those behind NU0000, which stay hidden). Each site that went is sorted by its old message and
source into the slice that supports the form. "Cleared" = went and not re-reported on the same
line:

| slice | scope estimate (visible) | sites gone | re-reported on the same line | cleared |
| --- | --- | --- | --- | --- |
| B1: bootstrap code, CORS computed at startup | ~110-120 | 226 | 88 | 138 |
| B2: Express settings, parsers, `rawBody`, static files | ~40 | 29 | 7 | 22 |
| B3: the app's own LoggerService | 12 | 8 | 7 | 1 |
| B4: `app.use(fn)`, helmet, cookie-parser | 22 | 27 | 7 | 20 |
| **total** | **~185-195** | **290** | **109** | **181** |

- **B1 cleared more than estimated.** One generic NU0006 ("`<statement>` is not supported yet")
  covered 209 of the 290 sites that went, across all slices, and B1 supports most of those
  statements as plain code.
  The 88 re-reports are the same statements, now with precise messages: Swagger, `process.on()`,
  filters, an adapter.
- **B2 cleared fewer than estimated.** Still refused or re-reported:
  - `useStaticAssets` paths computed at startup (4);
  - `query parser 'extended'` (2: qs is not ported);
  - version refusals on the lines B2 now reads:
    - express runs qs 6.16.1-6.17.1, below the supported range (swetrix's `express.json()`, and
      `app.set('trust proxy', ...)` in idenplane, shipkeep, orderrestro and drive-server-wip);
    - orderrestro's express 5.2.1.
- **B3 cleared 1 of 8.** 7 came back on the same line as precise refusals:
  - a logger object as the `logger` option (kan, wikidocs, uhq-panel-os), refused by design: Nest
    writes its `InstanceLoader` lines through it in the order its injector settles each module;
  - `app.get(Logger)` of a package logger (idenplane);
  - a `ConsoleLogger` subclass (bloom-backend);
  - an own logger with `bufferLogs` in a 4-module app (currencyinfo);
  - `app.resolve()` of a scoped provider (scrape-dojo).
- **The four apps the scope report gave to B3 already reached their modules with B1:** kan,
  uhq-panel-os, wikidocs and mdm-api. B1 reads the modules past a refused create option.

**Newly surfaced bootstrap-stage messages: the 10 most frequent at the 264 new sites** (code
spans as `…`):

| # | sites | apps | code: message | first example |
| --- | --- | --- | --- | --- |
| 1 | 53 | 21 | NU0006 `…` of @nestjs/swagger is not supported: serving the OpenAPI document (`…`) is not reproduced, while the decorators of @nestjs/swagger are accepted | swetrix src/main.ts:29 |
| 2 | 51 | 17 | NU0004 this call is not supported yet | bookorbit src/main.ts:52 |
| 3 | 24 | 9 | NU0004 `…` is not a parameter or a local of this method | bookorbit src/main.ts:46 |
| 4 | 9 | 4 | NU0006 `…` is not supported: the binary has no `…` events (`…`, `…`, `…`, signals other than `…`'s), so the handler would never run | nest-admin src/main.ts:108 |
| 5 | 8 | 7 | NU0004 `…` is not supported yet | invoicerr src/main.ts:45 |
| 6 | 6 | 6 | NU0006 `…`: global exception filters (`…`) are not supported yet | idenplane src/main.ts:459 |
| 7 | 5 | 4 | NU0004 `…` holds a caught error: it can be thrown again (`…`), tested with `…`, read with … | invoicerr src/main.ts:44 |
| 8 | 5 | 2 | NU0004 `…` is supported only as `…` or `…` here, a read of one variable | idenplane src/main.ts:128 |
| 9 | 5 | 2 | NU0006 `…`: view engines are not supported | idenplane src/main.ts:391 |
| 10 | 5 | 5 | NU0006 a logger object as the `…` option of `…` is not supported: Nest then writes its `…` lines through it, one per module in the order its injector settles each module's promises … | idenplane src/main.ts:208 |

The 51 "this call is not supported yet" are, by callee:
- provider methods called from the bootstrap: `app.get(AgentGateway).start()` ×7 in shipkeep,
  `app.get(SessionEventsGateway).attach()`;
- Node I/O: `stat`/`access` ×6 in wikidocs, `openSync`/`fstatSync`/`closeSync`, `writeFile` of the
  OpenAPI document;
- timers: `setInterval`, `setTimeout(...).unref()`;
- package calls: `yaml.dump`, `chalk`, `rateLimit`, `createLogger`, `dataSource.runMigrations()`,
  `useContainer(app.select(AppModule))`, Fastify's `addHook`;
- calls on the result of an application function: `startupLogger().warn()` ×4.

**What the 14 newly reaching apps carry in their modules** (10,103 diagnostics; NU0004 6,232,
NU0010 1,291, NU0001 1,152, NU0007 891, NU0003 357, NU0005 134, NU0002 46), the 10 most frequent:

| # | sites | apps | code: message | first example |
| --- | --- | --- | --- | --- |
| 1 | 2122 | 14 | NU0004 this call is not supported yet | swetrix src/app.controller.ts:14 |
| 2 | 813 | 13 | NU0001 `…` is not supported yet | idenplane src/well-known/well-known.controller.ts:36 |
| 3 | 614 | 7 | NU0007 methods of `…` are not supported yet: it is created with `…` in translated code | idenplane src/crypto/jwk.service.ts:47 |
| 4 | 612 | 1 | NU0010 the generated Prisma client is from Prisma 6.19.3 (engine c2990dc…); nest-ultrafast supports exactly Prisma 7.10.1 (engine d1b3f37): generate it with `…` 7.10.1 | orderrestro src/realtime/realtime.gateway.ts:63 |
| 5 | 464 | 10 | NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) | idenplane src/cache/cache-bus.service.ts:71 |
| 6 | 453 | 11 | NU0004 `…` is not supported yet | idenplane src/common/http/deployment-warnings.ts:9 |
| 7 | 433 | 9 | NU0004 `…` can only be used for reading and writing its properties (`…`) here | idenplane src/common/http/body-parsers.ts:78 |
| 8 | 387 | 10 | NU0004 `…` is an injected provider: only its methods can be called (`…`) | idenplane src/well-known/well-known.controller.ts:108 |
| 9 | 373 | 10 | NU0004 `…` is not a parameter or a local of this method | idenplane src/client-auth/client-jwks.service.ts:44 |
| 10 | 368 | 13 | NU0004 only constant keys are supported in `…` yet | idenplane src/custom-attributes/custom-attributes.service.ts:254 |

**What is left in the bootstrap, ranked: the next blockers.** The 296 bootstrap-stage diagnostics
(and the 322 before) are sorted by what they are about. This is a heuristic: message, then the
source line at the location (cache files), first match in this order: version, Swagger, adapter,
process events, filters/versioning, middleware packages, logger, provider calls, handlers, other.
The before side's "other" also holds the forms B1-B4 now support: they were one generic message
then.

| what the bootstrap-stage diagnostic is about | before | after | apps after |
| --- | --- | --- | --- |
| other bootstrap code (language and Node forms) | 200 (26 apps) | 127 | 24 |
| Swagger setup (SwaggerModule, DocumentBuilder, the document) | 33 (15 apps) | 61 | 22 |
| TypeScript / version floor | 14 (10 apps) | 23 | 17 |
| logger: app.get(Logger), a logger object, ConsoleLogger subclass | 18 (14 apps) | 15 | 11 |
| process events, process.exit, signals | 9 (4 apps) | 17 | 10 |
| exception filters, versioning | 6 (5 apps) | 9 | 8 |
| other adapter, views, WebSockets, microservices | 21 (5 apps) | 17 | 7 |
| provider calls from the bootstrap (`app.get(X).method()`, `app.resolve`) | 9 (7 apps) | 14 | 7 |
| catch/then handlers that read the error | 8 (7 apps) | 7 | 6 |
| middleware packages (rate limit, compression, pino, Sentry/OTel) | 4 (4 apps) | 6 | 3 |
| **total** | **322** | **296** | |

1. **Swagger setup: 61 in 22 apps**, in 18 of the 21 module-reaching apps (all but mdm-api,
   currencyinfo and dx-desk). It is the precise refusal of `SwaggerModule`/`DocumentBuilder`,
   plus code around the document (`if (swaggerEnabled)`, `writeFileSync('./openapi.yaml')`). M16
   builds it (the M15 Swagger spike is its plan); e-invoice-eu needs exactly this.
2. **Version floors in `main.ts`: 23 in 17 apps:**
   - `@nestjs/core` below 12.6.2 at `NestFactory.create()`: canvhq 12.4.0, e-invoice-eu and kan
     12.5.0, report-daily 12.3.2, currencyinfo 12.0.1 (and its `@nestjs/config` 12.0.0);
   - `@nestjs/platform-express` not installed: bookorbit, lemuria, multiwa, nest-admin, the
     non-Express apps;
   - express or its qs below the range: qs 6.16.1-6.17.1 in 5 apps, express 5.2.1 in orderrestro,
     express not installed in currencyinfo;
   - rxjs 7.8.1 (openclockwork) and class-validator 0.14.3 (scrape-dojo);
   - libre-closet's 4 NU0000.

   Lowering a floor needs a difftest at that version (the owner's call; M16 for e-invoice-eu).
3. **Other bootstrap code: 127 in 24 apps.** The forms the compiler refuses anywhere: Node I/O,
   timers, package calls, module-level `let`s, reads of caught errors, `process.env` as an
   object, `RegExp`. These bootstrap-only refusals stay with it:
   - `useStaticAssets` paths computed at startup (4);
   - a CORS `origin` function (2);
   - helmet options computed at startup (2);
   - a middleware that a call returns (3);
   - `query parser 'extended'` (2).
4. **Process events and `process.exit()`: 17 in 10 apps.**
   - `process.on()`/`once()` (9): the binary has no process events.
   - `process.exit()` (8):
     - outside the end of a `.catch()` handler (6);
     - `process.exit(-1)` (1);
     - `setTimeout(() => process.exit(1))` (1).
5. **Logger forms: 15 in 11 apps:**
   - `app.get(Logger)` of a package logger (6);
   - a logger object as the `logger` option (5, refused by design; kan's `NestPinoLogger` is
     counted under packages);
   - a `ConsoleLogger` subclass;
   - an own logger with `bufferLogs` in a 4-module app;
   - a scoped `app.resolve()`;
   - a logger call in a `.catch()` handler.
6. **Provider calls from the bootstrap: 14 in 7 apps** (`app.get(X).start()`,
   `.attach(app.getHttpServer())`).
7. **Exception filters and versioning (B5): 9 in 8 apps.** `useGlobalFilters` in 6, and
   `enableVersioning` in 3. Filters are a module-level gap as well (`@UseFilters`, `APP_FILTER`).
8. **Other adapters, view engines, WebSockets: 17 in 7 apps.** They keep 5 of the 7
   bootstrap-only apps there. Out of scope.
9. **`.catch()`/`.then()` handlers that read the error: 7 in 6 apps.**
10. **Middleware packages: 6 in 3 apps:**
    - express-rate-limit 4 (scrape-dojo's `rateLimit()` and 3 mounts);
    - compression 1 (pwa-rss-reader);
    - kan's `NestPinoLogger` 1.

Past the bootstrap, the 21 module-reaching apps are led by the same core gaps as M10-M14:
"this call is not supported yet" (packages, Node I/O, Prisma/TypeORM leftovers), package
decorators (NU0001), package classes (NU0007), and orderrestro's 612 Prisma 6.19.3 refusals.

**Distinct blockers.** `SUPPORTED` in `analyze.mjs` gains `helmet`, `cookie-parser` and
`body-parser`, which are the bootstrap's registry specifiers. Their runtime dependencies (`cookie`,
`cookie-signature`, `qs`) are version-checked only and stay out. The tables now list 407 other npm
packages (407 at `969caaf`). The core-feature blockers rise to 266 (134), and version blockers to 14
(10): the newly reaching apps' module diagnostics are known blockers for the first time. Fixing
every known blocker in the order of apps blocked:
- now: no app at zero by the 200th fix, 1 by the 300th (at `969caaf`: 1 app by the 100th fix, 3
  by the 150th);
- if application code could call any npm package: 1 app after 20 fixes, 3 after 75, 4 after 100,
  5 after 150 (at `969caaf`: 1 after 1, 2 after 8, 15 after 75).

So more apps now report what they need, and the known list got longer. The closest apps are
vela-server (6 known blockers, behind NU0000), lemuria (11), goat-it-api (15), pwa-rss-reader (16),
dx-desk (18) and e-invoice-eu (19).

### M14 (Prisma 7): before → after

Before: `results.json` measured at `4119e9d` (the M13 file, committed at `ee40b12`, which was
`analyze.mjs`'s `BASELINE` then; the 0.7.0 release has the same file). After: the M14 measurement
at `57473f4` (committed at `1c4385b`), a clean tree (no `changed-during-run`). Counted from every diagnostic in the two
files (code, message and location); a "site" is a file, line and column, and a site that went
is "re-reported on the same line" when a new diagnostic sits on its file and line.

M14 runs Prisma 7.10.1 (`@prisma/client`, `prisma` and `@prisma/adapter-pg` 7.10.1, the
prisma-client-js generator, Postgres) through Prisma's own query compiler, linked into the
runtime (rust-version 1.88 → 1.89). Four slices: the compiler, plan interpreter, adapter-pg
and model reads (P1: `29d6cdb` … `15055ec`); relations, aggregates, Decimal and Bytes (P2:
`64e2003`, `a07a85d`); writes, `PrismaClientKnownRequestError` and raw SQL (P3: `431e04d` …
`2f3a5f4`); function values passed to package code and interactive transactions (P4:
`2f96492`, `7ed0838`, `7c98891`). Prisma 6.x and 5.x (another Rust engine) stay precise
version refusals.

**836 → 762 diagnostics in the 7 apps (−74, −9%).** 265 sites went, 191 appeared; 100 of the
265 were re-reported on the same line. Only canvhq (149 → 82) and openclockwork (279 → 272)
changed; the other five are the same site for site. The same 7 apps reach their modules; no
other app does, none passes the check and none builds. NU0000, NU0008, NU0009 and NU0011 are
0 on both sides.

| app | before | after | NU0001 | NU0002 | NU0003 | NU0004 | NU0005 | NU0006 | NU0007 | NU0010 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| e-invoice-eu | 29 | 29 | 2 → 2 | 0 → 0 | 2 → 2 | 11 → 11 | 3 → 3 | 4 → 4 | 3 → 3 | 4 → 4 |
| pwa-rss-reader | 20 | 20 | 0 → 0 | 0 → 0 | 5 → 5 | 6 → 6 | 3 → 3 | 3 → 3 | 1 → 1 | 2 → 2 |
| veganify-api | 64 | 64 | 4 → 4 | 3 → 3 | 0 → 0 | 42 → 42 | 4 → 4 | 6 → 6 | 5 → 5 | 0 → 0 |
| nestjs-boilerplate | 69 | 69 | 11 → 11 | 5 → 5 | 0 → 0 | 31 → 31 | 9 → 9 | 9 → 9 | 0 → 0 | 4 → 4 |
| canvhq | 149 | 82 | 9 → 9 | 1 → 1 | 2 → 2 | 128 → 58 | 4 → 4 | 1 → 1 | 1 → 0 | 3 → 7 |
| scrape-dojo | 226 | 226 | 4 → 4 | 0 → 0 | 0 → 0 | 133 → 133 | 4 → 4 | 17 → 17 | 21 → 21 | 47 → 47 |
| openclockwork | 279 | 272 | 1 → 1 | 0 → 0 | 1 → 1 | 268 → 101 | 1 → 1 | 6 → 6 | 1 → 0 | 1 → 162 |
| **total** | **836** | **762** | 31 → 31 | 9 → 9 | 10 → 10 | 619 → 382 | 28 → 28 | 46 → 46 | 32 → 30 | 61 → 226 |

**Step by step.** Each M14 build node recounted the 7 apps (`nest-ultrafast check --json` on the
cached apps from the `appDir` `results.json` lists, `results.json` untouched); the full run
gives P4's recount app for app. The cache did not drift: every app's installed versions are the
same in both files, all 42 installs came from the cache marker (same lockfile key), and
`run.mjs` resets every checkout to its pinned commit before it checks.

| step | recounted at | e-invoice-eu | pwa-rss-reader | veganify-api | nestjs-boilerplate | canvhq | scrape-dojo | openclockwork | total | change |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| before (`results.json`) | `4119e9d` | 29 | 20 | 64 | 69 | 149 | 226 | 279 | 836 | |
| P1: query compiler, client class, model reads | `15055ec` | 29 | 20 | 64 | 69 | 118 | 226 | 279 | 805 | −31 |
| P2: relations, aggregates, Decimal/Bytes | `a07a85d` | 29 | 20 | 64 | 69 | 117 | 226 | 279 | 804 | −1 |
| P3: writes, known errors, raw SQL | `2f3a5f4` | 29 | 20 | 64 | 69 | 96 | 226 | 277 | 781 | −23 |
| P4: function values, interactive transactions | `57473f4` | 29 | 20 | 64 | 69 | 82 | 226 | 272 | 762 | −19 |
| full run (this `results.json`) | `57473f4` | 29 | 20 | 64 | 69 | 82 | 226 | 272 | 762 | 0 |

**What went, against the scope report's estimate.** The M13 scope report (on the `db01ad0`
file, the M11 frontend) expected P1-P4 to clear canvhq's 67 Prisma diagnostics (reads 41, writes
6, `$transaction` callbacks and `tx` calls 17, raw SQL 3), with 160 more canvhq Prisma sites
hidden behind them and 22-27% of removed sites resurfacing. At `4119e9d` canvhq had 89 Prisma
diagnostics by the classification below (M12's standard-library calls had exposed more of the
hidden ones; the scope report's 67 is a type-aware count). All 88 canvhq
sites that went are Prisma: 74 "this call is not supported yet" (model calls on `this.prisma`
and `tx`), 10 `$transaction` callbacks ("functions are supported only as the callback of …"),
3 tagged `$queryRaw` templates and `extends PrismaClient`. 4 of them are the same expression
reported again on the same line, now precisely (NU0010 "a Prisma query must be awaited where it
is called … or returned by an async function"). That leaves **84 cleared against the estimate's
67** (of 89 reachable):

| app | sites gone | re-reported on the same line | cleared | scope estimate P1-P4 | new sites (Prisma / other) | net |
| --- | --- | --- | --- | --- | --- | --- |
| e-invoice-eu | 0 | 0 | 0 | 0 | 0 | 0 |
| pwa-rss-reader | 0 | 0 | 0 | 0 | 0 | 0 |
| veganify-api | 0 | 0 | 0 | 0 | 0 | 0 |
| nestjs-boilerplate | 0 | 0 | 0 | 0 | 0 | 0 |
| canvhq | 88 | 4 | 84 | 67 | 21 (7 / 14) | −67 |
| scrape-dojo | 0 | 0 | 0 | 0 | 0 | 0 |
| openclockwork | 177 | 96 | 81 (all behind a version refusal) | 0 (Prisma 6) | 170 (163 / 7) | −7 |
| **total** | **265** | **100** | **165** | **67** | **191 (170 / 21)** | **−74** |

canvhq resurfaced 21 sites for 88 that went (24%; 17 for the 84 cleared, 20%), within the
estimated 22-27% when counted the same way. Its net, −67, happens to equal the estimate's
gross. The 17 that are not same-line re-reports: 14 core (5 `throw` without `new`:
`throw this.keyRotated(…)` / `throw this.staleRotation()`; 3 operators, `in` twice and `**`;
2 computed keys; a caught error passed to a function; `wrappedVersions` reassigned in a
method whose callback reads it; a local `type` declaration; `process.uptime()`) and 3 uses of
the Prisma client as a value (`this.prisma` passed to an application method twice,
`this.prisma.account?.deleteMany` read as a value).

**Transaction callbacks.** canvhq has 15 `$transaction(callback)` calls. At `4119e9d` 10 were
reported at the callback and 5 were hidden behind an earlier diagnostic of their method. Now
10 bodies have no diagnostic, and 5 have one that surfaced in the body: the 4 `throw` without
`new` (boards 373, projects 378 and 591, workspaces 1060) and `wrappedVersions` (workspaces
479: a function value runs on a copy of the method's variables, so a variable the method
reassigns is refused). Two of the 10 (workspaces 616, users 301) pass `tx` to
`transferOwnership`, which stops at its `Promise.all([tx.member.findUnique(…), …])`
(workspaces 570, NU0010). Call-time refusals do not show in check counts: one
`{ timeout: PAYLOAD_TRANSACTION_TIMEOUT_MS }` option (boards 472) is read at run time.

**openclockwork** runs Prisma 6.19.3, which M14 refuses by version. 177 sites went and 170
appeared, 96 of them on the same line: model calls, `$transaction` calls and `extends
PrismaClient` now say "the generated Prisma client is from Prisma 6.19.3 (engine `c2990dc…`);
nest-ultrafast supports exactly Prisma 7.10.1" (159) or "@prisma/client 6.19.3 is installed"
(2). The other 81 (69 `$transaction` callbacks, 12 tagged templates) went behind such a refusal
at the call or inside the callback, which now compiles as a function value. Nothing of it
runs. The other 9 new sites are forms reached inside those callbacks or their methods (2 of
them, the `Prisma` values, count as Prisma in the table above): 4 callbacks assigning a variable
of the enclosing function (`policy`, `employeeId`; refused like `wrappedVersions`), 2 `Prisma`
namespace values, a caught-error read, a `class-validator` call and an `instanceof` of a class
that is not an HttpException.

**Newly surfaced, ranked: the 10 most frequent messages at the 191 new sites** (CV canvhq, OC
openclockwork; code spans as `…`):

| # | sites | apps | code: message | first example |
| --- | --- | --- | --- | --- |
| 1 | 159 | 1: OC | NU0010 the generated Prisma client is from Prisma 6.19.3 (engine c2990dc…); nest-ultrafast supports exactly Prisma 7.10.1 (engine d1b3f37): generate it with `…` 7.10.1 | openclockwork src/app/absences/absences.service.ts:51 |
| 2 | 5 | 1: CV | NU0004 only `…`, `…` and `…` of a caught error are supported yet (a `throw` without `new`) | canvhq src/boards/boards.service.ts:308 |
| 3 | 4 | 1: OC | NU0004 `…` is a variable of the enclosing function: the callback of `…` cannot assign it yet (the value it returns can carry it out) | openclockwork src/app/terminals/terminal-auth.service.ts:705 |
| 4 | 3 | 1: CV | NU0004 `…` is an injected provider: only its methods can be called (`…`) | canvhq src/auth/auth.controller.ts:123 |
| 5 | 3 | 1: CV | NU0004 the `…` operator is not supported yet (`in` 2, `**` 1) | canvhq src/maintenance/blob-purge.service.ts:136 |
| 6 | 3 | 1: CV | NU0010 a Prisma query must be awaited where it is called (`…`) or returned by an async function: Prisma runs it only when its promise is awaited | canvhq src/notifications/notifications.service.ts:160 |
| 7 | 2 | 1: CV | NU0004 only constant keys are supported in `…` yet | canvhq src/access/access.service.ts:175 |
| 8 | 2 | 2: CV, OC | NU0004 `…` holds a caught error: it can be thrown again (`…`), tested with `…`, read with … | canvhq src/workspaces/workspaces.service.ts:197 |
| 9 | 2 | 1: OC | NU0010 @prisma/client 6.19.3 is installed; nest-ultrafast supports 7.10.1 | openclockwork src/app/customers/customers.service.ts:154 |
| 10 | 2 | 1: OC | NU0004 `…` is not a parameter or a local of this method (`Prisma`) | openclockwork src/app/reports/reports.service.ts:322 |

The rest are one site each: canvhq's `process.uptime()`, its `$queryRaw` returned by a
non-async method (NU0010 "… must be awaited where it is used"), `wrappedVersions`, a local
`type` declaration ("these statements are not supported yet"); openclockwork's `class-validator`
call and `instanceof` of a class that is not an HttpException. The help text changed on 4
diagnostics that kept their code, message and location (the version help now lists
`@prisma/client 7.10.1`; 1 in the 7 apps, e-invoice-eu).

**What is left in the 7 apps, ranked: the next blockers.** By what each of the 762 is about
("before" read the same way from the `4119e9d` file; a heuristic: the diagnostic's attributed
package or symbol, its message and the source at its location and the two lines before it;
Prisma includes `$transaction` callbacks, `$queryRaw` templates and uses of the injected
`PrismaService`). The script was rewritten for this round: on the `4119e9d` file it gives
M13's Prisma (285: canvhq 89, openclockwork 196), main.ts, RegExp and function-value rows
exactly and the others within 14 (other packages 83 here, 97 in M13's table):

| what the diagnostic is about | before | after | new sites among them | EI | PW | VG | NB | CV | SD | OC |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| core language / Nest / app code | 245 | 265 | 21 | 24 | 13 | 19 | 40 | 42 | 91 | 36 |
| Prisma | 285 | 191 | 170 | 0 | 0 | 0 | 0 | 8 | 0 | 183 |
| other package | 83 | 83 | 0 | 1 | 4 | 23 | 14 | 20 | 18 | 3 |
| TypeORM leftovers | 46 | 46 | 0 | 0 | 0 | 0 | 1 | 0 | 45 | 0 |
| main.ts (NU0006) | 46 | 46 | 0 | 4 | 3 | 6 | 9 | 1 | 17 | 6 |
| JS: RegExp | 34 | 34 | 0 | 0 | 0 | 3 | 0 | 5 | 11 | 15 |
| Node I/O and other Node APIs | 34 | 34 | 0 | 0 | 0 | 4 | 4 | 0 | 21 | 5 |
| JS: other built-ins, Promise and async forms | 26 | 26 | 0 | 0 | 0 | 3 | 1 | 0 | 13 | 9 |
| app: function values passed to app methods | 24 | 24 | 0 | 0 | 0 | 6 | 0 | 6 | 1 | 11 |
| timers | 8 | 8 | 0 | 0 | 0 | 0 | 0 | 0 | 8 | 0 |
| JS: Intl/locale (refused) | 5 | 5 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 4 |
| **total** | **836** | **762** | **191** | 29 | 20 | 64 | 69 | 82 | 226 | 272 |

1. **Prisma 6.x: 183 of the 762 (24%), all openclockwork** (183 of its 272): 161 precise
   version refusals, 17 `this.prisma` passed as a value (`getSettings(tx = this.prisma)`,
   `this.findOrThrow(this.prisma, id)`), 4 `Prisma` namespace values and 1 call. Prisma 6.19.3
   uses another Rust engine (the library engine `c2990dc`, the scope report's option B6), and
   so do orderrestro and vela-server (6.19.3) and dyrectorio and uhq-panel-os (5.x) in the
   corpus, which stop before their modules. Without B6, openclockwork has to move to Prisma
   7.10.1 to get further.
2. **Core language, Nest and application code: 265**, spread over all 7 apps (canvhq 42 of its
   82). Then other npm packages 83, main.ts 46 (every one of the 7 apps still stops at main.ts
   too), regular expressions 34, Node I/O 34, other built-ins and async forms 26, function
   values passed to the application's own methods 24.
3. **TypeORM leftovers: 46** (scrape-dojo 45, nestjs-boilerplate 1), unchanged since M13 (see
   there: module options of four drivers, column `transformer`s, `getRepository()`).
4. **canvhq's Prisma leftovers: 8**, plus the 5 core sites inside its callbacks (in item 2):
   - 3 queries inside `Promise.all([…])` (notifications 160, projects 326, workspaces 570 on
     `tx`) and 1 `$queryRaw` returned by a non-async method (blob-purge 87): NU0010, since Prisma
     runs a query only when its promise is awaited.
   - 3 uses of the client as a value: `this.prisma` passed to `limitsService.checkBoardLimit()`
     (boards 49, 539) and `this.prisma.account?.deleteMany` read as a value (auth.controller 123).
   - 1 `createAuth(configService, prisma)` in a module factory (auth.module 16: better-auth's
     Prisma adapter, a package; the heuristic counts it as Prisma by the name).
   - In the callbacks: 4 `throw this.keyRotated(…)` / `throw this.staleRotation()` (a 5th sits
     outside one, boards 308) and the reassigned `wrappedVersions`.

The 15 most frequent messages of the 762 (code spans as `…`):

| # | diagnostics | apps | code: message |
| --- | --- | --- | --- |
| 1 | 159 | 1 | NU0010 the generated Prisma client is from Prisma 6.19.3 (engine c2990dc…); nest-ultrafast supports exactly Prisma 7.10.1 (engine d1b3f37): generate it with `…` 7.10.1 |
| 2 | 138 | 7 | NU0004 this call is not supported yet |
| 3 | 36 | 7 | NU0006 `…` is not supported yet |
| 4 | 34 | 4 | NU0004 `…` is not supported yet |
| 5 | 27 | 3 | NU0004 `…` is an injected provider: only its methods can be called (`…`) |
| 6 | 24 | 4 | NU0001 `…` is not supported yet |
| 7 | 24 | 4 | NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) |
| 8 | 22 | 6 | NU0004 `…` is supported for classes of this application only |
| 9 | 18 | 4 | NU0004 only constant keys are supported in `…` yet |
| 10 | 13 | 1 | NU0007 methods of `…` are not supported yet: it is created with `…` in translated code |
| 11 | 12 | 4 | NU0004 regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `…` yet |
| 12 | 12 | 1 | NU0010 the column option `…` is not supported yet (entity `…`) |
| 13 | 11 | 4 | NU0005 `…` entries must be classes declared in this application |
| 14 | 9 | 3 | NU0004 `…` is not a parameter or a local of this method |
| 15 | 9 | 2 | NU0004 `…` is supported only as `…` or `…` here, a read of one variable |

"This call is not supported yet" is 138 of the 762 (18%; 305 of 836 at `4119e9d`): other
packages 56, app code and Nest 40, Node I/O 28, timers 8, TypeORM 5, Prisma 1. "Functions are
supported only as the callback of …" went from 103 to 24 (the `$transaction` callbacks).

**The other 34 measured apps.** 633 → 640 diagnostics, the same first stops except dyrectorio
(below), NU0006 unchanged (301 in the corpus). 3 new ones come from `@prisma/client` now being
a package nest-ultrafast reads: values of it at the top level of a file are refused precisely
(NU0010 "… of @prisma/client at the top level of a file is not supported yet"): shipkeep's
generated `runtime.makeStrictEnum()` (2, output of its `prisma-client` generator) and
orderrestro's `new PrismaClient()` in `prisma/seed.ts`. The other 4 are TypeScript errors
(NU0000) that come from where the cache lives, not from nest-ultrafast: `corpus/.cache/real`
was inside this repository (M15 moved it out, which removed them), and TypeScript prefers a
typed package in a parent `node_modules`
over an untyped one next to the app. The M14 difftest apps added `prisma` 7.10.1, `@types/pg`,
`lodash` and `@types/lodash` to the repository's `node_modules`, so dyrectorio's
`import { JsonNull } from 'prisma'` (its own `prisma` 5.1.0 has no types) now fails (TS2305),
tooljet's `import { _ } from 'lodash'` fails twice (TS2617), and hoppscotch's `Pool` mixes two
`@types/pg` (TS2345). The app's own `tsc` sees the same, so dyrectorio, the one app whose own
TypeScript passed at NU0000, now "fails too" in the tables. 3 of their diagnostics changed only
`help`.

**Distinct blockers.** `SUPPORTED` in `analyze.mjs` gains `@prisma/client` (the registry's
import specifier). `@prisma/adapter-pg` stays out: it is no registry specifier (only the `new
PrismaPg(options)` inside `super()` of a `PrismaClient` subclass is read and version-checked),
and 6 apps import it, so counting it as supported would hide a blocker wherever other code uses
it. Like `typeorm`, `@prisma/client` counts as supported by name: of the 10 apps that import
it, canvhq, idenplane and ghostfolio use 7.10.1 with prisma-client-js (ghostfolio also
generates a `prisma-client` copy); hoppscotch and shipkeep use only the `prisma-client`
generator, refused when the check reaches it; openclockwork,
orderrestro and vela-server run 6.19.3 and dyrectorio and uhq-panel-os 5.x, refused by
version. So the package tables list 407 other npm packages (408 at `4119e9d`), and the
core-feature blockers rise to 133 (122), the Prisma refusals being distinct messages now.
canvhq has 10 package / 31 core-feature / 1 version blockers (11 / 25 / 1), openclockwork
4 / 30 / 2 (5 / 25 / 1). Fixing every known blocker in the order of apps blocked still brings
1 app to zero by the 100th fix and 3 by the 150th. If application code could call any npm
package: 1 app after 1 fix, 2 after 7, 3 after 20, 8 after 50 and 10 after 75 (at `4119e9d`:
2 after 8, 10 after 50).

### M13 (Postgres and TypeORM): before → after

Before: `results.json` measured at `74bf5e1` (the M12 file, committed at `11bfd27`, which is
`analyze.mjs`'s `BASELINE` now; the 0.6.0 release has the same file). After: this measurement
at `4119e9d`, a clean tree (no `changed-during-run`). Counted from every diagnostic in the two
files (code, message and location); a "site" is a file, line and column.

M13 added a Postgres client in the binary (a port of node-pg 8.x with its pool and type
parsers) and four TypeORM slices on it: `TypeOrmModule.forRoot`/`forRootAsync` with the
postgres driver, `DataSource` injection and `query()` (`3b5e30b`, `e9bc922`); entities,
`forFeature`, `@InjectRepository` and the find methods (`0441e54`, `0e499bc`, `26b7a30`);
`create`/`merge`, `save`, `insert`, `update`, `delete` and `migrationsRun` (`1497621`,
`b61978b`); query builders (`c61c271`). typeorm 0.3.31 and 1.1.3 both run; the pg floor went
down to 8.21.0, the version scrape-dojo installs (difftested at T2). Prisma was not built: its
forms keep their refusals until the owner decides on Prisma's own query compiler (rust-version
1.88 → about 1.97, engine about 6.5 MB larger).

**905 → 836 diagnostics in the 7 apps (−69, −8%).** 120 sites went, 51 appeared, none kept
its location with a new message. Only pwa-rss-reader (44 → 20), scrape-dojo (272 → 226) and
nestjs-boilerplate (68 → 69) changed; Prisma's two apps (canvhq, openclockwork) and the two
apps without an ORM (e-invoice-eu, veganify-api) are the same site for site. The same 7 apps reach their modules; no other
app does, none passes the check and none builds. NU0000, NU0008, NU0009 and NU0011 are 0 on
both sides.

| app | before | after | NU0001 | NU0002 | NU0003 | NU0004 | NU0005 | NU0006 | NU0007 | NU0010 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| e-invoice-eu | 29 | 29 | 2 → 2 | 0 → 0 | 2 → 2 | 11 → 11 | 3 → 3 | 4 → 4 | 3 → 3 | 4 → 4 |
| pwa-rss-reader | 44 | 20 | 0 → 0 | 0 → 0 | 5 → 5 | 21 → 6 | 7 → 3 | 3 → 3 | 6 → 1 | 2 → 2 |
| veganify-api | 64 | 64 | 4 → 4 | 3 → 3 | 0 → 0 | 42 → 42 | 4 → 4 | 6 → 6 | 5 → 5 | 0 → 0 |
| nestjs-boilerplate | 68 | 69 | 11 → 11 | 5 → 5 | 0 → 0 | 31 → 31 | 9 → 9 | 9 → 9 | 0 → 0 | 3 → 4 |
| canvhq | 149 | 149 | 9 → 9 | 1 → 1 | 2 → 2 | 128 → 128 | 4 → 4 | 1 → 1 | 1 → 1 | 3 → 3 |
| scrape-dojo | 272 | 226 | 4 → 4 | 0 → 0 | 0 → 0 | 208 → 133 | 8 → 4 | 17 → 17 | 33 → 21 | 2 → 47 |
| openclockwork | 279 | 279 | 1 → 1 | 0 → 0 | 1 → 1 | 268 → 268 | 1 → 1 | 6 → 6 | 1 → 1 | 1 → 1 |
| **total** | **905** | **836** | 31 → 31 | 9 → 9 | 10 → 10 | 709 → 619 | 36 → 28 | 46 → 46 | 49 → 32 | 15 → 61 |

**Step by step.** Each M13 build node recounted the 7 apps at its own commit (`nest-ultrafast
check --json` on the cached apps, `results.json` untouched). The full run gives T4's recount app
for app. T3's own recount ("750 → 741") checked scrape-dojo from its repository root (T3 reported 129
TypeScript errors there, NU0000, from `apps/ui` and the vitest types of `apps/*/_test`), not from
`apps/api` as `results.json` lists it; the row below is the T3 frontend
checked from `apps/api` (T4's "before"). The cache did not drift: every app's installed versions
are the same in both files, all 42 installs came from the cache marker (same lockfile key), and
`run.mjs` resets every checkout to its pinned commit before it checks.

| step | recounted at | e-invoice-eu | pwa-rss-reader | veganify-api | nestjs-boilerplate | canvhq | scrape-dojo | openclockwork | total | change |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| before (`results.json`) | `74bf5e1` | 29 | 44 | 64 | 68 | 149 | 272 | 279 | 905 | |
| T1: pg client, TypeOrmModule, `query()` | `7d5adce` | 29 | 43 | 64 | 69 | 149 | 272 | 279 | 905 | 0 |
| T2: entities, repositories, find; pg 8.21.0 | `26b7a30` | 29 | 31 | 64 | 69 | 149 | 268 | 279 | 889 | −16 |
| T3: writes, migrations | `2f5395f` | 29 | 22 | 64 | 69 | 149 | 233 | 279 | 845 | −44 |
| T4: query builders | `4119e9d` | 29 | 20 | 64 | 69 | 149 | 226 | 279 | 836 | −9 |
| full run (this `results.json`) | `4119e9d` | 29 | 20 | 64 | 69 | 149 | 226 | 279 | 836 | 0 |

**What went, against the scope report's estimate.** The scope report (on the `db01ad0` file)
expected T1-T4 to clear the 120 TypeORM diagnostics it found in the 7 apps: pwa-rss-reader 25,
scrape-dojo 95. All 120 went, and nothing else did: 95 NU0004 "this call is not supported yet"
(repository, `DataSource` and builder calls), 17 NU0007 (`@InjectRepository`/`@InjectDataSource`
parameters, `DataSource` injected by type) and 8 NU0005 (`forRootAsync`/`forFeature` dynamic
modules). 7 of them are the same expression reported again on the same line, now precisely: 6
`dataSource.getRepository(Entity)` (NU0010 "`getRepository()` of `DataSource` (typeorm) is not
supported yet") and scrape-dojo's `TypeOrmModule.forFeature(entities)` (an array held in a
constant). That leaves **113 cleared against the estimate's 120**:

| app | sites gone | re-reported on the same line | cleared | scope estimate T1-T4 | new sites (TypeORM / other) | net |
| --- | --- | --- | --- | --- | --- | --- |
| e-invoice-eu | 0 | 0 | 0 | 0 | 0 | 0 |
| pwa-rss-reader | 25 | 0 | 25 | 25 | 1 (0 / 1) | −24 |
| veganify-api | 0 | 0 | 0 | 0 | 0 | 0 |
| nestjs-boilerplate | 0 | 0 | 0 | 0 | 1 (1 / 0) | +1 |
| canvhq | 0 | 0 | 0 | 0 | 0 | 0 |
| scrape-dojo | 95 | 7 | 88 | 95 | 49 (45 / 4) | −46 |
| openclockwork | 0 | 0 | 0 | 0 | 0 | 0 |
| **total** | **120** | **7** | **113** | **120** | **51 (46 / 5)** | **−69** |

The 5 other TypeORM sites of scrape-dojo at `74bf5e1` (M12 surfaced them: `getRepository()` by
entity name or in a chain) are still there, as NU0004.

scrape-dojo counts because the pg floor moved. At T1 its 5 module and injection sites became 5
precise refusals of its pg 8.21.0 (below the first floor, 8.23.1), and its repository calls
stayed unsupported behind them; T2 difftested 8.21.0 and lowered the floor, which exposed its
TypeORM layer (89 gone and 85 new at T2). The scope report expected the TypeORM part to net
about −88 to −94 (the 120 less 22-27% resurfacing). It is −69: 51 sites appeared for 120 that
went (43%; 44 for 113 without the same-line re-reports, 39%). 46 of the 51 are TypeORM forms
the slices refuse precisely: 26 module options (25 in scrape-dojo's one `forRootAsync` factory
and its `forFeature(entities)`, 1 nestjs-boilerplate's `TypeOrmModule.forRootAsync()` inside a
top-level conditional, `imports: [infrastructureDatabaseModule]`, newly read as a package
value), 12 column `transformer`s, 6 `getRepository()` and 2 non-literal column defaults (see
below). The other 5: 3 `uuidv4()` calls (uuid) and `new Logger()` in scrape-dojo, and
pwa-rss-reader's caught `error` passed on as a `cause` behind its `dataSource.query('SELECT
1')`. Per app: pwa-rss-reader 44 − 25 = 19 expected before resurfacing (the scope report's
figure), 20 measured (the one is the `cause`); scrape-dojo 272 − 95 = 177, 226 measured; the
other five unchanged, as estimated (canvhq's and openclockwork's Prisma slices were not built).
No app reaches 0.

**Newly surfaced, ranked: the 10 most frequent messages at the 51 new sites** (SD scrape-dojo,
NB nestjs-boilerplate, PW pwa-rss-reader; entity names as `…`):

| # | sites | apps | code: message | first example |
| --- | --- | --- | --- | --- |
| 1 | 12 | 1: SD | NU0010 the column option `transformer` is not supported yet (entity `…`) | scrape-dojo src/auth/entities/user.entity.ts:73 |
| 2 | 6 | 1: SD | NU0010 `getRepository()` of `DataSource` (typeorm) is not supported yet | scrape-dojo src/database/database.service.ts:333 |
| 3 | 5 | 1: SD | NU0010 `location` (2), `autoSave` (2), `charset` (1) is not an option of the options `useFactory` returns that nest-ultrafast supports | scrape-dojo src/database/database.module.ts:94 |
| 4 | 4 | 1: SD | NU0010 `entities` must be an array literal of entity classes here | scrape-dojo src/database/database.module.ts:96 |
| 5 | 4 | 1: SD | NU0010 `synchronize: true` is not supported: TypeORM would create and alter tables from the entities (its schema builder is not reproduced) | scrape-dojo src/database/database.module.ts:97 |
| 6 | 4 | 1: SD | NU0010 `logging` is not supported yet: TypeORM would print every query | scrape-dojo src/database/database.module.ts:98 |
| 7 | 4 | 1: SD | NU0010 `migrations` entries are migration classes of the application or `join(__dirname, '<glob>')` (node:path), whose files export migration classes only: a path TypeORM would read relative to the working directory is not supported | scrape-dojo src/database/database.module.ts:99 |
| 8 | 3 | 1: SD | NU0010 `type: "sqljs"` (2), `type: "mysql"` (1) is not supported: nest-ultrafast reproduces TypeORM's `postgres` driver only | scrape-dojo src/database/database.module.ts:93 |
| 9 | 3 | 1: SD | NU0004 this call is not supported yet (`uuidv4()`, uuid) | scrape-dojo src/auth/services/user.service.ts:151 |
| 10 | 2 | 1: SD | NU0010 a column `default` must be a literal or a function here (entity `…`) | scrape-dojo src/auth/entities/user.entity.ts:42 |

The rest are one site each: `TypeOrmModule.forFeature()` takes an array literal (SD), `new` of a
class of this application only (`new Logger('DatabaseModule')` in the factory, SD), NB's
`TypeOrmModule.forRootAsync()` at the top level of a file, and PW's caught `error` used beyond
the subset. The help text changed on 4 diagnostics that kept their code, message and location (1
in the 7 apps).

**What is left in the 7 apps, ranked: the next blockers.** By what each of the 836 is about
("before" read the same way from the `74bf5e1` file; a heuristic: the diagnostic's attributed
package or symbol, its message and the source at its location and the two lines before it;
Prisma includes `$transaction` callbacks, `$queryRaw` templates and uses of the injected
`PrismaService`; it gives the M12 table's Prisma, TypeORM, other-package and function-value rows
exactly and the smaller rows within 5):

| what the diagnostic is about | before | after | new sites among them | EI | PW | VG | NB | CV | SD | OC |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Prisma (pending the owner) | 285 | 285 | 0 | 0 | 0 | 0 | 0 | 89 | 0 | 196 |
| core language / Nest / app code | 236 | 238 | 2 | 15 | 10 | 19 | 39 | 26 | 92 | 37 |
| other package | 94 | 97 | 3 | 10 | 6 | 24 | 15 | 21 | 18 | 3 |
| TypeORM leftovers | 125 | 51 | 46 | 0 | 0 | 0 | 1 | 0 | 50 | 0 |
| main.ts (NU0006, bootstrap: M14) | 46 | 46 | 0 | 4 | 3 | 6 | 9 | 1 | 17 | 6 |
| JS: RegExp | 34 | 34 | 0 | 0 | 0 | 3 | 0 | 5 | 11 | 15 |
| Node I/O and other Node APIs | 30 | 30 | 0 | 0 | 1 | 4 | 4 | 1 | 15 | 5 |
| app: function values passed to app methods | 24 | 24 | 0 | 0 | 0 | 6 | 0 | 6 | 1 | 11 |
| JS: other built-ins, Promise and async forms | 18 | 18 | 0 | 0 | 0 | 1 | 1 | 0 | 12 | 4 |
| timers | 10 | 10 | 0 | 0 | 0 | 1 | 0 | 0 | 9 | 0 |
| JS: Intl/locale (refused) | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 2 |
| **total** | **905** | **836** | **51** | 29 | 20 | 64 | 69 | 149 | 226 | 279 |

1. **Prisma: 285 of the 836 (34%)**, untouched, pending the owner's decision. openclockwork 196
   on Prisma 6.19.3 (its Rust library engine: embedding it is the scope report's option B6) and
   canvhq 89 on Prisma 7.10.1 (Prisma's own query compiler, option B7: the rust-version and
   engine-size decision). 168 of them are "this call is not supported yet" and 79 are
   `$transaction(async (tx) => …)` callbacks.
2. **Core language, Nest and application code: 238**, then other npm packages 97, main.ts 46
   (every one of the 7 apps still stops at main.ts too), regular expressions 34, Node I/O 30,
   function values passed to the application's own methods 24.
3. **TypeORM leftovers: 51** (scrape-dojo 50, nestjs-boilerplate 1):
   - 26 module options: scrape-dojo's factory returns one of four option objects by `DB_TYPE`
     (`sqljs` twice, `mysql`, `postgres`), and the build refuses each branch's options: 14 in the
     two sql.js branches and 6 in the MySQL one (Postgres only, by design), 4 in the Postgres
     branch (`entities` held in a constant, `synchronize` and `logging` read from configuration,
     a `migrations` glob relative to the working directory), and `forFeature(entities)`; plus
     nestjs-boilerplate's top-level `forRootAsync()`. The scope report planned a driver chosen
     from configuration at run time as a startup refusal; it is a build refusal now, so
     scrape-dojo cannot pass the check while it keeps the sql.js and MySQL branches.
   - 12 column `transformer`s (application functions; scrape-dojo's user, device, API key and
     variable entities).
   - 11 `DataSource.getRepository()`: 6 with an entity class (NU0010) and 5 by entity name or
     chained (`getRepository('Run').delete()`, `.getRepository(VariableEntity).createQueryBuilder()`,
     NU0004).
   - 2 column `default`s that are enum members, not literals.
   - Refused only when called, so the check does not count them: the `relations` find option
     (scrape-dojo, 5 calls: `relations: ['steps', 'steps.actions']` and `['actions']`) and join
     hydration (`leftJoinAndSelect`, a joined alias selected in `getMany`: 0 sites in the 7
     apps); cascades (3 `cascade: true` relations in scrape-dojo, refused when `save()` gets a
     relation value); `transaction(cb)` (0 sites in the 3 TypeORM apps of the 7).

The 15 most frequent messages of the 836 (code spans as `…`):

| # | diagnostics | apps | code: message |
| --- | --- | --- | --- |
| 1 | 305 | 7 | NU0004 this call is not supported yet |
| 2 | 103 | 4 | NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) |
| 3 | 36 | 7 | NU0006 `…` is not supported yet |
| 4 | 33 | 4 | NU0004 `…` is not supported yet |
| 5 | 24 | 4 | NU0001 `…` is not supported yet |
| 6 | 24 | 2 | NU0004 `…` is an injected provider: only its methods can be called (`…`) |
| 7 | 22 | 6 | NU0004 `…` is supported for classes of this application only |
| 8 | 17 | 2 | NU0004 this expression is not supported yet |
| 9 | 16 | 4 | NU0004 only constant keys are supported in `…` yet |
| 10 | 13 | 1 | NU0007 methods of `…` are not supported yet: it is created with `…` in translated code |
| 11 | 12 | 4 | NU0004 regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `…` yet |
| 12 | 12 | 1 | NU0010 the column option `…` is not supported yet (entity `…`) |
| 13 | 11 | 4 | NU0005 `…` entries must be classes declared in this application |
| 14 | 9 | 2 | NU0004 `…` is supported only as `…` or `…` here, a read of one variable |
| 15 | 8 | 3 | NU0004 `…` can only be used for calling its methods as a statement (`…`) here |

"This call is not supported yet" is 305 of the 836 (36%; 397 of 905 at `74bf5e1`): Prisma 168,
other packages 60, app code and Nest 37, Node I/O 27, timers 8, TypeORM 5.

**The other 34 measured apps.** 629 → 633 diagnostics, the same first stops (the "Before →
after" table below: the same counts in every row), NU0006 unchanged (301 in the corpus). The 4
new ones are TypeORM values at the top level of a file, now read as package values and refused
precisely (NU0010 "… of typeorm at the top level of a file is not supported yet"): bloom-backend
`new DataSource()` in its `typeorm.config.ts` and two `ILike()` in a constant, ever-traduora
`new DefaultNamingStrategy()`. 3 of their diagnostics changed only `help`.

**Distinct blockers.** `SUPPORTED` in `analyze.mjs` gains `@nestjs/typeorm` and `typeorm` (the
registry's two import specifiers). `pg` stays out: the registry names it only as typeorm's driver
(a version check), and application code that imports pg itself (9 apps do, in their source) is
not reproduced. So the package tables list 17 `@nestjs/*` packages (18 at
`74bf5e1`) and 408 other npm packages (409), and TypeORM diagnostics count as core features
by message, which with the precise messages raises those to 122 (109). The 7 apps have 13 to
52 distinct core-feature blockers each (scrape-dojo 52: its TypeORM refusals are distinct
messages now) and 3 to 17 package blockers (3 to 19). Fixing every known blocker in the order
of apps blocked still brings 1 app to zero by the 100th fix and 3 by the 150th. If application
code could call any npm package: 1 app after 1 fix, 2 after 8, 3 after 20, 3 after 30, 10 after
50 (2 after 9 and 11 after 50 at `74bf5e1`).

### M12 (JavaScript standard library): before → after

Before: `results.json` measured at `db01ad0` (the M11 file, committed at `6ddc6c5`, which was
`analyze.mjs`'s `BASELINE` for this round; the 0.5.0 release has the same file). After: this measurement
at `74bf5e1`, a clean tree (no `changed-during-run`). Counted from every diagnostic in the two
files (code, message and location); a "site" is a file, line and column.

M12 added one registry of standard library calls resolved by the callee's declaration
(`35a5fac`: String, Number, Math, URI functions, `Boolean()`, `Array.isArray`), Date exact in
UTC with local time only in a UTC zone (`ad00b22`), Map, Set, their iterators and
`Array.from` (`17ffbb0`), array methods with callbacks, V8's sort, `Object.*` and the JSON
options (`98af70a`), and Node's crypto hashes, Buffer, `node:path`, URL, URLSearchParams,
`process.cwd()` and `Promise.allSettled`/`race` (`e75778e`). Regular expressions (the scope
report's sixth slice) were not part of it: they keep a precise refusal.

**1,042 → 905 diagnostics in the 7 apps (−137, −13%).** 289 sites went, 152 appeared, 89
kept a diagnostic with a new message. Every change is NU0004 (846 → 709); the other codes are
the same in every app. The same 7 apps reach their modules; no other app does, none passes
the check and none builds. NU0000, NU0008, NU0009 and NU0011 are 0 on both sides.

| app | before | after | NU0001 | NU0002 | NU0003 | NU0004 | NU0005 | NU0006 | NU0007 | NU0010 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| e-invoice-eu | 29 | 29 | 2 → 2 | 0 → 0 | 2 → 2 | 11 → 11 | 3 → 3 | 4 → 4 | 3 → 3 | 4 → 4 |
| pwa-rss-reader | 44 | 44 | 0 → 0 | 0 → 0 | 5 → 5 | 21 → 21 | 7 → 7 | 3 → 3 | 6 → 6 | 2 → 2 |
| veganify-api | 67 | 64 | 4 → 4 | 3 → 3 | 0 → 0 | 45 → 42 | 4 → 4 | 6 → 6 | 5 → 5 | 0 → 0 |
| nestjs-boilerplate | 69 | 68 | 11 → 11 | 5 → 5 | 0 → 0 | 32 → 31 | 9 → 9 | 9 → 9 | 0 → 0 | 3 → 3 |
| canvhq | 159 | 149 | 9 → 9 | 1 → 1 | 2 → 2 | 138 → 128 | 4 → 4 | 1 → 1 | 1 → 1 | 3 → 3 |
| scrape-dojo | 349 | 272 | 4 → 4 | 0 → 0 | 0 → 0 | 285 → 208 | 8 → 8 | 17 → 17 | 33 → 33 | 2 → 2 |
| openclockwork | 325 | 279 | 1 → 1 | 0 → 0 | 1 → 1 | 314 → 268 | 1 → 1 | 6 → 6 | 1 → 1 | 1 → 1 |
| **total** | **1,042** | **905** | 31 → 31 | 9 → 9 | 10 → 10 | 846 → 709 | 36 → 36 | 46 → 46 | 49 → 49 | 15 → 15 |

**Step by step.** Each M12 build node recounted the 7 apps at its own commit (`nest-ultrafast
check --json` on the cached apps, `results.json` untouched); the full run gives the last
recount's numbers app for app.

| step | recounted at | e-invoice-eu | pwa-rss-reader | veganify-api | nestjs-boilerplate | canvhq | scrape-dojo | openclockwork | total | change |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| before (`results.json`) | `db01ad0` | 29 | 44 | 67 | 69 | 159 | 349 | 325 | 1,042 | |
| strings, numbers, Math | `35a5fac` | 29 | 44 | 66 | 68 | 158 | 334 | 318 | 1,017 | −25 |
| Date | `ad00b22` | 29 | 44 | 66 | 68 | 157 | 328 | 297 | 989 | −28 |
| Map, Set, iteration | `17ffbb0` | 29 | 44 | 66 | 68 | 156 | 298 | 292 | 953 | −36 |
| arrays, Object, JSON | `98af70a` | 29 | 44 | 65 | 68 | 151 | 283 | 286 | 926 | −27 |
| Node built-ins, Promise | `e75778e` | 29 | 44 | 64 | 68 | 149 | 272 | 279 | 905 | −21 |
| full run (this `results.json`) | `74bf5e1` | 29 | 44 | 64 | 68 | 149 | 272 | 279 | 905 | 0 |

**What went, against the scope report's estimate.** The scope report (on the `db01ad0` file)
expected its six slices to clear 287 sites, 266 of them in the five slices M12 built (the
sixth, RegExp, 21). By message, the 289 sites that went were 209 "this call is not supported
yet", 70 "`new` is supported for classes of this application only" (`new Date`/`Map`/`Set`/
`URL`), 8 iterations of a Map, Set or MapIterator, `Promise.allSettled()` in pwa-rss-reader
and `Math.PI` in openclockwork. 24 of them are the same expression reported again on the same
line, now with a precise message: 18 regular expressions (11 `RegExp.prototype.test()`, 5
regular expression literals, 2 `String.prototype.match()`), 2 `String.prototype.split()` on a
header value typed as an object, `new Headers()`, `Intl.DateTimeFormat#format()`,
`crypto.randomInt()`, and `watcher.close()` inside a `Map.prototype.forEach` callback. That
leaves **265 cleared against the estimate's 266**, app for app within one:

| app | sites gone | re-reported on the same line | cleared | scope estimate S1-S5 | new sites | net |
| --- | --- | --- | --- | --- | --- | --- |
| e-invoice-eu | 0 | 0 | 0 | 0 | 0 | 0 |
| pwa-rss-reader | 1 | 0 | 1 | 1 | 1 | 0 |
| veganify-api | 10 | 2 | 8 | 8 | 7 | −3 |
| nestjs-boilerplate | 6 | 0 | 6 | 6 | 5 | −1 |
| canvhq | 38 | 4 | 34 | 33 | 28 | −10 |
| scrape-dojo | 125 | 10 | 115 | 116 | 48 | −77 |
| openclockwork | 109 | 8 | 101 | 102 | 63 | −46 |
| **total** | **289** | **24** | **265** | **266** | **152** | **−137** |

The net is smaller than estimated: the scope report expected about −210 to −225 for all six
slices (M10's and M11's 27% and 22% of new sites per removed one); at that rate the five
built slices would give −194 to −207. It is −137: 152 sites appeared for 289 that went (53%;
128 for 265 without the same-line re-reports, 48%). A standard library call was mostly the
first stop of a body that goes on to use more: 54 of the 152 are Prisma (35 calls such as
`this.prisma.user.findUnique()`, 16 `$transaction(async (tx) => …)` callbacks, 3 other uses), 32 regular
expressions, 13 Node I/O (`fs.existsSync` and others, `fetch`), 5 Intl/locale refusals,
3 timers and 5 TypeORM. Per app against the scope report's figures before resurfacing (all six
slices): canvhq ~122 → 149, veganify-api ~57 → 64, pwa-rss-reader ~43 → 44, e-invoice-eu 29 →
29, openclockwork ~216 → 279, scrape-dojo ~225 → 272, nestjs-boilerplate ~63 → 68. No app
reaches 0, as estimated; e-invoice-eu has no standard library site at all.

**Newly surfaced, ranked: the 10 most frequent messages at the 152 new sites** (CV canvhq,
VG veganify-api, PW pwa-rss-reader, OC openclockwork, SD scrape-dojo, NB nestjs-boilerplate).
Of #1, 35 are Prisma calls, 11 Node I/O, 5 TypeORM, 3 timers and 8 other; #3 is 16 Prisma
`$transaction` callbacks and 3 callbacks passed to app methods.

| # | sites | apps | code: message | first example |
| --- | --- | --- | --- | --- |
| 1 | 62 | 4: CV OC SD NB | NU0004 this call is not supported yet | canvhq src/auth/auth.controller.ts:105 |
| 2 | 19 | 4: CV VG OC SD | NU0004 `RegExp.prototype.test()` is not supported yet | canvhq src/boards/boards.controller.ts:195 |
| 3 | 19 | 3: CV OC SD | NU0004 functions are supported only as the callback of an array method (`map`, `forEach`, `reduce`, `sort`, ...) or another built-in that calls them (`Map.prototype.forEach`, `Array.from`, `JSON.stringify`) | canvhq src/boards/boards.service.ts:354 |
| 4 | 10 | 4: CV VG OC SD | NU0004 regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `RegExp` yet | canvhq src/workspaces/workspaces.service.ts:924 |
| 5 | 7 | 3: PW OC SD | NU0004 only constant keys are supported in `object[key]` yet | pwa-rss-reader src/modules/blog/blog.service.ts:87 |
| 6 | 2 | 2: VG SD | NU0004 this promise must be awaited or returned here | veganify-api src/ingredients/shared/services/translation.service.ts:53 |
| 7 | 2 | 1: SD | NU0004 `crypto.createCipheriv()` is not supported yet | scrape-dojo src/auth/services/mfa.service.ts:102 |
| 8 | 2 | 1: SD | NU0004 `crypto.createDecipheriv()` is not supported yet | scrape-dojo src/auth/services/mfa.service.ts:130 |
| 9 | 2 | 1: VG | NU0004 `res` can only be used for calling its methods as a statement (`res.status(201).json(value);`) here | veganify-api src/ingredients/v0/ingredients.controller.ts:188 |
| 10 | 2 | 1: OC | NU0004 `String.prototype.localeCompare()` is not supported: its result depends on ICU locale data (collation, CLDR), which nest-ultrafast does not reproduce | openclockwork ../../libs/shared/src/lib/work-time/terminal-time.ts:105 |

The 89 reworded sites: the 84 "functions are supported only as the callback of …" now name
the array methods and built-ins that take callbacks (none is a standard library callback: 63
Prisma `$transaction` callbacks, 21 passed to app methods); 4 "this call is not supported
yet" are now "`map()` takes one arrow function here" (`.map(Number)` 3, `.map(String)` 1: a
built-in function passed as the callback); openclockwork's `instanceof` message now lists
`Date`, `Map` and `Set` besides `Array` and `Error`. The help
text of the NU0004 "not supported yet" diagnostics now lists M12's built-ins: 382 diagnostics
kept their code, message and location and changed only `help` (380 in the 7 apps).

**What is left in the 7 apps, ranked: the next blockers.** By what each of the 905 is about
("before" read the same way from the `db01ad0` file; a heuristic: the diagnostic's attributed
package or symbol, its message and the source at its location; Prisma includes
`$transaction` callbacks, `$queryRaw` templates and uses of the injected `PrismaService`;
before M12, standard library calls had the generic message and count as core language):

| what the diagnostic is about | before | after | new sites among them | EI | PW | VG | NB | CV | SD | OC |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Prisma (M13) | 232 | 285 | 54 | 0 | 0 | 0 | 0 | 87 | 0 | 198 |
| core language / Nest / app code | 465 | 232 | 22 | 15 | 10 | 18 | 40 | 28 | 88 | 33 |
| TypeORM (M13) | 120 | 125 | 5 | 0 | 25 | 0 | 0 | 0 | 100 | 0 |
| other package | 94 | 94 | 2 | 10 | 6 | 24 | 15 | 21 | 15 | 3 |
| main.ts (NU0006, bootstrap: M14) | 46 | 46 | 0 | 4 | 3 | 6 | 9 | 1 | 17 | 6 |
| JS: RegExp | 2 | 34 | 32 | 0 | 0 | 3 | 0 | 5 | 11 | 15 |
| Node I/O and other Node APIs | 46 | 29 | 13 | 0 | 0 | 4 | 4 | 1 | 15 | 5 |
| app: function values passed to app methods | 21 | 24 | 3 | 0 | 0 | 6 | 0 | 6 | 1 | 11 |
| JS: other built-ins, Promise and async forms | 11 | 23 | 13 | 0 | 0 | 3 | 0 | 0 | 16 | 4 |
| timers | 5 | 8 | 3 | 0 | 0 | 0 | 0 | 0 | 8 | 0 |
| JS: Intl/locale (refused) | 0 | 5 | 5 | 0 | 0 | 0 | 0 | 0 | 1 | 4 |
| **total** | **1,042** | **905** | **152** | 29 | 44 | 64 | 68 | 149 | 272 | 279 |

Prisma and TypeORM are 410 of the 905 (45%; 352 of 1,042, 34%, at `db01ad0`), and 270 of the
397 "this call is not supported yet" (Prisma 170, TypeORM 100; the rest: 57 other packages,
35 app code and Nest, 27 Node I/O, 8 timers) plus 79 of the 103 rejected callbacks. Every one
of the 7 apps still stops at main.ts too (46 NU0006, bootstrap). What M12 leaves of the
standard library: 34 regular expressions in 4 apps, 29 Node I/O and other Node API sites
(`node:fs` 18, `fetch`, `require()`, `net.isIP()`, `process.memoryUsage()`, `new Headers()`,
`crypto.randomInt()`), 8 timers with callbacks, 5 Intl/locale forms (refused by design) and 23
other built-in, Promise and async forms (crypto ciphers 4, `new Promise` with an executor,
async callbacks, promises not awaited). The 15 most frequent messages of the 905 (code spans as `…`):

| # | diagnostics | apps | code: message |
| --- | --- | --- | --- |
| 1 | 397 | 7 | NU0004 this call is not supported yet |
| 2 | 103 | 4 | NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) |
| 3 | 36 | 7 | NU0006 `…` is not supported yet |
| 4 | 33 | 4 | NU0004 `…` is not supported yet |
| 5 | 24 | 4 | NU0001 `…` is not supported yet |
| 6 | 24 | 2 | NU0004 `…` is an injected provider: only its methods can be called (`…`) |
| 7 | 21 | 6 | NU0004 `…` is supported for classes of this application only |
| 8 | 17 | 2 | NU0004 this expression is not supported yet |
| 9 | 16 | 4 | NU0004 only constant keys are supported in `…` yet |
| 10 | 16 | 2 | NU0007 `…` on constructor parameters is not supported yet |
| 11 | 14 | 6 | NU0005 dynamic modules of packages are not supported yet (`…`) |
| 12 | 13 | 1 | NU0007 methods of `…` are not supported yet: it is created with `…` in translated code |
| 13 | 12 | 4 | NU0004 regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `…` yet |
| 14 | 11 | 4 | NU0005 `…` entries must be classes declared in this application |
| 15 | 9 | 2 | NU0004 `…` is supported only as `…` or `…` here, a read of one variable |

"This call is not supported yet" is 397 of the 905 (44%; 548 of 1,042 at `db01ad0`).

**The other 34 measured apps.** No site went, appeared or changed its message: 629 → 629
diagnostics, the same first stops (the "Before → after" table below: the same counts in
every row), NU0006 unchanged (301 in the corpus); 2 of their diagnostics changed only `help`.

**Distinct blockers.** `SUPPORTED` in `analyze.mjs` is unchanged (M12 added no npm package).
The 7 apps have 12 to 41 distinct core-feature blockers each (12 to 38 at `db01ad0`: the
precise messages split what was one "this call is not supported yet" key) and 3 to 19 package
blockers (the same); the corpus has 109 core-feature blockers (106). Fixing every known
blocker in the order of apps blocked still brings 1 app to zero by the 100th fix and 3 by the
150th. If application code could call any npm package: 1 app after 1 fix, 2 after 12, 3
after 20, 3 after 30, 11 after 50 (the same as at `db01ad0`).

### M11 (auth): before → after

Before: `results.json` measured at `544d7df` (the M10 file; the same file is committed at
`cbba30b`, the 0.4.0 release, which was `analyze.mjs`'s `BASELINE` then). After: the
measurement at `db01ad0`. Counted from every diagnostic in the two files (code, message and
location); a "site" is a file, line and column.

M11 added: @nestjs/swagger decorator arguments that only read literal values (shorthand
properties, element access of array literals, string-literal concatenation, spreads of
array-literal `const`s; `2856c65`); @nestjs/jwt with HS256/384/512 (`6ede377`, `c88cac6`,
`f1c638b`, `1075189`); factories that call methods of the instances `inject` gives them
(`d859b70`) and reads of names on built-in prototypes, such as `payload.sub`, exact or a
run-time refusal (`ec5ca65`); @nestjs/passport with passport-jwt and passport-local, `AuthGuard`
and its subclasses (`720d7d3`, `1231f69`, `a254194`); caught errors read and printed exactly or
refused (`34237f9`). `fda1342` (an event-emitter rejection that is a string stays one) changes
only the runtime: a run at `37af86c`, before it, gave the same diagnostics for all 42 apps.

**1,095 → 1,042 diagnostics in the 7 apps (−53, −5%).** 68 sites went, 15 appeared (14
NU0004, 1 NU0010), 3 kept a diagnostic with a new message. The same 7 apps reach their
modules; no other app does, none passes the check and none builds. NU0000, NU0008, NU0009 and
NU0011 are 0 on both sides.

| app | before | after | NU0001 | NU0002 | NU0003 | NU0004 | NU0005 | NU0006 | NU0007 | NU0010 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| e-invoice-eu | 29 | 29 | 2 → 2 | 0 → 0 | 2 → 2 | 11 → 11 | 3 → 3 | 4 → 4 | 3 → 3 | 4 → 4 |
| pwa-rss-reader | 44 | 44 | 0 → 0 | 0 → 0 | 5 → 5 | 21 → 21 | 7 → 7 | 3 → 3 | 6 → 6 | 2 → 2 |
| veganify-api | 69 | 67 | 4 → 4 | 3 → 3 | 0 → 0 | 47 → 45 | 4 → 4 | 6 → 6 | 5 → 5 | 0 → 0 |
| nestjs-boilerplate | 84 | 69 | 17 → 11 | 5 → 5 | 0 → 0 | 36 → 32 | 11 → 9 | 9 → 9 | 4 → 0 | 2 → 3 |
| canvhq | 160 | 159 | 9 → 9 | 1 → 1 | 2 → 2 | 139 → 138 | 4 → 4 | 1 → 1 | 1 → 1 | 3 → 3 |
| scrape-dojo | 378 | 349 | 4 → 4 | 0 → 0 | 0 → 0 | 307 → 285 | 10 → 8 | 17 → 17 | 38 → 33 | 2 → 2 |
| openclockwork | 331 | 325 | 1 → 1 | 0 → 0 | 1 → 1 | 313 → 314 | 3 → 1 | 6 → 6 | 6 → 1 | 1 → 1 |
| **total** | **1,095** | **1,042** | 37 → 31 | 9 → 9 | 10 → 10 | 874 → 846 | 42 → 36 | 46 → 46 | 63 → 49 | 14 → 15 |

**Step by step.** Each M11 build node recounted the 7 apps at its own commit (`nest-ultrafast
check --json` on the cached apps, `results.json` untouched); these are those recounts, not
full corpus runs. The full run gives the last recount's numbers app for app.

| step | recounted at | e-invoice-eu | pwa-rss-reader | veganify-api | nestjs-boilerplate | canvhq | scrape-dojo | openclockwork | total | change |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| before (`results.json`) | `544d7df` | 29 | 44 | 69 | 84 | 160 | 378 | 331 | 1,095 | |
| swagger decorator arguments | `2856c65` | 29 | 44 | 69 | 84 | 160 | 378 | 331 | 1,095 | 0 |
| @nestjs/jwt | `1075189` | 29 | 44 | 69 | 79 | 160 | 374 | 330 | 1,085 | −10 |
| factory instances, `payload.sub` | `e77dcf7` | 29 | 44 | 69 | 78 | 161 | 369 | 329 | 1,079 | −6 |
| @nestjs/passport | `d889ef6` | 29 | 44 | 69 | 69 | 161 | 367 | 326 | 1,065 | −14 |
| caught errors | `34237f9` (`37af86c`: docs) | 29 | 44 | 67 | 69 | 159 | 349 | 325 | 1,042 | −23 |
| full run (this `results.json`) | `db01ad0` | 29 | 44 | 67 | 69 | 159 | 349 | 325 | 1,042 | 0 |

**What went, against the scope report's estimate** (61 to 65 sites for its slices S1 to S5,
measured on the `544d7df` file; S5, a caught error passed to helpers or stored, was not part
of this run, so S1 to S4 are 59 to 61). Of the 68 sites that went:

- 37 @nestjs/jwt and @nestjs/passport sites (estimate 18 + 19 = 37): 11 calls of `JwtService`
  (NU0004 "this call is not supported yet"), 10 classes that extend `PassportStrategy(...)` or
  `AuthGuard(...)` (NU0007 "only a class of this application can be extended here"), 6 guards
  (NU0001), 4 injections of `JwtService` (NU0007), 4 `JwtModule`/`PassportModule` dynamic
  modules and 2 strategies in `providers` (NU0005). nestjs-boilerplate 16, scrape-dojo 11,
  openclockwork 10.
- 23 caught-error sites (estimate 18 for the reads + 4 to 6 for printing = 22 to 24): 18 reads
  of `message` of a non-HttpException, 3 `Logger` arguments typed `any`/`unknown` and 2
  "holds a caught error" uses. scrape-dojo 18, canvhq 2, veganify-api 2, openclockwork 1.
  pwa-rss-reader keeps its one: `logger.error('…', error instanceof Error ? error.stack :
  error)` passes the caught value through a conditional.
- 8 reads of names that built-in prototypes have (NU0004 "`…` is inherited from a JavaScript
  prototype"): 6 `payload.sub` in scrape-dojo, `sort` in nestjs-boilerplate and `search` in
  canvhq on values typed `any`, now read exactly or refused at run time. Not in the estimate.

The scope report expected a net of about −45 after resurfacing (M10's ratio, 27%); it is −53:
15 sites surfaced for 68 that went (22%). Per app against its estimate: nestjs-boilerplate
~68 → 69, scrape-dojo ~350 → 349, openclockwork ~320 → 325 (5 surfaced behind its auth code),
canvhq ~158 → 159, veganify-api ~67 → 67, pwa-rss-reader ~43 → 44, e-invoice-eu 29 → 29. No
app reaches 0, as estimated.

**Newly surfaced, ranked: all 9 messages at the 15 new sites** (code spans shown as `…`; NB
nestjs-boilerplate, CV canvhq, SD scrape-dojo, OC openclockwork):

| # | sites | apps | code: message | first example |
| --- | --- | --- | --- | --- |
| 1 | 5 | 4: NB CV SD OC | NU0004 this call is not supported yet | nestjs-boilerplate src/auth/auth.service.ts:261 |
| 2 | 2 | 1: SD | NU0004 `…` holds a caught error: it can be thrown again (`…`), tested with `…`, read with `…`, `…`, `…`, `…` `…` `…` and `…` (and `…`, `…` where it is an HttpException), and printed by `…` and `…`; other uses (other properties, passing it to a function or storing it) are not supported yet | scrape-dojo src/scrape/scrape-ui.controller.ts:375 |
| 3 | 2 | 1: OC | NU0004 functions are supported only as the callback of `…`, `…`, `…` and `…` | openclockwork src/app/auth/auth.service.ts:218 |
| 4 | 1 | 1: CV | NU0004 `…` can only be used for calling its methods (`…`): it is the instance `…` gives the factory here | canvhq src/auth/auth.module.ts:16 |
| 5 | 1 | 1: SD | NU0004 `…` can only be used for reading and writing its properties (`…`) here | scrape-dojo src/auth/guards/jwt-auth.guard.ts:35 |
| 6 | 1 | 1: SD | NU0004 `…` is async: its promise must be awaited or returned here | scrape-dojo src/auth/services/auth.service.ts:360 |
| 7 | 1 | 1: OC | NU0004 `…` is not supported yet | openclockwork src/app/installation/solo-access.guard.ts:18 |
| 8 | 1 | 1: OC | NU0004 `…` is supported for classes of this application only | openclockwork src/app/auth/auth.service.ts:320 |
| 9 | 1 | 1: NB | NU0010 `…` is not a strategy nest-ultrafast supports: it reads `…` of passport-jwt and passport-local (other strategies, such as OAuth ones, are not supported yet) | nestjs-boilerplate src/auth/strategies/anonymous.strategy.ts:6 |

The 3 reworded sites: canvhq's 2 "holds a caught error" messages now list the supported reads,
and openclockwork's `instanceof` message now names jsonwebtoken's error classes.

**What is left in the 7 apps, ranked: the next blockers.** The 15 most frequent messages of
the 1,042 (code spans as `…`):

| # | diagnostics | apps | code: message |
| --- | --- | --- | --- |
| 1 | 548 | 7 | NU0004 this call is not supported yet |
| 2 | 90 | 6 | NU0004 `…` is supported for classes of this application only |
| 3 | 84 | 3 | NU0004 functions are supported only as the callback of `…`, `…`, `…` and `…` |
| 4 | 36 | 7 | NU0006 `…` is not supported yet |
| 5 | 24 | 4 | NU0001 `…` is not supported yet |
| 6 | 23 | 2 | NU0004 `…` is an injected provider: only its methods can be called (`…`) |
| 7 | 16 | 2 | NU0007 `…` on constructor parameters is not supported yet |
| 8 | 15 | 2 | NU0004 this expression is not supported yet |
| 9 | 14 | 6 | NU0005 dynamic modules of packages are not supported yet (`…`) |
| 10 | 13 | 1 | NU0007 methods of `…` are not supported yet: it is created with `…` in translated code |
| 11 | 11 | 4 | NU0005 `…` entries must be classes declared in this application |
| 12 | 9 | 2 | NU0004 `…` is supported only as `…` or `…` here, a read of one variable |
| 13 | 9 | 2 | NU0004 only constant keys are supported in `…` yet |
| 14 | 8 | 2 | NU0004 iterating a value of type `…` is not supported yet: only arrays and strings are |
| 15 | 7 | 3 | NU0007 injecting `…` from a package is not supported yet |

"This call is not supported yet" is 548 of the 1,042 (53%): the JavaScript standard library,
Prisma and TypeORM calls, as at M10 (554).

**The other 34 measured apps: the swagger fix.** No first stop moved (the "Before → after"
table below: the same counts in every row), and NU0006 is unchanged (301 in the corpus). Their
NU0010 went from 302 to 39, all their diagnostics from 892 to 629 (−263), in 6 apps: mdm-api
205 → 9, idenplane 93 → 53, multiwa 27 → 11, ever-traduora 14 → 6, swetrix 11 → 9, siftgate
28 → 27. 267 @nestjs/swagger sites went, the scope report's 267: 200 "could be `null` or
`undefined` when this decorator runs" (196 in mdm-api), 54 string-literal concatenations and
other literal reads that "ran code", 13 spreads; 5 more multiwa spreads of a `const` that is
not an array literal kept a diagnostic with a precise message ("iterates a value that is not
known to be an array"). 4 new NU0010 come from the new packages' top-level
checks: `new JwtService()` at the top level of 3 multiwa `*.spec.ts` files (its tsconfig, which
`nest build` uses, includes the specs) and `AuthGuard()` at the top level of ever-traduora's
`access.guard.ts`.

**Distinct blockers.** `analyze.mjs` counts @nestjs/jwt, @nestjs/passport, passport,
passport-jwt, passport-local and jsonwebtoken as supported now (their unsupported forms stay
diagnostics, keyed as features), so the package tables lost @nestjs/jwt and @nestjs/passport.
The 7 apps have 12 to 38 distinct core-feature blockers each (12 to 41 at `544d7df`) and 3 to
19 package blockers (3 to 21). Fixing every known blocker in the order of apps blocked still
brings 1 app to zero by the 100th fix and 3 by the 150th. If application code could call any
npm package: 1 app after 1 fix, 2 after 12, 3 after 20, 3 after 30, 11 after 50 (at
`544d7df`: 1, 2, 2, 3, 8). Both comparisons mix this measurement with the wider `SUPPORTED`
set.

### M10: before → after for the 7 apps that reach their modules

Before: `results.json` measured at `1012db9` (2026-12-14, the file M10 started from). After:
the measurement at `544d7df`. Counted from every diagnostic in the two files (code, message
and location); a "site" is a file, line and column. The generated tables of that round
compared with the same `1012db9` file.

M10 added: custom parameter decorators, ParseUUIDPipe and parse-pipe options (`2604507`);
Logger fields of providers and controllers (`fc15e27`); everyday syntax in method bodies
(`?.`, destructuring, parameter defaults, spread, loops, `switch`, `typeof`; `c8eeaed`,
`ca9fb12`); module scope and class shape (module consts, enums, top-level functions,
constructor bodies, getters, static members, inheritance; `2a4b29c`, `9313d5e`, `3ea4147`,
`a71339c`); `try`/`catch`/`finally` and throws of errors that are no HttpException
(`d1069e6`); `@Req()` and `@Res()` (`84e6fcd`, plus the load-order check of decorator
arguments, `2e73e6b`); @nestjs/swagger's decorators as metadata only (`11f00da`, `68c9b81`);
and every nest-cli.json compiler plugin as NU0010 with the tsc and webpack builders
(`11c2243`).

**1,992 → 1,095 diagnostics in the 7 apps (−897, −45%).** The same 7 apps reach their
modules; no other app does, none passes the check and none builds. NU0000, NU0008, NU0009 and
NU0011 are 0 on both sides.

| app | before | after | NU0001 | NU0002 | NU0003 | NU0004 | NU0005 | NU0006 | NU0007 | NU0010 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| e-invoice-eu | 50 | 29 | 19 → 2 | 0 → 0 | 3 → 2 | 13 → 11 | 3 → 3 | 4 → 4 | 6 → 3 | 2 → 4 |
| pwa-rss-reader | 59 | 44 | 4 → 0 | 0 → 0 | 14 → 5 | 23 → 21 | 7 → 7 | 3 → 3 | 7 → 6 | 1 → 2 |
| veganify-api | 111 | 69 | 30 → 4 | 3 → 3 | 14 → 0 | 49 → 47 | 4 → 4 | 6 → 6 | 5 → 5 | 0 → 0 |
| nestjs-boilerplate | 118 | 84 | 43 → 17 | 5 → 5 | 5 → 0 | 36 → 36 | 11 → 11 | 9 → 9 | 9 → 4 | 0 → 2 |
| canvhq | 229 | 160 | 9 → 9 | 1 → 1 | 69 → 2 | 137 → 139 | 4 → 4 | 1 → 1 | 5 → 1 | 3 → 3 |
| scrape-dojo | 601 | 378 | 116 → 4 | 0 → 0 | 31 → 0 | 368 → 307 | 10 → 10 | 17 → 17 | 57 → 38 | 2 → 2 |
| openclockwork | 824 | 331 | 282 → 1 | 0 → 0 | 230 → 1 | 287 → 313 | 3 → 3 | 6 → 6 | 15 → 6 | 1 → 1 |
| **total** | **1,992** | **1,095** | 503 → 37 | 9 → 9 | 366 → 10 | 913 → 874 | 42 → 42 | 46 → 46 | 104 → 63 | 9 → 14 |

**Step by step.** Each M10 build node recounted the 7 apps at its own commit (`nest-ultrafast
check --json` on the cached apps, `results.json` untouched). These are those recounts, not
full corpus runs. The full run here gives the last recount's numbers app for app, so there is
no gap: `11c2243` (compiler plugins) and `544d7df` (root package.json) change nothing for these
7, whose only plugin is @nestjs/swagger's, already NU0010 at `68c9b81`.

| step | recounted at | e-invoice-eu | pwa-rss-reader | veganify-api | nestjs-boilerplate | canvhq | scrape-dojo | openclockwork | total | change |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| before (`results.json`) | `1012db9` | 50 | 59 | 111 | 118 | 229 | 601 | 824 | 1,992 | |
| M10-1 route parameters | `0d9aff1` | 50 | 50 | 111 | 118 | 173 | 590 | 612 | 1,704 | −288 |
| M10-2 Logger | `6a4366d` | 47 | 48 | 102 | 118 | 169 | 535 | 610 | 1,629 | −75 |
| M10-3 everyday syntax | `ca9fb12` (`393c650`: help text only) | 47 | 48 | 101 | 116 | 166 | 525 | 607 | 1,610 | −19 |
| M10-4 module scope, class shape | `a71339c` | 45 | 47 | 101 | 113 | 161 | 501 | 559 | 1,527 | −83 |
| M10-5 exceptions | `7878538` | 45 | 47 | 100 | 113 | 160 | 493 | 562 | 1,520 | −7 |
| M10-6 `@Req()`/`@Res()` | `1ec5d65` | 44 | 47 | 95 | 108 | 160 | 491 | 560 | 1,505 | −15 |
| @nestjs/swagger decorators | `68c9b81` (`3fcf346`: docs) | 29 | 44 | 69 | 84 | 160 | 378 | 331 | 1,095 | −410 |
| full run (this `results.json`) | `544d7df` | 29 | 44 | 69 | 84 | 160 | 378 | 331 | 1,095 | 0 |

**What went, against the scope report's estimates** (807 core diagnostics for M10-1..6, 415
for the swagger decorators, measured on the 1012db9 file). 1,262 sites that had a diagnostic
at `1012db9` have none now; 20 more kept a diagnostic with another message. Of the 1,262:

- 415 swagger decorators (NU0001 `` `@ApiX` is not supported yet ``): the estimate exactly.
- 52 openclockwork use sites of `JwtAuthGuard` (NU0001 "has no `canActivate()` method"). That
  is not a fix: a class that `extends AuthGuard('jwt')` is now reported once, where it is
  declared (NU0007 "only a class of this application can be extended here", 10 sites in
  nestjs-boilerplate, scrape-dojo and openclockwork). It belongs to @nestjs/passport, the next
  run.
- 795 core sites, against the estimate of 807. Per step, the build nodes counted these
  removals at their commits (estimate in brackets): route parameters 298 (297), Logger 85
  (112; error-logging calls sat behind `try`, and injected Loggers stay NU0007), syntax 127
  (127), module scope 219 (126; it includes the 52 guard sites and 71 helper and static
  calls), exceptions 101 (86; 3 of them only reworded), `@Req()`/`@Res()` 56 (59), swagger 415
  (415). The step counts add up to more than the end-to-end count because some diagnostics
  surfaced at one step and went at a later one (`try` statements surfaced by syntax, removed
  by exceptions).

**Hidden NU0004s surfaced, as expected.** NU0004 went from 913 to 874, only −39: 384 NU0004
sites went, and 344 NU0004 sites appeared where there was no diagnostic before. They are the
next construct of method bodies that now compile further (NU0004 reports only the first
unsupported construct per body), and the bodies of route handlers that a rejected parameter
(a custom decorator, ParseUUIDPipe, `@Req()`/`@Res()`, defaults or destructuring) used to
hide whole. All 364 new sites: 344 NU0004, 14 NU0007, 5 NU0010, 1 NU0001. NU0004 is now 874 of
the 1,095 diagnostics (80%). Expect the same again behind each next fix.

**Newly surfaced, ranked: the input for the next run.** The 15 most frequent messages at the
364 new sites (code spans in a message shown as `…`; EI e-invoice-eu, PW pwa-rss-reader, VG
veganify-api, NB nestjs-boilerplate, CV canvhq, SD scrape-dojo, OC openclockwork):

| # | sites | apps | code: message | first example |
| --- | --- | --- | --- | --- |
| 1 | 187 | 7: all | NU0004 this call is not supported yet | e-invoice-eu src/format/format.factory.service.ts:55 |
| 2 | 29 | 5: EI NB CV SD OC | NU0004 `…` is supported for classes of this application only (`new` of a package or built-in class) | e-invoice-eu src/format/format.factory.service.ts:46 |
| 3 | 28 | 2: CV OC | NU0004 functions are supported only as the callback of `find`, `findIndex`, `filter` and `map` | canvhq src/workspaces/workspaces.service.ts:137 |
| 4 | 18 | 3: CV SD OC | NU0004 `err.message` of a caught error is supported only where TypeScript knows it is an HttpException | canvhq src/privacy/data-cleanup.service.ts:25 |
| 5 | 15 | 2: SD OC | NU0004 `this.x` is an injected provider: only its methods can be called | scrape-dojo src/scrape/services/scrape-execution.service.ts:34 |
| 6 | 13 | 1: SD | NU0007 methods of `…` are not supported yet: it is created with `new` in translated code | scrape-dojo src/_logger/scrape-logger.service.ts:32 |
| 7 | 8 | 1: NB | NU0004 `process.env` is supported only as `process.env.NAME` or `process.env['NAME']` here | nestjs-boilerplate src/database/config/database.config.ts:76 |
| 8 | 8 | 2: SD OC | NU0004 iterating a value of type `…` is not supported yet: only arrays and strings are (Map/Set iterators) | scrape-dojo src/scrape/services/scrape-variables-sync.service.ts:23 |
| 9 | 6 | 2: CV SD | NU0004 only constant keys are supported in `object[key]` yet | canvhq src/access/access.service.ts:97 |
| 10 | 6 | 2: SD OC | NU0004 `res` can only be used for calling its methods as a statement here | scrape-dojo src/scrape/scrape-ui.controller.ts:190 |
| 11 | 5 | 3: NB CV SD | NU0004 `…` is inherited from a JavaScript prototype; reading it is not supported | nestjs-boilerplate src/users/users.controller.ts:82 |
| 12 | 4 | 3: EI VG CV | NU0004 `request` can only be used for reading and writing its properties here | e-invoice-eu src/utils/logging.interceptor.ts:20 |
| 13 | 4 | 3: PW VG SD | NU0004 a `Logger` argument typed `any` or `unknown` is not supported | pwa-rss-reader src/modules/blog/blog-refresh.scheduler.ts:45 |
| 14 | 4 | 2: CV SD | NU0004 `err` holds a caught error: it can be thrown again, tested with `instanceof`, and read where it is an HttpException | canvhq src/storage/storage.service.ts:133 |
| 15 | 4 | 2: CV OC | NU0004 this expression is not supported yet | canvhq src/health/health.controller.ts:21 |

**"this call is not supported yet" is the wall now: 554 of the 1,095 diagnostics (51%), in all
7 apps.** By what is called (a heuristic on the source text at the location and the
attribution; the method name decides the built-in row, so `req.get()` counts there):

| callee | sites now | apps | of them new sites |
| --- | --- | --- | --- |
| the Prisma client (`this.prisma.*`, `tx.*`) | 133 | 2 | 18 |
| methods of strings, arrays, Map/Set, Date, RegExp, Buffer | 132 | 5 | 70 |
| TypeORM repositories and DataSource | 92 | 2 | 10 |
| other npm and `@nestjs/*` packages (redis, @nestjs/jwt, @aws-sdk/client-s3, bcrypt, ...) | 69 | 7 | 37 |
| JavaScript and Node globals (`Math`, `Array.from`, `Number.*`, `JSON`, `Object.*`, `fetch`, timers) | 49 | 4 | 22 |
| Node built-in modules (crypto, path, fs) | 40 | 5 | 13 |
| other (app objects held in values, Logger and `res` forms, package objects in fields) | 39 | 6 | 17 |

So the JavaScript standard library (181) and the two ORMs (225) are most of the next wall,
as the scope report expected.

**The other 34 measured apps.** No first stop moved and their NU0006 are unchanged, but they
carry 291 more diagnostics, all NU0010 from the @nestjs/swagger checks that run over the whole
program (the arguments of its decorators must exist when the class is defined) and from the
compiler-plugin check, in 13 apps: 204 "`X` could be `null` or `undefined` when this decorator
runs" (mdm-api 199, idenplane 5), 61 "runs code when the class is defined", 18 spread elements,
4 compiler plugins (invoicerr, nest-admin, uhq-panel-os, wikidocs), 2 @nestjs/swagger releases
below the 12.1.3 floor (invoicerr 12.1.2, shipkeep 12.0.5), 1 circular import (wikidocs) and 1
`@ApiTags()` with an object (idenplane). Two of them look like over-rejection, worth a look in
the next run: 53 of the 62 "runs code" in the corpus are concatenations of string literals
(`'…' + '…'` in a `description`; idenplane 31, multiwa 12, ever-traduora 9, swetrix 1), and 192
of mdm-api's 199 read `EXAMPLES.…`, an object-literal `const` imported through the `export *`
barrel `@ukef/constants` (not investigated further).

**Distinct blockers.** The 7 apps now have 11 to 41 distinct core-feature blockers each (15 to
43 at `1012db9`). Their package blockers did not change (scrape-dojo +1: puppeteer, now named
by a diagnostic). `analyze.mjs` counts `@nestjs/swagger` as supported since M10 (where an app
calls `SwaggerModule.setup`, that stays an NU0006 feature blocker). Fixing every known blocker
in the order of apps blocked brings no app to zero before the 100th fix, 1 by the 100th and 3
by the 150th (at `1012db9`: 1 by the 100th, 3 by the 150th). If application code could call
any npm package: 1 app after 1 fix, 2 after 12, 2 after 20, 3 after 30, 8 after 50 (at
`1012db9`: 1 after 2, then 2, 4, 6 and 10). The surfaced NU0004 messages and the new NU0010
keys make the tail longer; a "fix" is one blocker key, as fine-grained as a message.

**The closest app is still e-invoice-eu (no services), now 29 diagnostics (50 before).** Left:
6 in `main.ts` (`new Logger()` before `NestFactory.create()`, Swagger's `DocumentBuilder`,
`createDocument` and `setup`, the `@nestjs/core` 12.5.0 floor, a `logger.log()` after
`listen`); the @nestjs/swagger 12.1.2 floor (12.1.3) and the swagger compiler plugin in
nest-cli.json (NU0010); `ConfigModule` `validate` and a `ConfigService` subclass; file upload
(2 interceptors, 2 `@UploadedFiles`, `MulterModule.registerAsync()`); `Logger` injected (2) and
listed in `providers` (2); the workspace package `@e-invoice-eu/core` (8: 3 calls, 3 `new`, 2
schema constants returned as values); a js-yaml call; and `request` passed on in an interceptor.

### The 0.3.0 round: `1012db9` against `5858dd0`

The measurement at `1012db9` (the frontend of `0f99d65` plus the `.catch()` handler check of
`64af690`, which adds 2 NU0006, and a help-text fix) came after four changes against the
previous one (`results.json` at `5858dd0`, measured at `1ed7322`): TypeScript 5 tsconfigs read
with TypeScript 5's rules plus the TS5069 fix (`e0aa360`), the tsconfig and entry file chosen
the way `nest build` does (`e55df76`), and two rounds of `main.ts` forms (`c7aa033`/`4d69334`:
call forms, consts, listen host, CORS, `.catch()`; `95fa548`/`0f99d65`: ConfigService, Logger,
`useLogger`). In short, with the numbers as measured at `1012db9` (the generated "Before →
after" table below now compares `57473f4` with `4119e9d`, the M14 round):

- **NU0000 is no longer the wall.** As-is, 24 apps stopped at NU0000 before, 13 now. Of the
  13 apps whose own `tsc` passed, 12 now get past NU0000 (the retired ts6-config pass got
  9). The one left, dyrectorio, has a single TS2339 (`toUpperCase` on `never`,
  `deploy.mapper.ts:627`) that TypeScript 6's checker reports and its own 5.9.3 does not; no
  compiler option turns that off, and the diagnostic's help says so. The other 12 NU0000
  apps fail their own `tsc` too: 10 upgraded apps after the Nest 12 bump, immich (a native
  workspace package that is not built here) and twenty (built by SWC without a type check;
  about 70,700 errors).
- **NU0008 is gone.** 3 apps stopped at the project layout before (4 in ts6-config), none
  now: swetrix (a Nest monorepo project), goat-it-api and ghostfolio (solution-style
  tsconfigs) are read the way `nest build` reads them. ghostfolio then meets the 2 TypeScript
  errors its own TypeScript 6.0.3 reports after the bump (the Nest 12 throttler's
  `ThrottlerGuard`).
- **main.ts is now where most apps stop.** 21 apps have only main.ts diagnostics (NU0006, or
  NU0010 version floors), and 7 get past main.ts into their modules (0 before, counted the
  same way: module diagnostics outside the bootstrap's files). 28 apps have NU0006
  diagnostics (14 before), 301 of them (68 before). That growth is partly more precise
  reading: the bootstrap reader now goes on past a form it cannot reproduce and lists every
  statement, where it used to stop at the call form. What the check no longer reports is
  in the second table below: the message for an unrecognised `bootstrap()` call (8 apps;
  their `.catch()`, `void` and imported forms are read now, or diagnosed more precisely),
  the listen port from configuration or a variable (6), `app.get(ConfigService)` (5) and
  CORS options (2).
- **What the fixes uncovered.** 131 blockers are diagnosed now that the drop-in check did
  not report before (the 40 most common are in the tables). In `main.ts`: other code in
  `bootstrap()` (21 apps: Swagger setup, helper calls, conditions), Express middleware and
  settings (9), entry-file statements (7), the `rawBody` and `logger` create options (6),
  `useStaticAssets` (4), signal handling (4), `enableVersioning` (3). In the 7 apps whose
  modules are read now (canvhq, veganify-api, pwa-rss-reader, e-invoice-eu, openclockwork,
  scrape-dojo, nestjs-boilerplate), the application code meets the subset nest-ultrafast
  compiles: NU0004 statements, calls, optional chaining, destructuring and method
  parameters; NU0007 constructor bodies and class inheritance; `@Res()` and `@Req()`;
  `Logger` of @nestjs/common used as a value (6 apps). Those 7 have 15 to 43 distinct
  core-feature blockers each, against 1 to 9 for an app still stopped at `main.ts`, which
  suggests those apps hide more behind their `main.ts`. Version floors (NU0010) appear on 7
  apps now: `@nestjs/core` 12.0.1 to 12.5.0 on kan, canvhq, currencyinfo and e-invoice-eu
  (floor 12.6.2), and, as `@nestjs/core` loads them, express 5.2.1 (orderrestro,
  scrape-dojo), class-validator 0.14.3 (scrape-dojo) and rxjs 7.8.1 (openclockwork).
- **Packages dominate, unchanged.** Every measured app imports packages nest-ultrafast does
  not reproduce: a median of 22 per app (5 `@nestjs/*`, 16 other npm packages), 454
  different ones (21 `@nestjs/*`, 23 third-party Nest integrations, 410 other npm
  packages). The import scan reads the source whatever the check reaches, so these numbers
  did not move. `@nestjs/swagger` is in 32 of the 41 apps, `@nestjs/schedule` in 24,
  `@nestjs/jwt` in 22.
- **Package by package against interop, re-estimated.** Fixing every known blocker in the
  order of apps blocked, no app reaches zero by the 75th fix, 1 does by the 100th and 3 by
  the 150th (before: none before the 76th, 1 by the 100th). If application code could call
  any npm package, 1 app reaches zero known blockers after 2 fixes, 2 after 12, 4 after 20,
  6 after 30 and 10 after 50 (before: 1 after 11, 6 after 20). The first of them, dx-desk,
  is a lower bound: its `main.ts` builds the app in a `createApp()` helper, so its modules
  are not read yet. The direction holds: package by package, the first app reaches zero
  around the 100th fix; with a way to run arbitrary npm code, the first apps are a few to a
  few dozen fixes away.
  The revealed module-level blockers make that tail longer than the previous estimate (6
  apps at 30 fixes instead of 20). A "fix" here is one distinct blocker key, and the NU0004
  and NU0007 keys are as fine-grained as the diagnostic messages, so for the language
  subset the count of fixes overstates the number of separate pieces of work.

### orderrestro: passing main.ts in one recount, 12 NU0006 now

The bootstrap round's recount at `4d69334` recorded orderrestro as passing `main.ts` and
the whole check. That was wrong: at `4d69334` the frontend crashed on orderrestro
(`readCorsOptions` read `origin: corsOrigins`, a `const`, with the bootstrap context where
the project belongs: `TypeError ... getSymbolAtLocation`, exit 2, `"status": "error"` with
no diagnostics), and the recount read the empty diagnostic list as a pass. Rerunning
`4d69334`'s frontend on the cached app reproduces the crash. `0f99d65` fixed it, and the
same `main.ts` (`apps/backend/src/main.ts` with `tsconfig.build.json` in both; the `e55df76`
lookup maps the build output back to that same file) now reports what it holds: a
`const` Set and helper functions in the entry file (`src/main.ts:24`), `process.env.JWT_SECRET
= resolveJwtSecret()`, `rawBody: true`, helmet and two more `app.use()`, an `if` on
`TRUST_PROXY`, `configureJsonBodyParsers(app)`, CORS origins from `process.env`,
`useStaticAssets` and more: 12 NU0006, plus the express 5.2.1 version floor (NU0010).

### TypeScript 5 apps

nest-ultrafast type-checks every app with **its own TypeScript 6.0.3**. Before
`e0aa360`, that made it not drop-in for apps still on TypeScript 5.x, Nest 12 apps included.
In the previous measurement 24 apps stopped at NU0000 as-is; their own TypeScript was 5.9.x
on 21 of them (5.8.3, 6.0.2 and 6.0.3 on one each). The app's own `tsc --noEmit` passed
on 13 of the 24: 12 on TypeScript 5.9.3 (invoicerr and 11 upgraded apps) and shipkeep on
6.0.3. Two of those 13 were also held back by a nest-ultrafast bug, TS5069: shipkeep and
openclockwork (one of the twelve on 5.9.3), where the frontend set `composite: false` but
kept `declarationMap`.

Now the frontend reads a TypeScript 5 app's tsconfig with TypeScript 5's defaults and rules,
and TS5069 is fixed: 12 of those 13 apps get past NU0000 (dyrectorio's checker difference
is the one left, above). shipkeep also needed its workspace packages built (`prepare` in
`apps.toml`): without them the project-layout round's recount found 379 NU0000 errors, the
same per code as its own `tsc`, 211 of them TS2307 for the unbuilt `@shipkeep/*`. Nest 12's own tooling still points at TypeScript 6:
`@nestjs/schematics` 12 has a peer dependency on TypeScript `^6.0.0`, which 18 of the 22
upgraded apps do not meet.

### Nest 11 apps after the bump

Input for the Nest 11 decision (22 apps, all upgraded with only dependency versions
changed, 307 rewrites in 29 files; every `@nestjs/*` package they use has a Nest 12
release):

- **They install, with help.** All 22 installed; 13 needed a fallback (11 npm apps
  `--legacy-peer-deps`, 4 the engines.node check off), against 2 of the 20 Nest 12 apps.
  20 of 22 end up with a direct dependency whose peer range excludes the installed Nest or
  TypeScript (Nest 12 apps: 7 of 20): `@nestjs/schematics` 12 wants TypeScript 6 (18 apps),
  and third-party Nest libraries still declare Nest ≤11 peers (`nestjs-pino` 6 apps,
  `@nest-lab/throttler-storage-redis` 4, `nestjs-zod` 4, `@sentry/nestjs` 3, ...).
- **The bump breaks types in some.** With their own TypeScript, 10 of the 22 fail to
  type-check after the bump (hoppscotch, tooljet, abc-user-feedback, corvo-nfse,
  libre-closet, openathlete, daily-hot-api, vela-server, ratingo, and now ghostfolio, whose
  own `tsc` did not run before because the check stopped at NU0008). The errors read like
  Nest 12 API changes: `ConfigModule` validation options (`abortEarly`, `allowUnknown`) no
  longer typed, `IAuthGuard.getAuthenticateOptions` and passport strategy signatures,
  dynamic-module factories, the throttler guard's members. The corpus cannot say how many
  of these the apps had before the bump (it does not install them unbumped), so treat 10 as
  an upper bound for "the bump breaks the type check" (tooljet's also include a workspace
  plugin package that is not built here).
- **The TypeScript 6 wall is gone for them.** As-is, 11 of the 22 stop at NU0000 now (20
  before): the 10 whose own TypeScript fails too, and dyrectorio.
- **Beyond that they look like the Nest 12 apps:** the same packages, `main.ts` forms and
  module-level blockers. Supporting Nest 11 directly would remove the install fallbacks and
  the bump's type errors, not the blockers that stop the Nest 12 apps.

### Method notes and limits

- `results.json` keeps every diagnostic with its location and attribution, except
  TypeScript's own errors past the first 200: an app that does not type-check can have
  tens of thousands (twenty: about 70,700, one cause repeated). For those
  `typescriptErrors` counts them per TS code, and the full list is in
  `<cache>/<app>.as-is.diagnostics.json`.
- Workspace packages are built with pnpm where the app needs their build output, and with
  `apps.toml`'s `prepare` where the package manager cannot (shipkeep); native addons are not
  built (immich's `@immich/native-core`, a Rust napi module, so immich stops at NU0000 on its
  imports). twenty builds with SWC and `typeCheck: false`, so it never type-checks; its own
  `tsc` fails too. ToolJet's private `server/ee` submodule is not fetched and nothing in the
  results points at it; ToolJet's `@tooljet/plugins` (`file:../plugins`) is not built here,
  which its own `tsc` reports too.
- Installs skip lifecycle scripts, and pnpm workspaces are built without native addons;
  versions are what each lockfile resolves (an upgraded app's lockfile is updated by the
  install).
- The package split is by name: `@nestjs/*`; a name containing "nest" (third-party Nest
  integrations); everything else. ORMs and other npm packages (`@prisma/client`, `pg`,
  `bcrypt`) fall in the last group.
- How diagnostics were attributed to packages is in the "Attribution" line under the Apps
  table. A diagnostic that names no package (the application's own code, statements in
  `main.ts`) is grouped as a core feature by code and message.
- Until M15 the cache (`corpus/.cache/real`) was inside this repository, so TypeScript could
  resolve a package the app does not install (or installs without types) from the
  repository's own `node_modules`, and a package that nest-ultrafast's workspaces added there
  changed an app's NU0000 errors without any change to nest-ultrafast or the app (M14: 4
  errors in dyrectorio, tooljet and hoppscotch). The cache now lives outside the repository
  behind an ancestor guard ("Cache outside the repository").
- "Where it stops" is read from the diagnostics: the frontend reads the modules whenever the
  bootstrap reaches `NestFactory.create(RootModule)`, so an app counted as "bootstrap
  diagnostics only" may have had its modules read without a diagnostic. Module diagnostics are
  the codes only the module reader reports (NU0001, NU0002, NU0003, NU0005, NU0007), outside the
  files with an NU0006 (since M15; before, any code but NU0000/6/8/10 counted, which bootstrap
  helpers compiled as application code now produce too).

### Tables

The tables are generated from `results.json` by `node corpus/real/analyze.mjs --write`; the
"before" columns come from `results.json` at `03d825e` (the `969caaf` measurement), read
with `git show`.
"own TS" is the app's installed TypeScript, with `ok`/`fails` where its own `tsc` ran (only
where the check stopped at NU0000). "nest build" is the builder in the app's
`nest-cli.json` (`-`: none in the app directory). "known blockers" counts distinct
blockers per group.

<!-- analysis:start (generated by node corpus/real/analyze.mjs --write) -->
Measured 2026-12-27 on darwin arm64, Apple M5, 32 GB, Node.js v26.15.0, nest-ultrafast `795de70fe467`; Nest 12 bump target `12.6.3`.

#### Status

| | apps | drop-in check |
| --- | --- | --- |
| Nest 12, as-is | 20 | install_error 1, unsupported 19 |
| Nest 11, upgraded | 22 | install_error 1, unsupported 21 |
| all | 42 | install_error 2, unsupported 40 |

#### Before → after

Before: `results.json` at 40bf871 (measured 2026-12-21 at nest-ultrafast `3f9733b`). After: this measurement (`795de70`). Both the drop-in check. Apps counted; NU0006 diagnostics counted.

| | before | after |
| --- | --- | --- |
| where it stops: install failed | 1 | 2 |
| where it stops: NU0000, the app's own tsc fails too | 12 | 11 |
| where it stops: NU0000, the app's own tsc passes | 1 | 1 |
| where it stops: bootstrap diagnostics only (main.ts and the functions it calls) | 7 | 4 |
| where it stops: module diagnostics | 21 | 24 |
| apps with NU0000 | 13 | 12 |
| of them the app's own tsc passes | 1 | 1 |
| apps with main.ts diagnostics (NU0006) | 26 | 25 |
| NU0006 diagnostics | 114 | 133 |
| apps with module diagnostics (the modules were read) | 21 | 24 |
| apps past the frontend (wiring, lowering, check passes) | 0 | 0 |
| builds | 0 | 0 |

#### Blockers diagnosed now that the drop-in check did not report before: 196, the 40 in the most apps

What the fixes uncovered (behind diagnostics that hid the rest of a method, route or file), and new or more precise messages for the same code.

| Blocker | apps | which |
| --- | --- | --- |
| NU0004 the call `…` at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet | 8 | swetrix, invoicerr, idenplane, goat-it-api, currencyinfo, siftgate, scrape-dojo, nestjs-boilerplate |
| NU0004 the `…` statement at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet | 6 | swetrix, invoicerr, bloom-backend, currencyinfo, siftgate, multiwa |
| dotenv | 4 | mdm-api, bloom-backend, ever-traduora, uhq-panel-os |
| NU0004 the `…` loop at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet | 4 | bookorbit, swetrix, idenplane, shipkeep |
| @nestjs/swagger: `…` of @nestjs/swagger is not supported on Fastify yet: its pages are reproduced as Express serves them | 3 | bookorbit, goat-it-api, multiwa |
| handlebars | 3 | swetrix, ever-traduora, scrape-dojo |
| NU0004 `…` takes one arrow function here | 3 | bookorbit, report-daily, ever-traduora |
| NU0004 regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `…` yet | 3 | bookorbit, mdm-api, report-daily |
| NU0004 this expression is not supported yet | 3 | bookorbit, report-daily, pwa-rss-reader |
| NU0010 `…` is not supported in an application on Fastify: its guard is reproduced on Express's request and response | 3 | bookorbit, goat-it-api, multiwa |
| @nestjs/bullmq | 2 | invoicerr, report-daily |
| `Res` (@nestjs/common): `…` is not supported on Fastify yet: what a handler does with Fastify's reply is not reproduced | 2 | bookorbit, report-daily |
| bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance) | 2 | idenplane, multiwa |
| custom decorators of the application | 2 | bookorbit, report-daily |
| drizzle-orm | 2 | bookorbit, report-daily |
| nestjs-pino | 2 | bookorbit, report-daily |
| NU0004 `…` can only be used for calling its methods (`…`): it is the instance `…` gives the factory here | 2 | bookorbit, report-daily |
| NU0004 `…` can only be used for nothing yet: a constructor parameter that holds a value can be read as a parameter property (`…`, then `…`) here | 2 | bookorbit, report-daily |
| NU0004 `…` holds a caught error: it can be thrown again (`…`), tested with `…`, read with `…`, `…`, `…`, `…` `…` `…` and `…` (and `…`, `…` where it is an HttpException), and printed by `…` and `…`; other uses (other properties, passing it to a function or storing it) are not supported yet | 2 | bookorbit, report-daily |
| NU0004 `…` is an injected provider: only its methods can be called (`…`) | 2 | bookorbit, report-daily |
| NU0004 `…` is async: its promise must be awaited or returned here | 2 | bookorbit, report-daily |
| NU0004 `…` is not a field of `…` | 2 | bookorbit, report-daily |
| NU0004 `…` is not an HttpException of @nestjs/common | 2 | bookorbit, report-daily |
| NU0004 `…` is not supported yet | 2 | bookorbit, currencyinfo |
| NU0004 `…` is not supported yet: Node calls this decorator when `…` is defined, which calls `…`, and the binary does not run the code of the application'…'s decorators and of those made with `…`, `…`, `…` or `…` | 2 | nest-admin, scrape-dojo |
| NU0004 `…` is not supported: it takes a regular expression, and nest-ultrafast has no engine with V8's `…` semantics yet | 2 | bookorbit, report-daily |
| NU0004 `…` is supported for classes of this application only | 2 | bookorbit, report-daily |
| NU0004 `…` is supported only as `…` yet | 2 | bookorbit, report-daily |
| NU0004 a replacement function of `…` is not supported yet | 2 | bookorbit, report-daily |
| NU0004 an `…` handler returns an Observable of `…`, `…`, `…`, `…` or `…` here | 2 | canvhq, scrape-dojo |
| NU0004 async callbacks are not supported yet | 2 | bookorbit, report-daily |
| NU0004 computed and private property names are not supported yet | 2 | bookorbit, report-daily |
| NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) | 2 | bookorbit, report-daily |
| NU0004 iterating a value of type `…` is not supported yet: only arrays, strings, `…`s, `…`s and their iterators are | 2 | bookorbit, report-daily |
| NU0004 method parameters must be plain ASCII names (no rest parameters) here | 2 | bookorbit, report-daily |
| NU0004 only `…`, `…` and `…` of a caught error are supported yet | 2 | bookorbit, report-daily |
| NU0004 only constant keys are supported in `…` yet | 2 | bookorbit, report-daily |
| NU0004 spread arguments are not supported yet | 2 | bookorbit, report-daily |
| NU0004 the `…` operator is not supported yet | 2 | bookorbit, report-daily |
| NU0004 the assignment to `…` at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet | 2 | invoicerr, shipkeep |

#### Blockers the drop-in check reported before and no longer reports: 16

| Blocker | apps | which |
| --- | --- | --- |
| @nestjs/core: installed version outside the tested range | 3 | bookorbit, report-daily, multiwa |
| `Sse` (@nestjs/common): `…` is not supported yet | 3 | canvhq, siftgate, scrape-dojo |
| bootstrap: another HTTP adapter (Fastify, a custom adapter) | 2 | report-daily, multiwa |
| NU0010 importing `…` (`…`) is not supported yet: jobs made at run time (`…`, `…` with `…`) and cron's own objects come with M17b; declare the job with `…` instead | 2 | bookorbit, uhq-panel-os |
| @nestjs/config: `…` of @nestjs/config at the top level of a file is not supported yet | 1 | report-daily |
| `NestFactory` (@nestjs/core): this call is not supported yet | 1 | shipkeep |
| `SerializeOptions` (@nestjs/common): `…` is not supported yet | 1 | nestjs-boilerplate |
| bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger) | 1 | siftgate |
| bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 1 | goat-it-api |
| NU0004 `…` is not a parameter or a local of this method | 1 | bloom-backend |
| NU0004 this call is not supported yet | 1 | multiwa |
| NU0010 `…` is code of the package nestjs-pino: calling it is not supported | 1 | report-daily |
| NU0010 `…` of `…` (@nestjs/schedule) is not supported yet | 1 | pwa-rss-reader |
| NU0010 `…` of `…`: `…` is not a literal | 1 | bloom-backend |
| NU0010 the expression of `…`: `…` is not a literal | 1 | uhq-panel-os |
| TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump | 1 | ghostfolio |

#### Where the drop-in check stops

| first stop | Nest 12 apps | upgraded apps |
| --- | --- | --- |
| install failed | 1 | 1 |
| NU0000, the app's own tsc fails too | 2 | 9 |
| NU0000, the app's own tsc passes | 0 | 1 |
| bootstrap diagnostics only (main.ts and the functions it calls) | 3 | 1 |
| module diagnostics | 14 | 10 |

The check stops at NU0000 on 12 apps (2 Nest 12, 10 upgraded). The app's own TypeScript (`tsc --noEmit` on the tsconfig `nest build` uses, after the bump for upgraded apps) passes on 1 of them (dyrectorio) and fails on 11. Their own TypeScript versions: 5.8.3 1, 5.9.3 10, 6.0.2 1. TypeScript installed by all measured apps: 5.x 24, 6.x 15, 7.x 1.

#### Apps

| App | Nest | upgraded | adapter | size | own TS | nest build | status | where it stopped before (drop-in) | where it stops now | known blockers: packages / features / version |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [immich](https://github.com/immich-app/immich/tree/a24ee80125fa0450527b52065fc80d4c57e82e19) | 12 |  | express | L | 6.0.2 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 62 / 0 / 1 |
| [twenty](https://github.com/twentyhq/twenty/tree/68df7f825b41540ac5f205722f3814405563ccb5) | 12 |  | express | XL | 5.9.3 fails | swc, no type check | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 130 / 0 / 1 |
| [bookorbit](https://github.com/bookorbit/bookorbit/tree/db95b854e2d430ec2ff020acc834b2b98193466f) | 12 |  | fastify | XL | 6.0.3 | swc | unsupported | bootstrap diagnostics only (main.ts and the functions it calls) | module diagnostics | 34 / 129 / 0 |
| [swetrix](https://github.com/Swetrix/swetrix/tree/a9c96899f208afe53fb8d855813d06971bd7a7d4) | 12 |  | express | L | 6.0.3 | - | unsupported | module diagnostics | module diagnostics | 27 / 11 / 0 |
| [invoicerr](https://github.com/invoicerr-app/invoicerr/tree/592a3dbb498f0a4d69c39d173209c9b51ac19730) | 12 |  | express | XL | 5.9.3 | tsc | unsupported | bootstrap diagnostics only (main.ts and the functions it calls) | bootstrap diagnostics only (main.ts and the functions it calls) | 34 / 17 / 0 |
| [idenplane](https://github.com/idenplane/idenplane/tree/a5a8f16ed1b900f52bb54bfb68534de75231363e) | 12 |  | express | XL | 6.0.3 | tsc | unsupported | module diagnostics | module diagnostics | 24 / 111 / 0 |
| [shipkeep](https://github.com/shipkeepdev/shipkeep/tree/4faf72d08ea44c99e8a6c1dc4f4ec2148e25ceca) | 12 |  | express | L | 6.0.3 | - | unsupported | module diagnostics | module diagnostics | 24 / 61 / 2 |
| [competition-factory-server](https://github.com/CourtHive/competition-factory-server/tree/7005064245fb3415f8bcb9793dae0a2500eb73ba) | 12 |  | express | L | - | tsc | install_error | install failed | install failed | 0 / 0 / 1 |
| [goat-it-api](https://github.com/antoinezanardi/goat-it-api/tree/c25ee7badf3a00540a8fd1e5192e10d246b833fc) | 12 |  | fastify | M | 6.0.3 | - | unsupported | bootstrap diagnostics only (main.ts and the functions it calls) | module diagnostics | 9 / 9 / 0 |
| [mdm-api](https://github.com/UK-Export-Finance/mdm-api/tree/86def9e139b5c0913e5748c170efcc2c1d866d86) | 12 |  | express | M | 6.0.3 | tsc | unsupported | module diagnostics | module diagnostics | 10 / 25 / 2 |
| [bloom-backend](https://github.com/chaynHQ/bloom-backend/tree/5fd1bbe4a159313b976f67a4c4fc23b1c86479f1) | 12 |  | express | M | 6.0.3 | tsc | unsupported | module diagnostics | module diagnostics | 19 / 60 / 0 |
| [kan](https://github.com/kanbn/kan/tree/17b6689245d74b7e7b483f98f91b7e55fd7b41c4) | 12 |  | express | M | 5.9.2 | swc | unsupported | module diagnostics | module diagnostics | 10 / 30 / 0 |
| [nest-admin](https://github.com/buqiyuan/nest-admin/tree/40be7066d14141783a952c9b24693bb428fee15f) | 12 |  | express | M | 6.0.3 | tsc | unsupported | bootstrap diagnostics only (main.ts and the functions it calls) | bootstrap diagnostics only (main.ts and the functions it calls) | 20 / 8 / 1 |
| [report-daily](https://github.com/daetojecactus/report-daily/tree/0f9ba7ce7b64b11ab98d958042432bacd658cd8d) | 12 |  | fastify | M | 6.0.3 | swc | unsupported | bootstrap diagnostics only (main.ts and the functions it calls) | module diagnostics | 17 / 43 / 1 |
| [canvhq](https://github.com/qaribhaider/canvhq/tree/1003f17224a27a65bb997b39353468a60d1f989f) | 12 |  | express | M | 6.0.3 | tsc | unsupported | module diagnostics | module diagnostics | 7 / 36 / 0 |
| [currencyinfo](https://github.com/Adamant-im/currencyinfo/tree/e9cf32e21d5db6a42dea6042bb7923155c99fb54) | 12 |  | express | M | 6.0.3 | swc | unsupported | module diagnostics | module diagnostics | 8 / 24 / 1 |
| [veganify-api](https://github.com/frontendnetwork/Veganify-API/tree/d47f67208890bce934cde94e9a9bc2378dcf84a8) | 12 |  | express | S | 7.0.2 | - | unsupported | module diagnostics | module diagnostics | 7 / 15 / 0 |
| [pwa-rss-reader](https://github.com/dsyncerek/pwa-rss-reader/tree/c2126c7c900ef2c6ed68e869ec8c36b8e81698e7) | 12 |  | express | S | 6.0.3 | tsc | unsupported | module diagnostics | module diagnostics | 3 / 10 / 0 |
| [e-invoice-eu](https://github.com/gflohr/e-invoice-eu/tree/849848c6203b5191d45b4b09f1005dd7c6e30484) | 12 |  | express | S | 6.0.3 | tsc | unsupported | module diagnostics | module diagnostics | 3 / 3 / 0 |
| [lemuria](https://github.com/7185/lemuria/tree/5dc2deef38fdeca55a87354137fb4e4e0d80c583) | 12 |  | express | S | 6.0.3 | swc | unsupported | bootstrap diagnostics only (main.ts and the functions it calls) | bootstrap diagnostics only (main.ts and the functions it calls) | 9 / 1 / 1 |
| [ghostfolio](https://github.com/ghostfolio/ghostfolio/tree/e078f713b1650ea033b684b6fba64b1a0c3578c0) | 11 | yes | express | L | - | - | install_error | NU0000, the app's own tsc fails too | install failed | 0 / 0 / 1 |
| [hoppscotch](https://github.com/hoppscotch/hoppscotch/tree/f690151d3f262c97305f87ddf141c6c39699b21e) | 11 | yes | express | M | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 16 / 0 / 1 |
| [tooljet](https://github.com/ToolJet/ToolJet/tree/62ca4eb4df2335f8cfd2db4bb8237c30edc8941e) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 70 / 0 / 1 |
| [abc-user-feedback](https://github.com/line/abc-user-feedback/tree/25abd1c02b4afabe894e3e66fb0fa68fb7c28697) | 11 | yes | fastify | L | 5.9.3 fails | swc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 25 / 0 / 1 |
| [ever-traduora](https://github.com/ever-co/ever-traduora/tree/70e86b5a3b28365c56109336ab19a4b557b3ded6) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | module diagnostics | module diagnostics | 28 / 66 / 0 |
| [dyrectorio](https://github.com/dyrector-io/dyrectorio/tree/8e801e937088e75329575e0abdd97054fe1b697c) | 11 | yes | express | L | 5.9.3 ok | tsc | unsupported | NU0000, the app's own tsc passes | NU0000, the app's own tsc passes | 20 / 0 / 1 |
| [siftgate](https://github.com/seanbabalala/SiftGate/tree/aa0b312432bcf9e731b6c955adec906c17421037) | 11 | yes | express | XL | 5.9.3 | tsc | unsupported | module diagnostics | module diagnostics | 5 / 82 / 2 |
| [corvo-nfse](https://github.com/corvo-technology/corvo-nfse/tree/f2b8b1be0e40e8abc38315cb24cc2876eb734df0) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 42 / 0 / 1 |
| [wikidocs](https://github.com/Zavy86/WikiDocs/tree/0f3f8b14328c613d1b7ac2e6bc9c745660019a3f) | 11 | yes | express | S | 5.9.3 | tsc | unsupported | module diagnostics | module diagnostics | 4 / 26 / 0 |
| [libre-closet](https://github.com/Lazztech/Libre-Closet/tree/08f66dd9fe071e3b62e529d0ca4050169d31532d) | 11 | yes | fastify | M | 5.9.3 fails | swc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 23 / 0 / 1 |
| [uhq-panel-os](https://github.com/BloumeSAS/UHQ-Panel-OS/tree/0e97c621db5a511b271a429b3eef5353e018439a) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | module diagnostics | module diagnostics | 12 / 55 / 1 |
| [orderrestro](https://github.com/Raktim94/orderrestro/tree/90dfac63914dd0294bc46142336639bb5d2279c9) | 11 | yes | express | L | 5.9.3 | tsc | unsupported | module diagnostics | module diagnostics | 14 / 57 / 1 |
| [openathlete](https://github.com/openathleteorg/openathlete/tree/d0abed287eeb54464c56e9d70ddc08f2cb9dabc5) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 32 / 0 / 1 |
| [daily-hot-api](https://github.com/HelTi/daily-hot-api/tree/365b40c708b651e23f4079002e37d9447f0a63c5) | 11 | yes | express | L | 5.8.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 18 / 0 / 1 |
| [vela-server](https://github.com/VelaPayments/vela-server/tree/9b869afa6ccc12d8f20ad712dc0610e94cae6a15) | 11 | yes | express | S | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 4 / 0 / 1 |
| [drive-server-wip](https://github.com/internxt/drive-server-wip/tree/adc25e5c55afd33799fe91e9e37de628a77921e4) | 11 | yes | express | L | 5.9.3 | tsc | unsupported | module diagnostics | module diagnostics | 39 / 80 / 0 |
| [ratingo](https://github.com/eurusik/ratingo/tree/12ad46a39a2a1a9dde99b470d097cb35255e0c70) | 11 | yes | fastify | L | 5.9.3 fails | - | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 27 / 0 / 1 |
| [multiwa](https://github.com/ribato22/MultiWA/tree/06fa9146c08c81eb7ea6264b7c732abbd78b7d63) | 11 | yes | fastify | M | 5.9.3 | tsc | unsupported | bootstrap diagnostics only (main.ts and the functions it calls) | bootstrap diagnostics only (main.ts and the functions it calls) | 12 / 13 / 0 |
| [openclockwork](https://github.com/patrickschiller/openclockwork/tree/61d929564c143125fe143ad9cda76826177de097) | 11 | yes | express | M | 5.9.3 | - | unsupported | module diagnostics | module diagnostics | 4 / 27 / 2 |
| [scrape-dojo](https://github.com/Disane87/scrape-dojo/tree/cfd5e2054fc22b92ac69577669dc410233c8086c) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | module diagnostics | module diagnostics | 13 / 56 / 1 |
| [nestjs-boilerplate](https://github.com/brocoders/nestjs-boilerplate/tree/9620f159eefe38f47747d02ab162852367c5472c) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | module diagnostics | module diagnostics | 16 / 20 / 0 |
| [dx-desk](https://github.com/TLU-OpenCoreSQN/dx-desk/tree/7c2c259dcbb1859dfc530a1ad9a7f199ee0b6246) | 11 | yes | express | M | 5.9.2 | - | unsupported | module diagnostics | module diagnostics | 3 / 14 / 1 |

Attribution: 18280 diagnostics other than NU0000; 3634 name a package (3340 by the import of the symbol at the location, 294 by the message, 0 by the file), 9832 point at the application's own code and 4814 at nothing resolvable.

Unsupported packages each measured app imports at run time: median 16.5, min 3, max 130; of them `@nestjs/*`: median 2; other npm packages (not Nest integrations): median 12.5.

#### (a1) Official `@nestjs/*` packages: 15 packages

| Package | apps blocked | imported at run time | named by a diagnostic | of them upgraded | diagnostics |
| --- | --- | --- | --- | --- | --- |
| @nestjs/websockets | 13 | 13 | 1 | 7 | 2 |
| @nestjs/terminus | 11 | 11 | 5 | 2 | 45 |
| @nestjs/bullmq | 10 | 10 | 3 | 5 | 12 |
| @nestjs/axios | 9 | 9 | 4 | 5 | 11 |
| @nestjs/platform-fastify | 7 | 7 | 3 | 4 | 21 |
| @nestjs/testing | 5 | 5 | 0 | 3 | 0 |
| @nestjs/mongoose | 4 | 4 | 1 | 2 | 4 |
| @nestjs/platform-ws | 3 | 3 | 0 | 2 | 0 |
| @nestjs/graphql | 2 | 2 | 0 | 1 | 0 |
| @nestjs/microservices | 2 | 2 | 0 | 1 | 0 |
| @nestjs/platform-node | 2 | 2 | 0 | 0 | 0 |
| @nestjs/platform-socket.io | 2 | 2 | 0 | 1 | 0 |
| @nestjs/sequelize | 1 | 1 | 1 | 1 | 69 |
| @nestjs/apollo | 1 | 1 | 0 | 1 | 0 |
| @nestjs/bull | 1 | 1 | 0 | 1 | 0 |

#### (a2) Third-party Nest integrations: 23 packages

| Package | apps blocked | imported at run time | named by a diagnostic | of them upgraded | diagnostics |
| --- | --- | --- | --- | --- | --- |
| nestjs-pino | 15 | 15 | 7 | 6 | 91 |
| nestjs-cls | 6 | 6 | 3 | 2 | 6 |
| @sentry/nestjs | 5 | 5 | 0 | 3 | 0 |
| nestjs-zod | 4 | 4 | 2 | 1 | 11 |
| @nestjs-modules/mailer | 4 | 4 | 0 | 2 | 0 |
| nestjs-i18n | 3 | 3 | 1 | 2 | 4 |
| @opentelemetry/instrumentation-nestjs-core | 3 | 3 | 0 | 2 | 0 |
| @nest-lab/throttler-storage-redis | 2 | 2 | 0 | 1 | 0 |
| @willsoto/nestjs-prometheus | 2 | 2 | 0 | 2 | 0 |
| nest-commander | 2 | 2 | 0 | 0 | 0 |
| nestjs-otel | 2 | 2 | 0 | 1 | 0 |
| @nestjs-cls/transactional | 1 | 1 | 1 | 0 | 4 |
| @bull-board/nestjs | 1 | 1 | 0 | 1 | 0 |
| @graphql-yoga/nestjs | 1 | 1 | 0 | 0 | 0 |
| @immich/nestjs-standard-schema | 1 | 1 | 0 | 0 | 0 |
| @mikro-orm/nestjs | 1 | 1 | 0 | 1 | 0 |
| @nestjs-cls/transactional-adapter-drizzle-orm | 1 | 1 | 0 | 0 | 0 |
| @nestjs-modules/ioredis | 1 | 1 | 0 | 1 | 0 |
| @rekog/mcp-nest | 1 | 1 | 0 | 0 | 0 |
| @thallesp/nestjs-better-auth | 1 | 1 | 0 | 0 | 0 |
| nestjs-kysely | 1 | 1 | 0 | 0 | 0 |
| nestjs-s3 | 1 | 1 | 0 | 1 | 0 |
| nestjs-typeorm-paginate | 1 | 1 | 0 | 1 | 0 |

#### (a3) Other npm packages called from application code: 393 packages, the 40 that block the most apps

| Package | apps blocked | imported at run time | named by a diagnostic | of them upgraded | diagnostics |
| --- | --- | --- | --- | --- | --- |
| zod | 16 | 16 | 2 | 5 | 11 |
| @aws-sdk/client-s3 | 15 | 14 | 5 | 9 | 14 |
| nodemailer | 15 | 15 | 5 | 9 | 6 |
| ioredis | 14 | 14 | 1 | 7 | 2 |
| dotenv | 13 | 13 | 5 | 8 | 8 |
| bcrypt | 12 | 12 | 3 | 9 | 11 |
| uuid | 11 | 11 | 4 | 7 | 38 |
| handlebars | 9 | 9 | 4 | 6 | 20 |
| axios | 9 | 9 | 3 | 5 | 8 |
| pg | 9 | 9 | 3 | 4 | 6 |
| @aws-sdk/s3-request-presigner | 8 | 7 | 2 | 5 | 2 |
| bcryptjs | 7 | 7 | 5 | 5 | 16 |
| jose | 7 | 7 | 3 | 3 | 11 |
| js-yaml | 7 | 7 | 3 | 3 | 11 |
| bullmq | 7 | 7 | 1 | 4 | 4 |
| qrcode | 7 | 7 | 1 | 5 | 1 |
| @opentelemetry/api | 6 | 6 | 1 | 4 | 14 |
| stripe | 6 | 5 | 2 | 4 | 4 |
| google-auth-library | 6 | 6 | 2 | 3 | 3 |
| ws | 6 | 6 | 2 | 3 | 3 |
| argon2 | 6 | 6 | 2 | 4 | 2 |
| compression | 6 | 6 | 2 | 2 | 2 |
| lodash | 6 | 6 | 2 | 3 | 2 |
| @aws-sdk/lib-storage | 6 | 5 | 1 | 2 | 1 |
| @opentelemetry/resources | 6 | 6 | 0 | 4 | 0 |
| multer | 6 | 6 | 0 | 2 | 0 |
| drizzle-orm | 5 | 5 | 3 | 1 | 666 |
| undici | 5 | 5 | 2 | 3 | 14 |
| otplib | 5 | 5 | 1 | 2 | 3 |
| prom-client | 5 | 5 | 1 | 3 | 3 |
| archiver | 5 | 5 | 1 | 2 | 2 |
| @prisma/adapter-pg | 5 | 5 | 1 | 1 | 1 |
| luxon | 5 | 5 | 1 | 3 | 1 |
| @fastify/multipart | 5 | 5 | 0 | 4 | 0 |
| @opentelemetry/sdk-metrics | 5 | 5 | 0 | 3 | 0 |
| semver | 5 | 5 | 0 | 3 | 0 |
| dayjs | 4 | 4 | 2 | 2 | 28 |
| mongoose | 4 | 3 | 1 | 2 | 4 |
| ms | 4 | 4 | 2 | 1 | 3 |
| openid-client | 4 | 4 | 1 | 2 | 3 |

40 of 40 measured apps import at least one such npm package at run time; 393 different ones in total.

#### (b) Core features: 370 blockers

| Blocker | apps blocked | of them upgraded | diagnostics | apps |
| --- | --- | --- | --- | --- |
| NU0004 this call is not supported yet | 23 | 10 | 1799 | bookorbit, invoicerr, idenplane, shipkeep, goat-it-api, mdm-api, bloom-backend, kan, nest-admin, report-daily, canvhq, currencyinfo, veganify-api, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, openclockwork, scrape-dojo, nestjs-boilerplate, dx-desk |
| bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 22 | 11 | 73 | bookorbit, swetrix, invoicerr, idenplane, shipkeep, bloom-backend, nest-admin, report-daily, canvhq, currencyinfo, veganify-api, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, multiwa, openclockwork, scrape-dojo, nestjs-boilerplate, dx-desk |
| NU0004 `…` is not supported yet | 20 | 10 | 844 | bookorbit, invoicerr, idenplane, shipkeep, bloom-backend, kan, report-daily, canvhq, currencyinfo, veganify-api, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, multiwa, openclockwork, scrape-dojo, dx-desk |
| NU0004 only constant keys are supported in `…` yet | 18 | 9 | 591 | bookorbit, idenplane, shipkeep, mdm-api, bloom-backend, kan, report-daily, canvhq, currencyinfo, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, openclockwork, scrape-dojo, dx-desk |
| NU0004 regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `…` yet | 18 | 8 | 275 | bookorbit, idenplane, shipkeep, mdm-api, bloom-backend, kan, report-daily, canvhq, currencyinfo, veganify-api, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, openclockwork, scrape-dojo |
| NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) | 17 | 8 | 932 | bookorbit, idenplane, shipkeep, bloom-backend, kan, nest-admin, report-daily, canvhq, veganify-api, ever-traduora, siftgate, uhq-panel-os, orderrestro, drive-server-wip, openclockwork, scrape-dojo, dx-desk |
| NU0004 this promise must be awaited or returned here | 17 | 9 | 200 | bookorbit, idenplane, shipkeep, bloom-backend, kan, report-daily, currencyinfo, veganify-api, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, openclockwork, scrape-dojo, dx-desk |
| NU0004 `…` is an injected provider: only its methods can be called (`…`) | 15 | 8 | 644 | bookorbit, idenplane, shipkeep, bloom-backend, report-daily, canvhq, currencyinfo, ever-traduora, siftgate, uhq-panel-os, orderrestro, drive-server-wip, openclockwork, scrape-dojo, dx-desk |
| NU0004 this expression is not supported yet | 15 | 7 | 177 | bookorbit, idenplane, shipkeep, goat-it-api, report-daily, canvhq, currencyinfo, pwa-rss-reader, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, openclockwork |
| NU0004 `…` is not a parameter or a local of this method | 14 | 7 | 769 | bookorbit, invoicerr, idenplane, shipkeep, goat-it-api, mdm-api, currencyinfo, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, scrape-dojo |
| NU0004 `…` holds a caught error: it can be thrown again (`…`), tested with `…`, read with `…`, `…`, `…`, `…` `…` `…` and `…` (and `…`, `…` where it is an HttpException), and printed by `…` and `…`; other uses (other properties, passing it to a function or storing it) are not supported yet | 14 | 6 | 143 | bookorbit, invoicerr, idenplane, mdm-api, bloom-backend, report-daily, canvhq, pwa-rss-reader, ever-traduora, siftgate, wikidocs, uhq-panel-os, openclockwork, scrape-dojo |
| NU0004 the `…` operator is not supported yet | 14 | 6 | 118 | bookorbit, idenplane, shipkeep, bloom-backend, kan, report-daily, canvhq, currencyinfo, siftgate, wikidocs, uhq-panel-os, orderrestro, openclockwork, scrape-dojo |
| NU0004 `…` takes one arrow function here | 13 | 7 | 97 | bookorbit, idenplane, mdm-api, bloom-backend, kan, report-daily, ever-traduora, siftgate, uhq-panel-os, orderrestro, openclockwork, scrape-dojo, nestjs-boilerplate |
| NU0004 `…` can only be used for reading and writing its properties (`…`) here | 12 | 6 | 336 | bookorbit, idenplane, shipkeep, bloom-backend, kan, canvhq, ever-traduora, siftgate, uhq-panel-os, drive-server-wip, scrape-dojo, dx-desk |
| NU0004 `…` is async: its promise must be awaited or returned here | 12 | 6 | 95 | bookorbit, idenplane, shipkeep, bloom-backend, kan, report-daily, ever-traduora, siftgate, uhq-panel-os, drive-server-wip, openclockwork, scrape-dojo |
| NU0004 `…` is not an HttpException of @nestjs/common | 11 | 6 | 301 | bookorbit, idenplane, shipkeep, mdm-api, report-daily, ever-traduora, siftgate, uhq-panel-os, orderrestro, drive-server-wip, openclockwork |
| NU0004 `…` is supported only as `…` or `…` here, a read of one variable | 11 | 9 | 61 | invoicerr, idenplane, ever-traduora, siftgate, wikidocs, orderrestro, drive-server-wip, multiwa, scrape-dojo, nestjs-boilerplate, dx-desk |
| custom decorators of the application | 10 | 3 | 895 | bookorbit, idenplane, shipkeep, bloom-backend, kan, report-daily, currencyinfo, ever-traduora, orderrestro, drive-server-wip |
| NU0004 `…` is not supported: write `…` instead | 10 | 6 | 124 | bookorbit, idenplane, shipkeep, kan, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, openclockwork |
| NU0004 only `…`, `…` and `…` of a caught error are supported yet | 10 | 5 | 124 | bookorbit, idenplane, shipkeep, report-daily, canvhq, ever-traduora, siftgate, orderrestro, openclockwork, nestjs-boilerplate |
| NU0004 async callbacks are not supported yet | 10 | 5 | 76 | bookorbit, idenplane, bloom-backend, kan, report-daily, siftgate, uhq-panel-os, orderrestro, drive-server-wip, scrape-dojo |
| NU0004 `…` is supported only as `…` yet | 10 | 5 | 44 | bookorbit, idenplane, shipkeep, report-daily, veganify-api, ever-traduora, siftgate, uhq-panel-os, drive-server-wip, scrape-dojo |
| NU0004 `…` is not supported: its result depends on ICU locale data (collation, CLDR), which nest-ultrafast does not reproduce | 10 | 6 | 36 | bookorbit, idenplane, shipkeep, bloom-backend, siftgate, wikidocs, uhq-panel-os, orderrestro, openclockwork, scrape-dojo |
| NU0007 methods of `…` are not supported yet: it is created with `…` in translated code | 9 | 5 | 734 | bookorbit, idenplane, shipkeep, mdm-api, siftgate, uhq-panel-os, orderrestro, drive-server-wip, scrape-dojo |
| NU0007 constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here | 9 | 5 | 109 | bookorbit, idenplane, shipkeep, currencyinfo, siftgate, uhq-panel-os, orderrestro, drive-server-wip, scrape-dojo |
| NU0004 `…` of a caught error is not supported: it can be thrown again (`…`), tested with `…`, read with `…`, `…`, `…`, `…` `…` `…` and `…` (and `…`, `…` where it is an HttpException), and printed by `…` and `…`; other uses (other properties, passing it to a function or storing it) are not supported yet | 9 | 5 | 96 | bookorbit, idenplane, shipkeep, bloom-backend, ever-traduora, siftgate, orderrestro, drive-server-wip, dx-desk |
| NU0002 only a single string literal path is supported yet | 9 | 4 | 70 | bookorbit, shipkeep, mdm-api, canvhq, veganify-api, ever-traduora, uhq-panel-os, drive-server-wip, nestjs-boilerplate |
| NU0007 extending `…` of a package is not supported yet | 9 | 4 | 19 | bookorbit, idenplane, shipkeep, mdm-api, bloom-backend, ever-traduora, siftgate, orderrestro, scrape-dojo |
| NU0004 `…` can only be used for calling its methods as a statement (`…`) here | 8 | 5 | 109 | idenplane, mdm-api, veganify-api, siftgate, uhq-panel-os, orderrestro, openclockwork, scrape-dojo |
| NU0004 computed and private property names are not supported yet | 8 | 4 | 50 | bookorbit, idenplane, bloom-backend, report-daily, ever-traduora, siftgate, orderrestro, drive-server-wip |
| NU0004 iterating a value of type `…` is not supported yet: only arrays, strings, `…`s, `…`s and their iterators are | 8 | 4 | 46 | bookorbit, idenplane, shipkeep, report-daily, siftgate, wikidocs, uhq-panel-os, openclockwork |
| NU0004 `…` is not supported: it takes a regular expression, and nest-ultrafast has no engine with V8's `…` semantics yet | 8 | 4 | 31 | bookorbit, idenplane, bloom-backend, report-daily, siftgate, wikidocs, uhq-panel-os, scrape-dojo |
| NU0004 the call `…` at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet | 8 | 3 | 23 | swetrix, invoicerr, idenplane, goat-it-api, currencyinfo, siftgate, scrape-dojo, nestjs-boilerplate |
| NU0004 `…` is a module-level `…`: only module-level `…`s are supported yet | 8 | 4 | 17 | bookorbit, invoicerr, idenplane, bloom-backend, ever-traduora, siftgate, uhq-panel-os, orderrestro |
| NU0007 module classes with members other than static methods are not supported yet | 8 | 4 | 15 | bookorbit, shipkeep, kan, veganify-api, ever-traduora, uhq-panel-os, orderrestro, scrape-dojo |
| NU0004 `…` is not a field of `…` | 7 | 3 | 150 | bookorbit, shipkeep, report-daily, currencyinfo, ever-traduora, siftgate, drive-server-wip |
| NU0004 spread arguments are not supported yet | 7 | 2 | 81 | bookorbit, invoicerr, idenplane, shipkeep, report-daily, siftgate, orderrestro |
| NU0004 a replacement function of `…` is not supported yet | 7 | 3 | 20 | bookorbit, idenplane, report-daily, currencyinfo, siftgate, wikidocs, uhq-panel-os |
| NU0003 `…` is inherited from a JavaScript prototype; reading it is not supported | 7 | 5 | 16 | idenplane, canvhq, siftgate, uhq-panel-os, orderrestro, drive-server-wip, dx-desk |
| NU0004 `…` is supported for classes of this application only | 7 | 3 | 13 | bookorbit, shipkeep, kan, report-daily, ever-traduora, siftgate, scrape-dojo |
| NU0004 optional calls (`…`) are not supported yet | 6 | 1 | 59 | bookorbit, idenplane, shipkeep, nest-admin, canvhq, siftgate |
| NU0005 `…` is not an @Injectable() class | 6 | 3 | 21 | bookorbit, bloom-backend, report-daily, uhq-panel-os, drive-server-wip, openclockwork |
| NU0004 `…` is a function of this module: it can only be called here (`…`) | 6 | 2 | 13 | bookorbit, invoicerr, idenplane, shipkeep, siftgate, orderrestro |
| `Logger` (@nestjs/common): `…` is supported for classes of this application only | 6 | 2 | 12 | bookorbit, invoicerr, idenplane, shipkeep, uhq-panel-os, scrape-dojo |
| NU0004 `…` can only be used for calling its methods (`…`): it is the instance `…` gives the factory here | 6 | 2 | 12 | bookorbit, shipkeep, report-daily, canvhq, ever-traduora, drive-server-wip |
| `Injectable` (@nestjs/common): `…` is created with `…`: class decorators on it are not supported yet | 6 | 4 | 11 | bookorbit, shipkeep, siftgate, uhq-panel-os, drive-server-wip, scrape-dojo |
| NU0004 `…` statements are not supported yet | 6 | 2 | 11 | bookorbit, idenplane, kan, canvhq, orderrestro, drive-server-wip |
| NU0005 spread elements in `…` are not supported yet | 6 | 2 | 10 | bookorbit, swetrix, kan, pwa-rss-reader, ever-traduora, drive-server-wip |
| NU0004 the `…` statement at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet | 6 | 2 | 9 | swetrix, invoicerr, bloom-backend, currencyinfo, siftgate, multiwa |
| bootstrap: global enhancers with constructor arguments | 6 | 2 | 7 | idenplane, shipkeep, bloom-backend, canvhq, ever-traduora, dx-desk |
| `APP_FILTER` (@nestjs/core): `…` providers are not supported yet | 6 | 4 | 6 | kan, pwa-rss-reader, siftgate, orderrestro, drive-server-wip, scrape-dojo |
| bootstrap: `app.get()` of a provider (ConfigService, Logger) | 6 | 2 | 6 | idenplane, shipkeep, mdm-api, kan, wikidocs, uhq-panel-os |
| NU0001 this metadata decorator is not supported yet: it must return `…` | 5 | 3 | 373 | bookorbit, shipkeep, ever-traduora, orderrestro, drive-server-wip |
| NU0010 `…` is code of the package zod: calling it is not supported | 5 | 1 | 59 | bookorbit, kan, report-daily, currencyinfo, orderrestro |
| typeorm: this call is not supported yet | 5 | 3 | 45 | mdm-api, bloom-backend, ever-traduora, siftgate, scrape-dojo |
| NU0004 method parameters must be plain ASCII names (no rest parameters) here | 5 | 1 | 25 | bookorbit, idenplane, mdm-api, report-daily, siftgate |
| NU0004 `…` reads `…` while its file loads: whether @nestjs/config has loaded the env files by then depends on the order Node loads the files in, which is not reproduced yet | 5 | 0 | 23 | swetrix, idenplane, shipkeep, mdm-api, bloom-backend |
| class-transformer: `…` cannot validate `…` yet: it has `…` | 5 | 2 | 11 | idenplane, bloom-backend, pwa-rss-reader, ever-traduora, drive-server-wip |
| bootstrap: own signal and shutdown handling | 5 | 3 | 10 | nest-admin, report-daily, ever-traduora, siftgate, uhq-panel-os |
| NU0004 generator methods are not supported | 5 | 3 | 10 | bookorbit, shipkeep, ever-traduora, siftgate, drive-server-wip |
| NU0004 `…` can only be used for calling its methods (`…`): it is an injected provider here | 5 | 4 | 8 | bookorbit, siftgate, drive-server-wip, openclockwork, scrape-dojo |
| NU0004 only variables, `…` and `…` can be assigned | 5 | 1 | 8 | bookorbit, idenplane, mdm-api, bloom-backend, ever-traduora |
| NU0007 only a class of this application can be extended here: a mixin or another expression cannot | 5 | 1 | 8 | bookorbit, idenplane, shipkeep, kan, siftgate |
| NU0004 `…` is supported on strings, numbers and booleans only yet; this receiver may be an object | 5 | 3 | 6 | idenplane, veganify-api, siftgate, drive-server-wip, scrape-dojo |
| bootstrap: another HTTP adapter (Fastify, a custom adapter) | 5 | 1 | 5 | bookorbit, idenplane, nest-admin, lemuria, siftgate |
| class-validator: `…` cannot validate `…` yet: it has `…` | 4 | 2 | 179 | idenplane, bloom-backend, ever-traduora, drive-server-wip |
| NU0004 optional chaining on the injected provider `…` is not supported yet | 4 | 2 | 99 | bookorbit, idenplane, siftgate, scrape-dojo |
| `forwardRef` (@nestjs/common): `…` are not supported yet | 4 | 2 | 60 | bookorbit, idenplane, drive-server-wip, scrape-dojo |
| NU0004 printing an object or an error with Nest's logger is not supported yet: `…` prints an object with `…` (a plain object after the message as structured params) and an error with its stack | 4 | 1 | 60 | shipkeep, bloom-backend, report-daily, drive-server-wip |
| NU0003 `…` cannot validate `…` yet: it has class inheritance | 4 | 2 | 43 | idenplane, pwa-rss-reader, ever-traduora, drive-server-wip |
| NU0004 `…` is inherited from a JavaScript prototype; reading it is not supported | 4 | 3 | 21 | bookorbit, siftgate, uhq-panel-os, drive-server-wip |
| @nestjs/config: this call is not supported yet | 4 | 1 | 14 | shipkeep, report-daily, currencyinfo, drive-server-wip |
| `UseFilters` (@nestjs/common): `…` is not supported yet | 4 | 2 | 10 | idenplane, currencyinfo, siftgate, drive-server-wip |
| class-validator: this call is not supported yet | 4 | 3 | 9 | idenplane, drive-server-wip, openclockwork, nestjs-boilerplate |
| NU0004 assigning a variable of the enclosing method inside a callback is not supported yet | 4 | 2 | 9 | bookorbit, idenplane, siftgate, uhq-panel-os |
| NU0004 spread elements and holes in arrays are not supported yet | 4 | 1 | 9 | bookorbit, idenplane, shipkeep, siftgate |
| `Subject` (rxjs): `…` is supported for classes of this application only | 4 | 2 | 8 | bookorbit, canvhq, siftgate, scrape-dojo |
| NU0004 the `…` loop at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet | 4 | 0 | 6 | bookorbit, swetrix, idenplane, shipkeep |
| NU0004 these statements are not supported yet | 4 | 2 | 6 | idenplane, canvhq, siftgate, orderrestro |
| `All` (@nestjs/common): `…` is not supported yet | 4 | 1 | 5 | bookorbit, kan, canvhq, dx-desk |
| NU0010 a Prisma query must be awaited where it is used (`…`...`…`) or returned by an async function: Prisma runs it only when its promise is awaited | 4 | 2 | 5 | idenplane, canvhq, uhq-panel-os, orderrestro |
| `Logger` (@nestjs/common): this call is not supported yet | 4 | 2 | 4 | invoicerr, canvhq, drive-server-wip, scrape-dojo |
| bootstrap: `app.useStaticAssets()` | 4 | 3 | 4 | idenplane, ever-traduora, wikidocs, orderrestro |
| NU0004 the right side of `…` must be a class of this application, `…`, `…`, `…`, `…`, `…` (or another standard error class), an HttpException class of @nestjs/common or an error class of jsonwebtoken here | 4 | 1 | 4 | idenplane, shipkeep, mdm-api, siftgate |
| NU0010 `…` is code of the package drizzle-orm: calling it is not supported | 3 | 0 | 1557 | bookorbit, kan, report-daily |
| NU0010 the column option `…` is not supported yet (entity `…`) | 3 | 2 | 54 | bloom-backend, ever-traduora, scrape-dojo |
| NU0010 `…` of `…` (typeorm) is not supported yet | 3 | 2 | 34 | bloom-backend, ever-traduora, scrape-dojo |
| NU0004 `…` can only be used as `…`, `…` or `…` | 3 | 0 | 28 | bookorbit, idenplane, shipkeep |
| NU0003 `…` cannot validate `…` yet: it has `…` | 3 | 2 | 21 | bloom-backend, ever-traduora, drive-server-wip |
| NU0004 `…` is not supported: it needs the Unicode normalization data of Node's ICU, which nest-ultrafast does not have yet | 3 | 1 | 20 | bookorbit, shipkeep, ever-traduora |
| NU0010 `…` is not supported in an application on Fastify: its guard is reproduced on Express's request and response | 3 | 1 | 18 | bookorbit, goat-it-api, multiwa |
| `ConflictException` (@nestjs/common): `…` is supported for classes of this application only | 3 | 0 | 13 | bookorbit, idenplane, canvhq |
| NU0004 rest parameters are not supported yet | 3 | 1 | 11 | bookorbit, idenplane, siftgate |
| `ModuleRef` (@nestjs/core): injecting `…` from a package is not supported yet | 3 | 1 | 10 | bookorbit, idenplane, ever-traduora |
| class-transformer: this call is not supported yet | 3 | 3 | 10 | wikidocs, drive-server-wip, nestjs-boilerplate |
| NU0010 the array form `…` is not supported yet: nest-ultrafast supports `…` | 3 | 2 | 10 | idenplane, uhq-panel-os, orderrestro |
| NU0004 the options of `…` (`…`) are not supported yet | 3 | 0 | 9 | bookorbit, idenplane, bloom-backend |
| NU0010 a column `…` must be a literal or a function here (entity `…`) | 3 | 2 | 9 | bloom-backend, ever-traduora, scrape-dojo |
| `firstValueFrom` (rxjs): this call is not supported yet | 3 | 2 | 8 | bookorbit, ever-traduora, drive-server-wip |
| NU0004 `…` is assigned in this method: a function stored for later may only use variables that are never reassigned | 3 | 1 | 7 | bookorbit, canvhq, uhq-panel-os |
| NU0005 `…` entries must be classes declared in this application | 3 | 2 | 7 | bloom-backend, drive-server-wip, nestjs-boilerplate |
| NU0007 default values of constructor parameters are not supported yet | 3 | 0 | 7 | bookorbit, idenplane, shipkeep |
| NU0010 `…` is not supported yet: a function multer calls back for each file | 3 | 2 | 7 | bloom-backend, orderrestro, drive-server-wip |
| NU0010 `…`: `…` runs code when the class is defined: nest-ultrafast accepts literals, object and array literals, classes, enums, module-level `…`s and functions (which it does not call) here | 3 | 2 | 7 | mdm-api, drive-server-wip, nestjs-boilerplate |
| NU0002 wildcards, optional parts and parameters inside a segment are not supported yet | 3 | 1 | 6 | bookorbit, veganify-api, ever-traduora |
| NU0004 an Observable is supported only as the value `…` returns: `…`, optionally with `…` | 3 | 1 | 6 | bookorbit, canvhq, siftgate |
| @nestjs/config: `…` of @nestjs/config at the top level of a file is not supported yet | 3 | 0 | 5 | swetrix, goat-it-api, bloom-backend |
| NU0004 `…` can only be used for `…`, `…` and `…` here | 3 | 2 | 5 | shipkeep, wikidocs, drive-server-wip |
| NU0004 `…` can only be used for calling it here | 3 | 1 | 5 | bookorbit, idenplane, uhq-panel-os |
| @nestjs/swagger: `…` of @nestjs/swagger is not supported on Fastify yet: its pages are reproduced as Express serves them | 3 | 1 | 4 | bookorbit, goat-it-api, multiwa |
| NU0004 `…` and `…` can only be passed to a `…` method or read for `…` here | 3 | 1 | 4 | idenplane, canvhq, drive-server-wip |
| NU0004 `…` can only be used for nothing yet: a constructor parameter that holds a value can be read as a parameter property (`…`, then `…`) here | 3 | 1 | 4 | bookorbit, report-daily, siftgate |
| NU0004 a middleware that a call returns (`…`) is not supported yet: nest-ultrafast reads a middleware function where it is written, and the call's code would run once at startup with its own variables | 3 | 1 | 4 | invoicerr, idenplane, drive-server-wip |
| NU0010 `…` is code of the package nodemailer: calling it is not supported | 3 | 2 | 4 | bookorbit, uhq-panel-os, orderrestro |
| `HttpAdapterHost` (@nestjs/core): injecting `…` from a package is not supported yet | 3 | 1 | 3 | bookorbit, shipkeep, siftgate |
| bootstrap: `app.enableVersioning()` | 3 | 1 | 3 | swetrix, idenplane, nestjs-boilerplate |
| bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance) | 3 | 2 | 3 | idenplane, multiwa, scrape-dojo |
| NU0004 `…` must be set to a string literal here | 3 | 3 | 3 | siftgate, orderrestro, openclockwork |
| NU0004 assigning to `…` is not supported: it is read only here | 3 | 3 | 3 | wikidocs, uhq-panel-os, orderrestro |
| NU0005 `…` takes an arrow function or a function expression here | 3 | 1 | 3 | idenplane, kan, ever-traduora |
| NU0010 the compiler plugin of @nestjs/swagger cannot be reproduced here: tsconfig `…`, which `…` rewrites in the emitted JavaScript (its tsconfig-paths hook), are not supported with `…` yet | 3 | 1 | 3 | invoicerr, nest-admin, uhq-panel-os |
| NU0010 the generated Prisma client is from Prisma 6.19.3 (engine c2990dca591cba766e3b7ef5d9e8a84796e47ab7); nest-ultrafast supports exactly Prisma 7.10.1 (engine d1b3f37): generate it with `…` 7.10.1 | 2 | 2 | 771 | orderrestro, openclockwork |
| `Res` (@nestjs/common): `…` is not supported on Fastify yet: what a handler does with Fastify's reply is not reproduced | 2 | 0 | 89 | bookorbit, report-daily |
| NU0004 `…` is not supported yet: Node calls this decorator when `…` is defined, which calls `…`, and the binary does not run the code of the application'…'s decorators and of those made with `…`, `…`, `…` or `…` | 2 | 1 | 53 | nest-admin, scrape-dojo |
| NU0007 methods of `…` are not supported yet: `…` is created with `…` in translated code | 2 | 1 | 47 | currencyinfo, siftgate |
| NU0007 `…` fields are not supported yet | 2 | 0 | 46 | bookorbit, currencyinfo |
| NU0010 a Prisma query must be awaited where it is called (`…`) or returned by an async function: Prisma runs it only when its promise is awaited | 2 | 0 | 42 | idenplane, canvhq |
| `DefaultValuePipe` (@nestjs/common): `…` is not supported yet | 2 | 1 | 31 | bookorbit, siftgate |
| NU0003 constructor arguments of a pipe are not supported yet | 2 | 1 | 31 | bookorbit, orderrestro |
| typeorm: `…` is not supported yet (entity `…`) | 2 | 1 | 30 | bloom-backend, ever-traduora |
| NU0010 `…` is code of the package ioredis: calling it is not supported | 2 | 0 | 21 | idenplane, report-daily |
| `forwardRef` (@nestjs/common): this token is not supported yet | 2 | 2 | 18 | wikidocs, drive-server-wip |
| @prisma/client: `…` is not a parameter or a local of this method | 2 | 1 | 17 | idenplane, openclockwork |
| NU0010 `…` is code of the package fastify: calling it is not supported | 2 | 0 | 15 | bookorbit, goat-it-api |
| NU0003 a pipe must be a class of this application or one of Nest's pipes | 2 | 1 | 13 | bookorbit, orderrestro |
| jsonwebtoken: this call is not supported yet | 2 | 2 | 9 | siftgate, drive-server-wip |
| NU0010 `…` is code of the package handlebars: calling it is not supported | 2 | 1 | 9 | idenplane, ever-traduora |
| @prisma/client: `…` is supported for classes of this application only | 2 | 2 | 8 | uhq-panel-os, orderrestro |
| NU0004 `…` is supported only as the stack of a `…` line (`…`): it holds V8's stack frames, which a binary has none of | 2 | 1 | 8 | idenplane, drive-server-wip |
| NU0004 BigInt values cannot be serialized by Nest | 2 | 0 | 8 | bookorbit, shipkeep |
| NU0004 the cookie name must be a valid string literal here | 2 | 1 | 7 | idenplane, orderrestro |
| NU0010 `…` is not supported in an application on Fastify: its guards are reproduced on Express's request and response | 2 | 1 | 7 | bookorbit, multiwa |
| `ModuleRef` (@nestjs/core): this call is not supported yet | 2 | 1 | 6 | bookorbit, ever-traduora |
| NU0004 the assignment to `…` at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet | 2 | 0 | 6 | invoicerr, shipkeep |
| NU0010 `…` is code of the package @smithy/core: calling it is not supported | 2 | 2 | 6 | uhq-panel-os, orderrestro |
| NU0010 `…` is not supported: nest-ultrafast keeps uploaded files in memory (multer's memory storage); storage engines are application code multer calls back | 2 | 2 | 6 | orderrestro, drive-server-wip |
| @nestjs/config: `…` is not a parameter or a local of this method | 2 | 0 | 5 | idenplane, mdm-api |
| `Header` (@nestjs/common): `…` takes two string literals here: a name and a value | 2 | 1 | 5 | idenplane, dx-desk |
| `ParseEnumPipe` (@nestjs/common): `…` is not supported yet | 2 | 1 | 5 | bookorbit, drive-server-wip |
| NU0004 `…` is a variable of the enclosing function: the callback of `…` cannot assign it yet (the value it returns can carry it out) | 2 | 1 | 5 | idenplane, openclockwork |
| NU0004 `…` takes an array here | 2 | 0 | 4 | bookorbit, bloom-backend |
| NU0004 only `…`, shorthand and spread properties are supported in object literals yet | 2 | 1 | 4 | idenplane, orderrestro |
| NU0004 the methods of `…` can only be called as a statement here (`…`) | 2 | 0 | 4 | swetrix, idenplane |
| NU0005 this token is not supported yet | 2 | 2 | 4 | drive-server-wip, nestjs-boilerplate |
| NU0010 `…` is not an option of `…` that nest-ultrafast supports | 2 | 1 | 4 | bloom-backend, drive-server-wip |
| typeorm: `…` of typeorm at the top level of a file is not supported yet | 2 | 1 | 4 | bloom-backend, ever-traduora |
| @prisma/client: `…` of @prisma/client at the top level of a file is not supported yet | 2 | 1 | 3 | shipkeep, orderrestro |
| dependency injection that Nest rejects at startup | 2 | 1 | 3 | bloom-backend, uhq-panel-os |
| NU0003 `…` cannot validate `…` yet: it has field initializers | 2 | 1 | 3 | pwa-rss-reader, drive-server-wip |
| NU0004 `…` is not supported here | 2 | 1 | 3 | idenplane, siftgate |
| NU0004 a callback takes at most three parameters here | 2 | 1 | 3 | bookorbit, siftgate |
| NU0004 setting `…` is not supported: it changes how the body is framed | 2 | 1 | 3 | canvhq, wikidocs |
| NU0010 `…` is not supported in an application on Fastify: its strategies run on Express's request and response | 2 | 1 | 3 | bookorbit, multiwa |
| @nestjs/config: `…` entries must be classes declared in this application | 2 | 1 | 2 | veganify-api, drive-server-wip |
| `DiscoveryModule` (@nestjs/core): `…` entries must be classes declared in this application | 2 | 0 | 2 | report-daily, canvhq |
| `Optional` (@nestjs/common): constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here | 2 | 2 | 2 | siftgate, scrape-dojo |
| `UnauthorizedException` (@nestjs/common): `…` is supported for classes of this application only | 2 | 1 | 2 | idenplane, orderrestro |
| NU0004 an `…` handler returns an Observable of `…`, `…`, `…`, `…` or `…` here | 2 | 1 | 2 | canvhq, scrape-dojo |
| NU0004 generator functions are not supported | 2 | 0 | 2 | bookorbit, invoicerr |
| NU0004 the status of `…` must be a number between 200 and 599 or an `…` member | 2 | 2 | 2 | siftgate, uhq-panel-os |
| NU0010 `…` is code of the package zod: `…` of `…` would call it at startup, which is not supported | 2 | 0 | 2 | bookorbit, canvhq |
| NU0010 `…` is not supported yet: it is a function the guard calls with the `…`; override `…` in a class that extends `…` | 2 | 0 | 2 | bookorbit, canvhq |
| NU0010 `…` must be one of `…`'s extractors of passport-jwt here (an application function is not supported yet) | 2 | 1 | 2 | bookorbit, orderrestro |
| NU0010 `…`: `…` is not a literal | 2 | 2 | 2 | uhq-panel-os, drive-server-wip |
| typeorm: `…` is supported for classes of this application only | 2 | 1 | 2 | bloom-backend, ever-traduora |
| NU0010 `…` is code of the package sequelize: calling it is not supported | 1 | 1 | 327 | drive-server-wip |
| NU0010 `…` is a value of the package @bookorbit/types: reading it is not supported | 1 | 0 | 245 | bookorbit |
| NU0010 the generated Prisma client is from Prisma 5.22.0 (engine 605197351a3c8bdd595af2d2a9bc3025bca48ea2); nest-ultrafast supports exactly Prisma 7.10.1 (engine d1b3f37): generate it with `…` 7.10.1 | 1 | 1 | 187 | uhq-panel-os |
| NU0010 `…` is code of the package @bookorbit/types: calling it is not supported | 1 | 0 | 145 | bookorbit |
| NU0004 `…` is not supported yet: Node calls this decorator when `…` is defined, which assigns `…`, and the binary does not run the code of the application'…'s decorators and of those made with `…`, `…`, `…` or `…` | 1 | 0 | 81 | kan |
| NU0010 `…` is code of the package @shipkeep/domain: calling it is not supported | 1 | 0 | 78 | shipkeep |
| NU0010 the options of `…` must be an object literal here (entity `…`) | 1 | 1 | 52 | ever-traduora |
| @nestjs/config: injecting `…` of @nestjs/config is not supported yet | 1 | 0 | 41 | bookorbit |
| NU0004 tagged templates are not supported yet | 1 | 0 | 28 | shipkeep |
| NU0004 only `…` and `…` declarations are supported | 1 | 0 | 24 | bookorbit |
| NU0010 entity classes that extend another class are not supported yet (entity `…`) | 1 | 0 | 21 | bloom-backend |
| NU0004 `…` is read by a decorator or module metadata before it is initialized: Node evaluates them where the class is defined, where a `…` declared below the class throws a `…` and one of a file still loading (a circular import) is `…` | 1 | 0 | 20 | bookorbit |
| NU0010 `…` is code of the package @nodedr-restaurant/types: calling it is not supported | 1 | 1 | 18 | orderrestro |
| typeorm: `…` is not supported yet on a class created with `…` | 1 | 1 | 17 | ever-traduora |
| NU0003 the data of `…` must be a string literal here | 1 | 0 | 15 | idenplane |
| NU0001 `…` is not supported yet | 1 | 1 | 13 | orderrestro |
| NU0010 `…` is a class of the package @shipkeep/domain, not of this application: `…` is supported for classes of this application only | 1 | 0 | 12 | shipkeep |
| NU0010 `…` is code of the package @fastify/multipart: calling it is not supported | 1 | 0 | 12 | bookorbit |
| @nestjs/typeorm: constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here | 1 | 1 | 11 | siftgate |
| NU0001 `…` takes `…` here (the options of class-transformer and `…` are not supported yet) | 1 | 1 | 11 | nestjs-boilerplate |
| NU0007 decorated methods of a base class (route handlers, package listeners) are not supported yet | 1 | 0 | 10 | bookorbit |
| NU0010 the options of `…`: `…` is not a literal | 1 | 1 | 10 | ever-traduora |
| NU0010 `…` is code of the package stripe: calling it is not supported | 1 | 1 | 9 | ever-traduora |
| `Subscription` (rxjs): this call is not supported yet | 1 | 1 | 8 | siftgate |
| @prisma/client: tagged templates are not supported yet | 1 | 1 | 7 | uhq-panel-os |
| class-transformer: `…` is not supported yet on a class created with `…` | 1 | 0 | 7 | bookorbit |
| typeorm: give the column `…` a `…`: TypeORM cannot guess it from `…` (`…`) (entity `…`) | 1 | 0 | 7 | bloom-backend |
| NU0010 `…` is code of the package puppeteer: calling it is not supported | 1 | 1 | 6 | scrape-dojo |
| NU0004 `…` is supported on a `…` only here; this receiver may be another value | 1 | 0 | 5 | bookorbit |
| NU0010 `…` is code of the package nestjs-pino: calling it is not supported | 1 | 0 | 5 | idenplane |
| NU0010 `…` is not an option of the options `…` returns that nest-ultrafast supports | 1 | 1 | 5 | scrape-dojo |
| NU0010 `…` of `…` reads `…` where the class is defined: whether @nestjs/config has loaded the env files by then depends on the order Node loads the files in, which is not reproduced yet; read the variable in a job made at run time (`…` with `…`) | 1 | 0 | 5 | bloom-backend |
| NU0010 `…`: `…` iterates a value that is not known to be an array when this decorator runs: nest-ultrafast spreads array literal `…`s here | 1 | 1 | 5 | multiwa |
| typeorm: the column type `…` is not supported yet (entity `…`) | 1 | 0 | 5 | bloom-backend |
| `Sse` (@nestjs/common): `…` is not supported on Fastify yet | 1 | 0 | 4 | bookorbit |
| NU0003 handler parameters without a decorator are not supported | 1 | 0 | 4 | idenplane |
| NU0010 `…` entries are migration classes of the application or `…` (node:path), whose files export migration classes only: a path TypeORM would read relative to the working directory is not supported | 1 | 1 | 4 | scrape-dojo |
| NU0010 `…` is code of the package @fastify/cookie: calling it is not supported | 1 | 0 | 4 | bookorbit |
| NU0010 `…` is code of the package firebase-admin: calling it is not supported | 1 | 0 | 4 | bloom-backend |
| NU0010 `…` is code of the package mysql2: calling it is not supported | 1 | 0 | 4 | bookorbit |
| NU0010 `…` is not supported yet: TypeORM would print every query | 1 | 1 | 4 | scrape-dojo |
| NU0010 `…` is not supported: TypeORM would create and alter tables from the entities (its schema builder is not reproduced) | 1 | 1 | 4 | scrape-dojo |
| NU0010 `…` must be an array literal of entity classes here | 1 | 1 | 4 | scrape-dojo |
| NU0010 the column option `…` must be a literal here (entity `…`) | 1 | 0 | 4 | bloom-backend |
| @nestjs/jwt: `…` of @nestjs/jwt at the top level of a file is not supported yet | 1 | 1 | 3 | multiwa |
| @nestjs/throttler: `…` is not supported: nest-ultrafast'…'s in-memory one, which only `…` uses here | 1 | 1 | 3 | ever-traduora |
| `BadRequestException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 0 | 3 | idenplane |
| `HttpException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 1 | 3 | openclockwork |
| `json` (express): this call is not supported yet | 1 | 0 | 3 | idenplane |
| `merge` (rxjs): an Observable is supported only as the value `…` returns: `…`, optionally with `…` | 1 | 0 | 3 | bookorbit |
| `NotFoundException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 0 | 3 | bookorbit |
| class-validator: `…` cannot validate `…` yet: it has `…` without one number literal | 1 | 0 | 3 | idenplane |
| NU0004 `…` is a `…` of @nestjs/common: only its lines can be written here (`…`) | 1 | 0 | 3 | bookorbit |
| NU0004 `…` is not supported: V8 computes it with its own port of fdlibm, which nest-ultrafast has not ported (the platform's math library can differ in the last bit) | 1 | 0 | 3 | idenplane |
| NU0004 the factory of `…` must be an arrow function or a function expression here | 1 | 1 | 3 | drive-server-wip |
| NU0005 `…` must be an array literal here | 1 | 0 | 3 | bookorbit |
| NU0010 `…` is a class of the package @e-invoice-eu/core, not of this application: `…` is supported for classes of this application only | 1 | 0 | 3 | e-invoice-eu |
| NU0010 `…` is a value of the package @shipkeep/domain: reading it is not supported | 1 | 0 | 3 | shipkeep |
| NU0010 `…` is code of the package @dashlane/pqc-kem-kyber512-node: calling it is not supported | 1 | 1 | 3 | drive-server-wip |
| NU0010 `…` is code of the package @e-invoice-eu/core: calling it is not supported | 1 | 0 | 3 | e-invoice-eu |
| NU0010 `…` is code of the package @multiwa/engine-runtime: calling it is not supported | 1 | 1 | 3 | multiwa |
| NU0010 `…` is code of the package chokidar: calling it is not supported | 1 | 0 | 3 | bookorbit |
| NU0010 `…` is code of the package liquidjs: calling it is not supported | 1 | 0 | 3 | report-daily |
| NU0010 `…` is code of the package pino: calling it is not supported | 1 | 0 | 3 | kan |
| NU0010 `…` is code of the package sharp: calling it is not supported | 1 | 0 | 3 | bookorbit |
| NU0010 `…` is code of the package undici: calling it is not supported | 1 | 1 | 3 | siftgate |
| NU0010 `…` is not supported: nest-ultrafast reproduces TypeORM's `…` driver only | 1 | 1 | 3 | scrape-dojo |
| NU0010 `…` of express-rate-limit's middleware is not supported: express-rate-limit keeps per-client counters and writes its `…` headers, which nest-ultrafast does not reproduce yet | 1 | 1 | 3 | scrape-dojo |
| NU0010 `…`COALESCE(${bookMetada...()` is code of the package drizzle-orm: calling it is not supported | 1 | 0 | 3 | bookorbit |
| @nestjs/config: `…` of @nestjs/config is not supported yet | 1 | 1 | 2 | drive-server-wip |
| @nestjs/throttler: this call is not supported yet | 1 | 1 | 2 | ever-traduora |
| `NestLogger` (@nestjs/common): `…` of `…` is not supported yet | 1 | 0 | 2 | mdm-api |
| `ParseArrayPipe` (@nestjs/common): `…` is not supported yet | 1 | 0 | 2 | mdm-api |
| `randomStringGenerator` (@nestjs/common): this call is not supported yet | 1 | 1 | 2 | nestjs-boilerplate |
| `urlencoded` (express): this call is not supported yet | 1 | 0 | 2 | idenplane |
| NU0001 `…` options (scopes) are not supported yet | 1 | 1 | 2 | scrape-dojo |
| NU0002 `…` is inherited from a JavaScript prototype; it is not supported as a parameter name | 1 | 1 | 2 | drive-server-wip |
| NU0004 `…` can only be called | 1 | 1 | 2 | ever-traduora |
| NU0004 `…` reads `…` before it is initialized: Node runs a module's top-level code in import order, top to bottom | 1 | 0 | 2 | kan |
| NU0004 `…` takes 2 arguments here | 1 | 1 | 2 | uhq-panel-os |
| NU0004 async factories of `…` are not supported yet | 1 | 1 | 2 | drive-server-wip |
| NU0004 the header name of `…` must be a string literal here | 1 | 0 | 2 | idenplane |
| NU0010 `…` is a value of the package @e-invoice-eu/core: reading it is not supported | 1 | 0 | 2 | e-invoice-eu |
| NU0010 `…` is a value of the package siftgate: reading it is not supported | 1 | 1 | 2 | siftgate |
| NU0010 `…` is code of the package @redis/client: calling it is not supported | 1 | 1 | 2 | drive-server-wip |
| NU0010 `…` is code of the package @shipkeep/config-schema: calling it is not supported | 1 | 0 | 2 | shipkeep |
| NU0010 `…` is code of the package bullmq: calling it is not supported | 1 | 0 | 2 | report-daily |
| NU0010 `…` is code of the package firebase/compat: calling it is not supported | 1 | 0 | 2 | bloom-backend |
| NU0010 `…` is code of the package pg-boss: calling it is not supported | 1 | 0 | 2 | shipkeep |
| NU0010 `…` is code of the package prom-client: calling it is not supported | 1 | 0 | 2 | idenplane |
| NU0010 `…` is code of the package sequelize-typescript: calling it is not supported | 1 | 1 | 2 | drive-server-wip |
| NU0010 `…` is code of the package undici-types: calling it is not supported | 1 | 0 | 2 | report-daily |
| NU0010 `…` takes a string event name here (symbols and arrays are not supported yet) | 1 | 1 | 2 | drive-server-wip |
| NU0010 `…`: `…`.env.${process.env.NODE_ENV}`…` is not a literal | 1 | 1 | 2 | drive-server-wip |
| NU0010 the relation option `…` is not supported yet (entity `…`) | 1 | 0 | 2 | bloom-backend |
| @nestjs/cache-manager: `…` of @nestjs/cache-manager is not supported yet | 1 | 1 | 1 | drive-server-wip |
| @nestjs/config: constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here | 1 | 0 | 1 | currencyinfo |
| @nestjs/passport: `…` of @nestjs/passport at the top level of a file is not supported yet | 1 | 1 | 1 | ever-traduora |
| @nestjs/schedule: `…` of @nestjs/schedule at the top level of a file is not supported yet | 1 | 0 | 1 | swetrix |
| @nestjs/serve-static: `…` of @nestjs/serve-static is not supported yet | 1 | 0 | 1 | canvhq |
| @nestjs/typeorm: `…` of @nestjs/typeorm at the top level of a file is not supported yet | 1 | 1 | 1 | nestjs-boilerplate |
| @prisma/client: `…`: `…` could be `…` or `…` when this decorator runs: nest-ultrafast reads properties of enums, classes, namespace imports and object literal `…`s here | 1 | 0 | 1 | idenplane |
| `Catch` (@nestjs/common): `…` is not supported yet | 1 | 1 | 1 | siftgate |
| `Delete` (@nestjs/common): a handler may have only one route decorator | 1 | 0 | 1 | veganify-api |
| `DiscoveryService` (@nestjs/core): injecting `…` from a package is not supported yet | 1 | 0 | 1 | report-daily |
| `DiscoveryService` (@nestjs/core): this call is not supported yet | 1 | 0 | 1 | report-daily |
| `ExecutionContext` (@nestjs/common): `…` is not supported here: the `…` that `…` passes `…` is not passed on yet | 1 | 0 | 1 | bookorbit |
| `ForbiddenException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 0 | 1 | bookorbit |
| `from` (rxjs): an Observable is supported only as the value `…` returns: `…`, optionally with `…` | 1 | 0 | 1 | bookorbit |
| `Head` (@nestjs/common): `…` is not supported yet | 1 | 1 | 1 | wikidocs |
| `HttpAdapterHost` (@nestjs/core): `…` is not a field of `…` | 1 | 0 | 1 | bookorbit |
| `HttpAdapterHost` (@nestjs/core): optional calls (`…`) are not supported yet | 1 | 1 | 1 | siftgate |
| `INestApplication` (@nestjs/common): constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here | 1 | 0 | 1 | mdm-api |
| `interval` (rxjs): an Observable is supported here only as the value the `…` handler returns | 1 | 1 | 1 | siftgate |
| `mergeMap` (rxjs): only the RxJS operators `…` and `…` are supported yet | 1 | 1 | 1 | nestjs-boilerplate |
| `Module` (@nestjs/common): `…` is not supported yet: Node computes and applies this decorator of a package when `…` is defined, which calls `…`, and the binary does not run that code then: of a package's decorators it computes only the arguments it translates, when the application starts | 1 | 1 | 1 | uhq-panel-os |
| `ModuleRef` (@nestjs/core): `…` is not a field of `…` | 1 | 0 | 1 | idenplane |
| `NestLogger` (@nestjs/common): `…` is supported for classes of this application only | 1 | 0 | 1 | mdm-api |
| `Observable` (rxjs): an Observable is supported only as the value `…` returns: `…`, optionally with `…` | 1 | 1 | 1 | scrape-dojo |
| `Options` (@nestjs/common): `…` is not supported yet | 1 | 0 | 1 | veganify-api |
| `PATH_METADATA` (@nestjs/common): `…` is not a parameter or a local of this method | 1 | 0 | 1 | idenplane |
| `Reflector` (@nestjs/core): default values of constructor parameters are not supported yet | 1 | 0 | 1 | bookorbit |
| `Reflector` (@nestjs/core): this call is not supported yet | 1 | 0 | 1 | bookorbit |
| `ServiceUnavailableException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 0 | 1 | bookorbit |
| `UnprocessableEntityException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 1 | 1 | nestjs-boilerplate |
| bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger) | 1 | 0 | 1 | currencyinfo |
| bootstrap: CORS with options | 1 | 1 | 1 | multiwa |
| bootstrap: global prefix from a variable | 1 | 1 | 1 | nestjs-boilerplate |
| class-transformer: `…` is code of the package class-transformer: `…` of `…` would call it at startup, which is not supported | 1 | 0 | 1 | pwa-rss-reader |
| class-transformer: `…` is created with `…`: class decorators on it are not supported yet | 1 | 0 | 1 | bloom-backend |
| NU0003 `…` takes a header name as a string literal | 1 | 0 | 1 | idenplane |
| NU0004 `…` comes from a destructuring module-level declaration, which is not supported yet | 1 | 0 | 1 | bloom-backend |
| NU0004 `…` is not a function nest-ultrafast reads as middleware here: Express middleware of the application is supported as a function written in `…` (`…`) or declared at the top level of a file (`…`, `…`); `…`, `…` and the body parsers of express are supported too | 1 | 0 | 1 | canvhq |
| NU0004 `…` is not supported yet: Node computes it when its file loads, which calls `…` of the application (through `…`), and the binary computes only the module-level values that translated code reads, which `…` is not | 1 | 1 | 1 | siftgate |
| NU0004 `…` is not supported yet: Node computes it when its file loads, which calls `…` of the application, and the binary computes only the module-level values that translated code reads, which `…` is not | 1 | 0 | 1 | bloom-backend |
| NU0004 `…` is not supported: another class of this application is named `…` too | 1 | 0 | 1 | bookorbit |
| NU0004 `…` is read by a function made while its own declaration is computed: the function copies the variables it reads when it is made, and `…` has no value yet then (V8 reads it when the function runs); store it where the function reads it when it runs, such as a field (`…`) | 1 | 0 | 1 | bookorbit |
| NU0004 `…` is supported on arrays only here; this receiver may be another value | 1 | 0 | 1 | idenplane |
| NU0004 `…` is supported only against `…` or `…` (`…`) yet: other operands convert with JavaScript's abstract equality; write `…` | 1 | 1 | 1 | drive-server-wip |
| NU0004 `…` reads `…` (through a function it calls) before it is initialized: Node runs a module's top-level code in import order, top to bottom | 1 | 0 | 1 | bloom-backend |
| NU0004 `…` sends the response, which `…` leaves to Nest: return the value instead | 1 | 1 | 1 | orderrestro |
| NU0004 `…` takes a string literal here | 1 | 0 | 1 | idenplane |
| NU0004 a `…` argument typed `…` or `…` is not supported: it may hold an error or an object, which Nest's `…` prints with its stack or with `…`, and nest-ultrafast does not reproduce those | 1 | 0 | 1 | pwa-rss-reader |
| NU0004 cookie options must be an object literal here | 1 | 0 | 1 | canvhq |
| NU0004 only `…` and `…` can be read here | 1 | 0 | 1 | idenplane |
| NU0004 static accessors are not supported yet | 1 | 1 | 1 | drive-server-wip |
| NU0004 the constructor of a class that extends another one must start with `…` here | 1 | 0 | 1 | currencyinfo |
| NU0004 the cookie option `…` must be a literal here | 1 | 0 | 1 | idenplane |
| NU0004 the static block of `…` is not supported yet: Node runs it when the class is defined, and the binary does not run static blocks yet | 1 | 1 | 1 | uhq-panel-os |
| NU0005 `…` providers are supported with one `…` or `…` yet | 1 | 1 | 1 | scrape-dojo |
| NU0005 dynamic modules are not supported yet | 1 | 0 | 1 | idenplane |
| NU0005 parameters of a dynamic module's method must be plain names (no defaults, rest or destructuring) here | 1 | 0 | 1 | bookorbit |
| NU0007 fields need a plain ASCII identifier name here | 1 | 0 | 1 | shipkeep |
| NU0010 `…` (node-pg pool options) is not supported | 1 | 0 | 1 | bloom-backend |
| NU0010 `…` is a value of the package @shipkeep/proto-ts: reading it is not supported | 1 | 0 | 1 | shipkeep |
| NU0010 `…` is code of the package @clickhouse/client: calling it is not supported | 1 | 0 | 1 | swetrix |
| NU0010 `…` is code of the package @opentelemetry/api: calling it is not supported | 1 | 1 | 1 | siftgate |
| NU0010 `…` is code of the package @rekog/mcp-nest: calling it is not supported | 1 | 0 | 1 | kan |
| NU0010 `…` is code of the package better-auth: calling it is not supported | 1 | 0 | 1 | kan |
| NU0010 `…` is code of the package eventemitter3: calling it is not supported | 1 | 0 | 1 | report-daily |
| NU0010 `…` is code of the package fast-xml-parser: calling it is not supported | 1 | 0 | 1 | bookorbit |
| NU0010 `…` is code of the package google-auth-library: calling it is not supported | 1 | 0 | 1 | bloom-backend |
| NU0010 `…` is code of the package nanoid: calling it is not supported | 1 | 0 | 1 | kan |
| NU0010 `…` is code of the package node-device-detector: calling it is not supported | 1 | 1 | 1 | drive-server-wip |
| NU0010 `…` is code of the package openid-client: calling it is not supported | 1 | 1 | 1 | scrape-dojo |
| NU0010 `…` is code of the package rss-parser: calling it is not supported | 1 | 0 | 1 | pwa-rss-reader |
| NU0010 `…` is code of the package siftgate: calling it is not supported | 1 | 1 | 1 | siftgate |
| NU0010 `…` is not supported in an application on Fastify: its static files are reproduced as Express serves them | 1 | 0 | 1 | goat-it-api |
| NU0010 `…` is not supported: nest-ultrafast creates the data source itself | 1 | 1 | 1 | ever-traduora |
| NU0010 `…` must be an array literal of configuration factories here | 1 | 0 | 1 | mdm-api |
| NU0010 `…` of @nestjs/platform-express at the top level of a file is not supported yet | 1 | 1 | 1 | orderrestro |
| NU0010 `…` of `…` (luxon) is not supported yet | 1 | 0 | 1 | bloom-backend |
| NU0010 `…` of a PrismaClient is not supported yet | 1 | 0 | 1 | idenplane |
| NU0010 `…` reads `…` where the module is defined: whether @nestjs/config has loaded the env files by then depends on the order Node loads the files in, which is not reproduced yet; read it in `…` | 1 | 0 | 1 | bookorbit |
| NU0010 `…` takes an array literal of entity classes here | 1 | 1 | 1 | scrape-dojo |
| NU0010 `…` takes tag names (strings) here: for an object, @nestjs/swagger reads `…` and warns about `…` and `…` when the class is defined | 1 | 0 | 1 | idenplane |
| NU0010 `…` with several strategies is not supported yet | 1 | 1 | 1 | drive-server-wip |
| NU0010 `…`: `…` is `…` when this decorator runs: its file is still loading (a circular import) | 1 | 1 | 1 | wikidocs |
| NU0010 `…`: `…` is not a value of the module scope: nest-ultrafast accepts literals, object and array literals, classes, enums, module-level `…`s and functions (which it does not call) here | 1 | 1 | 1 | nestjs-boilerplate |
| NU0010 `…`(extract(epoch from ${expr}) * 1000000)::bigi...()` is code of the package drizzle-orm: calling it is not supported | 1 | 0 | 1 | bookorbit |
| NU0010 `…`${mimeType}; charset=utf-8`…` is code of the package fastify: calling it is not supported | 1 | 0 | 1 | bookorbit |
| NU0010 `…`count(*) filter (where ${clause})`…` is code of the package drizzle-orm: calling it is not supported | 1 | 0 | 1 | bookorbit |
| NU0010 a `…` that is no instance of a class of the application that extends it is not supported yet | 1 | 1 | 1 | uhq-panel-os |
| NU0010 an entity without a primary column (TypeORM refuses it) (entity `…`) | 1 | 1 | 1 | ever-traduora |
| NU0010 the compiler plugin `…` is not supported: with the tsc builder it rewrites the JavaScript that `…` emits, which the build does not reproduce | 1 | 1 | 1 | wikidocs |
| NU0010 the options of `…`: a function is not supported here | 1 | 0 | 1 | idenplane |
| NU0010 the package `…` is not installed where Express loads view engines from, and nest-ultrafast renders views only as that package does | 1 | 0 | 1 | idenplane |
| NU0010 the strategy name of `…`: `…` is not a literal | 1 | 1 | 1 | drive-server-wip |
| NU0010 the strategy name: `…` is not a literal | 1 | 0 | 1 | mdm-api |
| NU0010 TLS (`…`) is not supported: nest-ultrafast connects to Postgres without TLS | 1 | 0 | 1 | bloom-backend |
| typeorm: `…` is created with `…`: class decorators on it are not supported yet | 1 | 1 | 1 | ever-traduora |
| typeorm: `…` is not a parameter or a local of this method | 1 | 1 | 1 | siftgate |
| typeorm: `…` on the one-to-many relation `…` (entity `…`) | 1 | 1 | 1 | ever-traduora |
| typeorm: constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here | 1 | 1 | 1 | siftgate |
| typeorm: this promise must be awaited or returned here | 1 | 1 | 1 | ever-traduora |

#### (c) Version, TypeScript and install: 15 blockers

| Blocker | apps blocked | of them upgraded | diagnostics | apps |
| --- | --- | --- | --- | --- |
| TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump | 9 | 9 | 127 | hoppscotch, tooljet, abc-user-feedback, corvo-nfse, libre-closet, openathlete, daily-hot-api, vela-server, ratingo |
| @nestjs/config: installed version outside the tested range | 3 | 0 | 31 | shipkeep, report-daily, currencyinfo |
| @prisma/client: installed version outside the tested range | 3 | 3 | 7 | uhq-panel-os, orderrestro, openclockwork |
| TypeScript errors that the app's own TypeScript reports too (setup incomplete here, or the app is built without a type check) | 2 | 0 | 203 | immich, twenty |
| @nestjs/core: installed version outside the tested range | 2 | 0 | 2 | nest-admin, lemuria |
| class-validator (as @nestjs/common loads it): installed version outside the tested range | 2 | 2 | 2 | scrape-dojo, dx-desk |
| pg (as typeorm loads it): installed version outside the tested range | 1 | 1 | 78 | siftgate |
| pg (as @nestjs/typeorm loads it): installed version outside the tested range | 1 | 1 | 65 | siftgate |
| @nestjs/typeorm: installed version outside the tested range | 1 | 0 | 30 | mdm-api |
| typeorm: installed version outside the tested range | 1 | 0 | 2 | mdm-api |
| @nestjs/swagger: installed version outside the tested range | 1 | 0 | 1 | shipkeep |
| rxjs (as @nestjs/core loads it): installed version outside the tested range | 1 | 1 | 1 | openclockwork |
| TypeScript errors only under nest-ultrafast's TypeScript 6 (the app's own TypeScript passes) | 1 | 1 | 1 | dyrectorio |
| install failed: dependencies linked to repositories next to the author's checkout | 1 | 0 | 0 | competition-factory-server |
| install failed: npm | 1 | 1 | 0 | ghostfolio |

#### If we fixed blockers in that order: every known blocker

Before any fix: 0 apps at 0 known blockers, 0 at most 1, 0 at most 3 (of 40 measured).

| fixed (in order of apps blocked) | last one added | apps at 0 | at most 1 | at most 3 |
| --- | --- | --- | --- | --- |
| 1 | NU0004 this call is not supported yet | 0 | 0 | 0 |
| 2 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 0 | 0 | 0 |
| 3 | NU0004 `…` is not supported yet | 0 | 0 | 0 |
| 4 | NU0004 only constant keys are supported in `…` yet | 0 | 0 | 0 |
| 5 | NU0004 regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `…` yet | 0 | 0 | 0 |
| 6 | NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) | 0 | 0 | 0 |
| 7 | NU0004 this promise must be awaited or returned here | 0 | 0 | 0 |
| 8 | zod | 0 | 0 | 0 |
| 9 | NU0004 `…` is an injected provider: only its methods can be called (`…`) | 0 | 0 | 0 |
| 10 | NU0004 this expression is not supported yet | 0 | 0 | 0 |
| 11 | nestjs-pino | 0 | 0 | 0 |
| 12 | @aws-sdk/client-s3 | 0 | 0 | 0 |
| 13 | nodemailer | 0 | 0 | 0 |
| 14 | NU0004 `…` is not a parameter or a local of this method | 0 | 0 | 0 |
| 15 | NU0004 `…` holds a caught error: it can be thrown again (`…`), tested with `…`, read with `…`, `…`, `…`, `…` `…` `…` and `…` (and `…`, `…` where it is an HttpException), and printed by `…` and `…`; other uses (other properties, passing it to a function or storing it) are not supported yet | 0 | 0 | 0 |
| 20 | @nestjs/websockets | 0 | 0 | 0 |
| 30 | NU0004 only `…`, `…` and `…` of a caught error are supported yet | 0 | 0 | 0 |
| 50 | NU0004 `…` is a module-level `…`: only module-level `…`s are supported yet | 0 | 0 | 0 |
| 75 | `APP_FILTER` (@nestjs/core): `…` providers are not supported yet | 0 | 0 | 0 |
| 100 | NU0004 `…` is supported on strings, numbers and booleans only yet; this receiver may be an object | 0 | 0 | 1 |
| 150 | NU0003 `…` cannot validate `…` yet: it has `…` | 0 | 0 | 2 |
| 200 | @opentelemetry/instrumentation-nestjs-core | 0 | 1 | 4 |
| 300 | graphql | 1 | 3 | 7 |
| 400 | @sendgrid/mail | 1 | 5 | 10 |
| 816 | yup | 40 | 40 | 40 |

#### The same, if application code could call any npm package (the (a3) packages gone)

Before any fix: 0 apps at 0 known blockers, 1 at most 1, 2 at most 3 (of 40 measured).

| fixed (in order of apps blocked) | last one added | apps at 0 | at most 1 | at most 3 |
| --- | --- | --- | --- | --- |
| 1 | NU0004 this call is not supported yet | 0 | 1 | 2 |
| 2 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 0 | 1 | 2 |
| 3 | NU0004 `…` is not supported yet | 0 | 1 | 2 |
| 4 | NU0004 only constant keys are supported in `…` yet | 0 | 1 | 2 |
| 5 | NU0004 regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `…` yet | 0 | 1 | 2 |
| 6 | NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) | 0 | 1 | 2 |
| 7 | NU0004 this promise must be awaited or returned here | 0 | 1 | 2 |
| 8 | NU0004 `…` is an injected provider: only its methods can be called (`…`) | 0 | 1 | 2 |
| 9 | NU0004 this expression is not supported yet | 0 | 1 | 2 |
| 10 | nestjs-pino | 0 | 1 | 2 |
| 11 | NU0004 `…` is not a parameter or a local of this method | 0 | 1 | 2 |
| 12 | NU0004 `…` holds a caught error: it can be thrown again (`…`), tested with `…`, read with `…`, `…`, `…`, `…` `…` `…` and `…` (and `…`, `…` where it is an HttpException), and printed by `…` and `…`; other uses (other properties, passing it to a function or storing it) are not supported yet | 0 | 1 | 2 |
| 13 | NU0004 the `…` operator is not supported yet | 0 | 1 | 2 |
| 14 | NU0004 `…` takes one arrow function here | 0 | 1 | 2 |
| 15 | @nestjs/websockets | 0 | 1 | 2 |
| 20 | @nestjs/terminus | 0 | 1 | 2 |
| 30 | NU0007 constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here | 1 | 1 | 7 |
| 50 | NU0004 `…` is a function of this module: it can only be called here (`…`) | 1 | 1 | 9 |
| 75 | @sentry/nestjs | 2 | 4 | 12 |
| 100 | NU0010 `…` of `…` (typeorm) is not supported yet | 3 | 5 | 12 |
| 150 | NU0010 `…` is code of the package ioredis: calling it is not supported | 4 | 5 | 19 |
| 200 | @nestjs/platform-node | 7 | 11 | 24 |
| 300 | NU0010 `…` is code of the package sequelize-typescript: calling it is not supported | 8 | 17 | 29 |
| 400 | NU0010 the strategy name: `…` is not a literal | 25 | 35 | 40 |
| 423 | nestjs-typeorm-paginate | 40 | 40 | 40 |

#### The closest apps

| App | known blockers | which |
| --- | --- | --- |
| vela-server | 5 | TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump; @simplewebauthn/server; @stellar/stellar-sdk; compression; joi |
| e-invoice-eu | 6 | valibot; NU0010 `…` is code of the package @e-invoice-eu/core: calling it is not supported; NU0010 `…` is a class of the package @e-invoice-eu/core, not of this application: `…` is supported for classes of this application only; js-yaml; ajv; NU0010 `…` is a value of the package @e-invoice-eu/core: reading it is not supported |
| lemuria | 11 | @nestjs/core: installed version outside the tested range; bootstrap: another HTTP adapter (Fastify, a custom adapter); @nestjs/axios; @nestjs/platform-node; @nestjs/platform-ws; @nestjs/terminus; @nestjs/websockets; better-sqlite3; drizzle-orm; nestjs-pino; ws |
| pwa-rss-reader | 13 | compression; class-transformer: `…` is code of the package class-transformer: `…` of `…` would call it at startup, which is not supported; NU0005 spread elements in `…` are not supported yet; rss-parser; NU0010 `…` is code of the package rss-parser: calling it is not supported; NU0004 this expression is not supported yet; NU0004 a `…` argument typed `…` or `…` is not supported: it may hold an error or an object, which Nest's `…` prints with its stack or with `…`, and nest-ultrafast does not reproduce those; NU0004 `…` holds a caught error: it can be thrown again (`…`), tested with `…`, read with `…`, `…`, `…`, `…` `…` `…` and `…` (and `…`, `…` where it is an HttpException), and printed by `…` and `…`; other uses (other properties, passing it to a function or storing it) are not supported yet; `APP_FILTER` (@nestjs/core): `…` providers are not supported yet; NU0003 `…` cannot validate `…` yet: it has field initializers; class-transformer: `…` cannot validate `…` yet: it has `…`; NU0003 `…` cannot validate `…` yet: it has class inheritance; sanitize-html |
| hoppscotch | 17 | TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump; @nestjs-modules/mailer; @nestjs/apollo; @nestjs/graphql; @nestjs/terminus; @prisma/adapter-pg; argon2; bcrypt; cookie; fp-ts; graphql; graphql-query-complexity; graphql-subscriptions; io-ts; morgan; pg; posthog-node |
| goat-it-api | 18 | @nestjs/swagger: `…` of @nestjs/swagger is not supported on Fastify yet: its pages are reproduced as Express serves them; NU0010 `…` is not supported in an application on Fastify: its guard is reproduced on Express's request and response; NU0010 `…` is not supported in an application on Fastify: its static files are reproduced as Express serves them; NU0004 `…` is not a parameter or a local of this method; NU0004 this call is not supported yet; NU0004 this expression is not supported yet; @nestjs/platform-fastify; NU0010 `…` is code of the package fastify: calling it is not supported; @nestjs/config: `…` of @nestjs/config at the top level of a file is not supported yet; NU0004 the call `…` at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet; @nestjs/mongoose; @nestjs/terminus; @sentry/nestjs; mongoose; nestjs-pino; nestjs-zod; radashi; zod |
| dx-desk | 18 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); NU0004 `…` of a caught error is not supported: it can be thrown again (`…`), tested with `…`, read with `…`, `…`, `…`, `…` `…` `…` and `…` (and `…`, `…` where it is an HttpException), and printed by `…` and `…`; other uses (other properties, passing it to a function or storing it) are not supported yet; bootstrap: global enhancers with constructor arguments; class-validator (as @nestjs/common loads it): installed version outside the tested range; NU0004 this call is not supported yet; jose; NU0004 `…` is not supported yet; NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`); NU0004 `…` can only be used for reading and writing its properties (`…`) here; `Header` (@nestjs/common): `…` takes two string literals here: a name and a value; `All` (@nestjs/common): `…` is not supported yet; NU0004 only constant keys are supported in `…` yet; NU0004 `…` is an injected provider: only its methods can be called (`…`); NU0003 `…` is inherited from a JavaScript prototype; reading it is not supported; pg; NU0004 this promise must be awaited or returned here; NU0004 `…` is supported only as `…` or `…` here, a read of one variable; pdfkit |
| daily-hot-api | 19 | TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump; @nestjs-modules/ioredis; @nestjs/axios; @nestjs/mongoose; ajv; ajv-formats; axios; cheerio; dayjs; dotenv; iconv-lite; ioredis; md5; mongodb-connection-string-url; mongoose; openai; rss; rss-parser; zod |

#### The Nest 11 → 12 bump

22 upgraded apps, 311 version rewrites in 29 files; packages without a Nest 12 release (kept at their version): none.

| | upgraded apps | Nest 12 apps |
| --- | --- | --- |
| installed | 21 / 22 | 19 / 20 |
| needed an install fallback | 8 | 2 |
| of them npm `--legacy-peer-deps` | 6 | 0 |
| of them the engines.node check off | 4 | 1 |
| a direct dependency's peer range excludes the installed Nest or TypeScript | 9 | 7 |
| own TypeScript fails (after the bump for upgraded apps) | 9 | 2 |

| Peer range that excludes the installed version | apps |
| --- | --- |
| nestjs-pino → @nestjs/common ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 6: tooljet, abc-user-feedback, dyrectorio, corvo-nfse, libre-closet, drive-server-wip |
| nestjs-zod → @nestjs/common ^10.0.0 \|\| ^11.0.0 | 4: goat-it-api, kan, canvhq, openathlete |
| nestjs-zod → @nestjs/swagger ^7.4.2 \|\| ^8.0.0 \|\| ^11.0.0 | 4: goat-it-api, kan, canvhq, openathlete |
| @nest-lab/throttler-storage-redis → @nestjs/common ^7.0.0 \|\| ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 3: invoicerr, ever-traduora, drive-server-wip |
| @nest-lab/throttler-storage-redis → @nestjs/core ^7.0.0 \|\| ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 3: invoicerr, ever-traduora, drive-server-wip |
| @sentry/nestjs → @nestjs/common ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 3: tooljet, corvo-nfse, multiwa |
| @sentry/nestjs → @nestjs/core ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 3: tooljet, corvo-nfse, multiwa |
| @nestjs/schematics → typescript >=6.0.0 | 2: twenty, invoicerr |
| @bull-board/nestjs → @nestjs/bull-shared ^10.0.0 \|\| ^11.0.0 | 1: tooljet |
| @bull-board/nestjs → @nestjs/common ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 1: tooljet |
| @bull-board/nestjs → @nestjs/core ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 1: tooljet |
| @mikro-orm/nestjs → @nestjs/common ^10.0.0 \|\| ^11.0.5 | 1: libre-closet |
| @mikro-orm/nestjs → @nestjs/core ^10.0.0 \|\| ^11.0.5 | 1: libre-closet |
| @nestjs/swagger → typescript ^5.5.0 \|\| ^6.0.0 | 1: veganify-api |
| @tooljet/plugins → typescript ^4.9.5 | 1: tooljet |
| @willsoto/nestjs-prometheus → @nestjs/common ^7.0.0 \|\| ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 1: dyrectorio |
| nest-winston → @nestjs/common ^5.0.0 \|\| ^6.6.0 \|\| ^7.0.0 \|\| ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 1: tooljet |
| nestjs-otel → @nestjs/common >= 11 < 12 | 1: tooljet |
| nestjs-otel → @nestjs/core >= 11 < 12 | 1: tooljet |
| nestjs-typeorm-paginate → @nestjs/common ^6.1.1 \|\| ^5.6.2 \|\| ^7.0.0 \|\| ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 1: abc-user-feedback |
| nestjs-zod → @nestjs/core ^10.0.0 \|\| ^11.0.0 | 1: openathlete |
| openapi-typescript → typescript ^5.x | 1: shipkeep |
| prettier-tslint → typescript ^2.5.3 \|\| ^3.0.0 | 1: ever-traduora |

<!-- analysis:end -->
