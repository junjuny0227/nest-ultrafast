# Real-app corpus

The sample corpus (`corpus/apps.toml`, the 39 nestjs/nest samples) measures nest-ultrafast
against small apps written to show one feature each. This corpus measures it against
**real NestJS applications from GitHub**: products and services people run, pinned by
commit. Its purpose is data for ordering the next work: which packages and core features
block the most real apps, and whether supporting Nest 11 is worth a milestone.

Nothing here is committed from those repositories. `apps.toml` holds the repository URL,
the commit SHA, the license and what the app uses; `run.mjs` fetches each app into
`corpus/.cache/real/<name>` (gitignored) and writes what it measured to `results.json`.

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
node corpus/real/run.mjs                 # every app (7.5 min with checkouts and installs cached;
                                         # about an hour from scratch, network-bound)
node corpus/real/run.mjs --app kan       # one app (repeat --app for more); other results are kept
node corpus/real/run.mjs --no-build      # check only
node corpus/real/analyze.mjs             # the blocker tables below, from results.json
node corpus/real/analyze.mjs --write     # ... written into this README
node --test corpus/real/test.mjs         # the harness's own tests and negative controls
```

Prerequisites: `git`, `npm`, Node.js with `corepack` (pnpm and yarn come through it), `bun`
for the one bun app, the Rust toolchain, `npm install` at the repository root, network
access (GitHub and the npm registry) and disk: the checkouts with their `node_modules`
take about 47 GB for the 42 apps. Delete `corpus/.cache/real` to start over; delete one
app's directory to refetch it. This corpus is not part of per-push CI (42 external repositories, network-bound
installs, about an hour). CI runs only `node --test corpus/real/test.mjs` (the harness's
tests and negative controls, no network) in the `tests, rustfmt, clippy` job; there is no
scheduled workflow for the corpus itself, because a GitHub runner has about 14 GB of free
disk and the checkouts with their dependencies need about 47.

## What `run.mjs` does

For each app:

1. **Fetch** `repo@commit` into `corpus/.cache/real/<name>`: `git init`, a depth-1 fetch of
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
   `prepare` commands of `apps.toml` (none is needed today). The packages the app's
   source imports at run time are recorded too (`imports`, see "Attributing" below).
5. **Check**, twice where it matters (see the next section), with
   `nest-ultrafast check --json --app <app_dir>` and the debug CLI built at the start.
   `--json` prints every diagnostic with its location and the stage that reported it
   (frontend, wiring or lowering). Each diagnostic is attributed to a package by
   `attribute.mjs`.
6. **Build** where a pass is supported: `nest-ultrafast build --app <app_dir>` (engine
   mode), then `--native`.

Statuses per pass: `install_error` (fetch or install failed), `unsupported` (located
diagnostics), `builds`, `build_error` (a check that crashed or timed out, or a failed build
after a passing check: a nest-ultrafast bug).

## Two passes: as-is and ts6-config

The frontend type-checks the app with **its own TypeScript 6.0.3**, not the app's. TypeScript
6 rejects or changes several things a tsconfig written for TypeScript 5 relies on, and a
NU0000 (TypeScript) error stops the frontend before anything else is looked at. So each app
is checked in two passes:

- **as-is**: the app as it is (Nest 11 apps with the dependency bump only). This is the
  honest drop-in number.
- **ts6-config** (only where as-is stopped at NU0000): the tsconfig the frontend reads
  (`tsconfig.build.json`, else `tsconfig.json`) gets the TypeScript 5 defaults the app relies
  on and the migrations TypeScript 6 asks for, then the check runs again (up to five rounds
  while TypeScript names another option). The changes, per app in `results.json`
  (`ts6Config.changes`, with the reason for each):
  - `strict: false` when the tsconfig chain leaves `strict` unset (TS 5 default false, TS 6
    default true);
  - `esModuleInterop: false` when unset (TS 5 default false; TS 6 always interops, so
    `import * as x from 'cjs'` is no longer callable);
  - `types`: the `node_modules/@types` packages TS 5 included automatically, when unset
    (TS 6 includes none);
  - `rootDir`: the common source directory TS5011 names;
  - `ignoreDeprecations: "6.0"` for TS5101/TS5107 deprecations (`baseUrl`,
    `moduleResolution: node`, ...);
  - `types += node` / `jest` for TS2591/TS2580 / TS2582 when `types` is set but lacks them;
  - `noUncheckedSideEffectImports: false` for TS2882.

  Source files stay untouched, and the tsconfig is put back afterwards. Where as-is stopped
  at NU0000, the app's own TypeScript also runs on the same tsconfig (`tsc --noEmit`), to
  tell "the app does not type-check" from "it type-checks with its TypeScript but not with
  nest-ultrafast's".

The package and feature rankings below use pass ts6-config (as-is where it did not run);
the drop-in headline is pass as-is.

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

**No real app builds yet: 0 of 42, in either pass.** 41 apps were measured (one could not
be installed from its repository, see above); every one stops at `check` with located
diagnostics, all from the frontend: no app got as far as the wiring check (NU0009) or the
lowering (NU0011). So none was built in engine or native mode, and none was compared with
real Nest (the three apps that start without services, e-invoice-eu, lemuria and wikidocs,
do not build either).

What the numbers below mean, and how far to trust them:

- **Known blockers are a lower bound.** The frontend stops early in two places: a NU0000
  (TypeScript) error stops it before anything else (15 apps still stop there in pass
  ts6-config), and a `main.ts` whose bootstrap it cannot read (no listen port, no
  `bootstrap()` call it recognizes) stops it before the modules (10 apps as-is). Fixing
  one of those reveals what was behind it. To count packages anyway, the harness also scans
  each app's source for the packages it imports at run time (type-only imports do not
  count); those are blockers whatever the frontend reported, because nest-ultrafast runs
  application code in its own runtime and reproduces a package only once it supports it.
- **Packages dominate, by far.** Every measured app imports packages nest-ultrafast does not
  reproduce: a median of 22 per app (5 of them `@nestjs/*`, 16 other npm packages), 454
  different ones in total (21 `@nestjs/*`, 23 third-party Nest integrations, 410 other npm
  packages: ORMs, auth, AWS, Redis, validation, utilities). `@nestjs/swagger` alone is in 32
  of the 41 apps, `@nestjs/schedule` in 24, `@nestjs/jwt` in 22.
- **One package at a time does not get an app to build.** Fixing every known blocker in
  the order of apps blocked, no app reaches zero before the 76th fix (the "every known
  blocker" table; one app does by the 100th). If application code could call any npm package (a
  JavaScript interop in the runtime instead of one reproduction per package), the same
  ordering gets 1 app to zero known blockers after 11 fixes, 3 after 14 and 6 after 20
  (7, 8 and 12 apps at one blocker or none): the second table. That is the decision the data
  points at, before the package-by-package order: without some way to run arbitrary npm
  code, the long tail (410 packages, 16 per app) blocks every real app.
- **The bootstrap (`main.ts`) is the first core feature real apps hit.** 13 apps have
  statements next to `bootstrap()` in the entry file, 11 call it in another form
  (`bootstrap().catch(...)`, an imported bootstrap, top-level await), 11 read the listen
  port from configuration, 8 use `app.get(ConfigService)` or `app.get(Logger)` in
  bootstrap, 8 add Express middleware with `app.use()`, 6 configure CORS with options.
  These are cheap compared with packages and they hide the modules behind them.

### The drop-in headline and TypeScript 6

nest-ultrafast type-checks every app with **its own TypeScript 6.0.3**, not the app's.
That is a product finding: **nest-ultrafast is not drop-in for apps still on TypeScript
5.x, Nest 12 apps included.** As-is, 24 apps stop at NU0000. Their own TypeScript is 5.9.x
on 21 of them; on 13 of them the app's own `tsc --noEmit` (same tsconfig, its installed
TypeScript) passes where nest-ultrafast's check fails: 11 upgraded apps, and 2 Nest 12 apps
(invoicerr on TypeScript 5.9.3; shipkeep, on TypeScript 6, fails on a nest-ultrafast bug,
next paragraph). The causes are TypeScript 6's changed defaults and deprecations (`strict`
on by default, no automatic `@types`, `baseUrl` and `moduleResolution: node` deprecated,
`rootDir` required, `esModuleInterop` always on): pass ts6-config, which only edits
compiler options, gets 9 of the 24 past NU0000 (1 Nest 12, 8 upgraded). Nest 12's own
tooling points the same way: `@nestjs/schematics` 12 has a peer dependency on TypeScript
`^6.0.0`, which 18 of the 22 upgraded apps do not meet.

Two smaller findings from the same apps:

- `nest-ultrafast check` reports TS5069 (`declarationMap` without `declaration` or
  `composite`) on shipkeep and openclockwork, whose own TypeScript passes: the frontend
  sets `composite: false` to emit in memory but leaves `declarationMap` on. A
  nest-ultrafast bug, not the app's.
- 3 Nest 12 apps (kan, canvhq, e-invoice-eu) install `@nestjs/core` 12.4 or 12.5, below the
  tested floor 12.6.2 (NU0010), and 2 upgraded apps keep express 5.2.1 from their lockfile
  under `@nestjs/core` 12.6.3, below the express floor 5.3.0. The version policy's floors
  are a real-world blocker for apps that pin a slightly older 12.x.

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
- **The bump breaks types in some.** With their own TypeScript, 9 of the 22 fail to
  type-check after the bump (hoppscotch, tooljet, abc-user-feedback, corvo-nfse,
  libre-closet, openathlete, daily-hot-api, vela-server, ratingo). The errors read like
  Nest 12 API changes: `ConfigModule` validation options (`abortEarly`, `allowUnknown`) no
  longer typed, `IAuthGuard.getAuthenticateOptions` and passport strategy signatures,
  dynamic-module factories. The corpus cannot say how many of these the apps had before
  the bump (it does not install them unbumped), so treat 9 as an upper bound for "the bump
  breaks the type check" (tooljet's also include a workspace plugin package that is not
  built here).
- **Then they meet the TypeScript 6 wall.** As-is, 20 of the 22 stop at NU0000 (all on
  TypeScript 5.8/5.9); pass ts6-config gets 8 of them past it.
- **Beyond that they look like the Nest 12 apps:** the same packages and bootstrap
  features. Supporting Nest 11 directly would remove the install fallbacks and the
  bump's type errors, not the blockers that stop the Nest 12 apps.

### Method notes and limits

- `results.json` keeps every diagnostic of every pass with its location and attribution,
  except TypeScript's own errors past the first 200 per pass: an app that does not
  type-check can have tens of thousands (twenty: about 70,000, one cause repeated). For
  those passes `typescriptErrors` counts them per TS code, and the full list is in
  `corpus/.cache/real/<app>.<pass>.diagnostics.json`.
- Workspace packages are built with pnpm where the app needs their build output; native
  addons are not built (immich's `@immich/native-core`, a Rust napi module, so immich stops
  at NU0000 on its imports). twenty builds with SWC and `typeCheck: false`, so it never
  type-checks; its own `tsc` fails too. ToolJet's private `server/ee` submodule is not
  fetched and nothing in the results points at it; ToolJet's `@tooljet/plugins`
  (`file:../plugins`) is not built here, which its own `tsc` reports too.
- Installs skip lifecycle scripts, and pnpm workspaces are built without native addons;
  versions are what each lockfile resolves (an upgraded app's lockfile is updated by the
  install).
- The package split is by name: `@nestjs/*`; a name containing "nest" (third-party Nest
  integrations); everything else. ORMs and passport strategies (`typeorm`, `@prisma/client`,
  `passport-jwt`) fall in the last group.
- Attribution names a package for 38 of the 193 diagnostics other than NU0000 (29 by the
  import of the symbol at the location, 9 by the message); 105 point at the application's
  own code and 50 at nothing resolvable (mostly statements in `main.ts`). Those are grouped
  as core features by code and message.

### Tables

The tables are generated from `results.json` by `node corpus/real/analyze.mjs --write`.
"own TS" is the app's installed TypeScript, with `ok`/`fails` where its own `tsc` ran (only
where pass as-is stopped at NU0000). "nest build" is the builder in the app's
`nest-cli.json` (`-`: none). "known blockers" counts distinct blockers per group.

<!-- analysis:start (generated by node corpus/real/analyze.mjs --write) -->
Measured 2026-12-14 on darwin arm64, Apple M5, 32 GB, Node.js v26.13.0, nest-ultrafast `1ed73224f8f9`; Nest 12 bump target `12.6.3`.

#### Status

| | apps | pass as-is (drop-in) | pass ts6-config |
| --- | --- | --- | --- |
| Nest 12, as-is | 20 | install_error 1, unsupported 19 | install_error 1, unsupported 19 |
| Nest 11, upgraded | 22 | unsupported 22 | unsupported 22 |
| all | 42 | install_error 1, unsupported 41 | install_error 1, unsupported 41 |

#### Where the drop-in check (pass as-is) stops

| first stop | Nest 12 apps | upgraded apps |
| --- | --- | --- |
| NU0000: TypeScript errors in the program | 4 | 18 |
| NU0000: tsconfig only (TS 6 rejects a TS 5 tsconfig) | 0 | 2 |
| NU0008: project layout | 2 | 1 |
| install failed | 1 | 0 |
| main.ts only (modules not read) | 9 | 1 |
| modules read | 4 | 0 |

Pass as-is stops at NU0000 on 24 apps (4 Nest 12, 20 upgraded). The app's own TypeScript (`tsc --noEmit`, same tsconfig, after the bump for upgraded apps) passes on 13 of them (2 Nest 12, 11 upgraded) and fails on 11. Their own TypeScript versions: 5.8.3 1, 5.9.3 21, 6.0.2 1, 6.0.3 1.

Pass ts6-config ran on those 24 apps and got 9 of them past NU0000 (1 Nest 12, 8 upgraded): invoicerr, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, multiwa, scrape-dojo, nestjs-boilerplate. Options it set (apps per option): `esModuleInterop` 9, `ignoreDeprecations` 22, `rootDir` 8, `strict` 17, `types` 16.

#### Apps

| App | Nest | upgraded | adapter | size | own TS | nest build | as-is | ts6-config | where as-is stops | known blockers: packages / features / version |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [immich](https://github.com/immich-app/immich/tree/a24ee80125fa0450527b52065fc80d4c57e82e19) | 12 |  | express | L | 6.0.2 fails | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 69 / 0 / 1 |
| [twenty](https://github.com/twentyhq/twenty/tree/68df7f825b41540ac5f205722f3814405563ccb5) | 12 |  | express | XL | 5.9.3 fails | swc, no type check | unsupported | unsupported | NU0000: TypeScript errors in the program | 136 / 0 / 1 |
| [bookorbit](https://github.com/bookorbit/bookorbit/tree/db95b854e2d430ec2ff020acc834b2b98193466f) | 12 |  | fastify | XL | 6.0.3 | swc | unsupported | unsupported | main.ts only (modules not read) | 41 / 2 / 0 |
| [swetrix](https://github.com/Swetrix/swetrix/tree/a9c96899f208afe53fb8d855813d06971bd7a7d4) | 12 |  | express | L | 6.0.3 | - | unsupported | unsupported | NU0008: project layout | 33 / 1 / 0 |
| [invoicerr](https://github.com/invoicerr-app/invoicerr/tree/592a3dbb498f0a4d69c39d173209c9b51ac19730) | 12 |  | express | XL | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 39 / 2 / 0 |
| [idenplane](https://github.com/idenplane/idenplane/tree/a5a8f16ed1b900f52bb54bfb68534de75231363e) | 12 |  | express | XL | 6.0.3 | tsc | unsupported | unsupported | main.ts only (modules not read) | 30 / 2 / 0 |
| [shipkeep](https://github.com/shipkeepdev/shipkeep/tree/4faf72d08ea44c99e8a6c1dc4f4ec2148e25ceca) | 12 |  | express | L | 6.0.3 ok | - | unsupported | unsupported | NU0000: TypeScript errors in the program | 27 / 0 / 1 |
| [competition-factory-server](https://github.com/CourtHive/competition-factory-server/tree/7005064245fb3415f8bcb9793dae0a2500eb73ba) | 12 |  | express | L | - | tsc | install_error | install_error | install failed | 0 / 0 / 1 |
| [goat-it-api](https://github.com/antoinezanardi/goat-it-api/tree/c25ee7badf3a00540a8fd1e5192e10d246b833fc) | 12 |  | fastify | M | 6.0.3 | - | unsupported | unsupported | NU0008: project layout | 11 / 1 / 0 |
| [mdm-api](https://github.com/UK-Export-Finance/mdm-api/tree/86def9e139b5c0913e5748c170efcc2c1d866d86) | 12 |  | express | M | 6.0.3 | tsc | unsupported | unsupported | main.ts only (modules not read) | 13 / 2 / 0 |
| [bloom-backend](https://github.com/chaynHQ/bloom-backend/tree/5fd1bbe4a159313b976f67a4c4fc23b1c86479f1) | 12 |  | express | M | 6.0.3 | tsc | unsupported | unsupported | modules read | 24 / 9 / 0 |
| [kan](https://github.com/kanbn/kan/tree/17b6689245d74b7e7b483f98f91b7e55fd7b41c4) | 12 |  | express | M | 5.9.2 | swc | unsupported | unsupported | modules read | 7 / 7 / 1 |
| [nest-admin](https://github.com/buqiyuan/nest-admin/tree/40be7066d14141783a952c9b24693bb428fee15f) | 12 |  | express | M | 6.0.3 | tsc | unsupported | unsupported | main.ts only (modules not read) | 25 / 2 / 0 |
| [report-daily](https://github.com/daetojecactus/report-daily/tree/0f9ba7ce7b64b11ab98d958042432bacd658cd8d) | 12 |  | fastify | M | 6.0.3 | swc | unsupported | unsupported | main.ts only (modules not read) | 18 / 3 / 0 |
| [canvhq](https://github.com/qaribhaider/canvhq/tree/1003f17224a27a65bb997b39353468a60d1f989f) | 12 |  | express | M | 6.0.3 | tsc | unsupported | unsupported | main.ts only (modules not read) | 12 / 3 / 1 |
| [currencyinfo](https://github.com/Adamant-im/currencyinfo/tree/e9cf32e21d5db6a42dea6042bb7923155c99fb54) | 12 |  | express | M | 6.0.3 | swc | unsupported | unsupported | main.ts only (modules not read) | 8 / 2 / 0 |
| [veganify-api](https://github.com/frontendnetwork/Veganify-API/tree/d47f67208890bce934cde94e9a9bc2378dcf84a8) | 12 |  | express | S | 7.0.2 | - | unsupported | unsupported | modules read | 8 / 4 / 0 |
| [pwa-rss-reader](https://github.com/dsyncerek/pwa-rss-reader/tree/c2126c7c900ef2c6ed68e869ec8c36b8e81698e7) | 12 |  | express | S | 6.0.3 | tsc | unsupported | unsupported | main.ts only (modules not read) | 7 / 3 / 0 |
| [e-invoice-eu](https://github.com/gflohr/e-invoice-eu/tree/849848c6203b5191d45b4b09f1005dd7c6e30484) | 12 |  | express | S | 6.0.3 | tsc | unsupported | unsupported | modules read | 4 / 4 / 1 |
| [lemuria](https://github.com/7185/lemuria/tree/5dc2deef38fdeca55a87354137fb4e4e0d80c583) | 12 |  | express | S | 6.0.3 | swc | unsupported | unsupported | main.ts only (modules not read) | 10 / 2 / 0 |
| [ghostfolio](https://github.com/ghostfolio/ghostfolio/tree/e078f713b1650ea033b684b6fba64b1a0c3578c0) | 11 | yes | express | L | 6.0.3 | - | unsupported | unsupported | NU0008: project layout | 42 / 1 / 0 |
| [hoppscotch](https://github.com/hoppscotch/hoppscotch/tree/f690151d3f262c97305f87ddf141c6c39699b21e) | 11 | yes | express | M | 5.9.3 fails | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 24 / 0 / 1 |
| [tooljet](https://github.com/ToolJet/ToolJet/tree/62ca4eb4df2335f8cfd2db4bb8237c30edc8941e) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 79 / 0 / 1 |
| [abc-user-feedback](https://github.com/line/abc-user-feedback/tree/25abd1c02b4afabe894e3e66fb0fa68fb7c28697) | 11 | yes | fastify | L | 5.9.3 fails | swc | unsupported | unsupported | NU0000: TypeScript errors in the program | 33 / 0 / 1 |
| [ever-traduora](https://github.com/ever-co/ever-traduora/tree/70e86b5a3b28365c56109336ab19a4b557b3ded6) | 11 | yes | express | M | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 35 / 0 / 1 |
| [dyrectorio](https://github.com/dyrector-io/dyrectorio/tree/8e801e937088e75329575e0abdd97054fe1b697c) | 11 | yes | express | L | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 25 / 0 / 1 |
| [siftgate](https://github.com/seanbabalala/SiftGate/tree/aa0b312432bcf9e731b6c955adec906c17421037) | 11 | yes | express | XL | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: tsconfig only (TS 6 rejects a TS 5 tsconfig) | 10 / 9 / 0 |
| [corvo-nfse](https://github.com/corvo-technology/corvo-nfse/tree/f2b8b1be0e40e8abc38315cb24cc2876eb734df0) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 48 / 0 / 1 |
| [wikidocs](https://github.com/Zavy86/WikiDocs/tree/0f3f8b14328c613d1b7ac2e6bc9c745660019a3f) | 11 | yes | express | S | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: tsconfig only (TS 6 rejects a TS 5 tsconfig) | 7 / 1 / 0 |
| [libre-closet](https://github.com/Lazztech/Libre-Closet/tree/08f66dd9fe071e3b62e529d0ca4050169d31532d) | 11 | yes | fastify | M | 5.9.3 fails | swc | unsupported | unsupported | NU0000: TypeScript errors in the program | 25 / 0 / 1 |
| [uhq-panel-os](https://github.com/BloumeSAS/UHQ-Panel-OS/tree/0e97c621db5a511b271a429b3eef5353e018439a) | 11 | yes | express | M | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 18 / 2 / 0 |
| [orderrestro](https://github.com/Raktim94/orderrestro/tree/90dfac63914dd0294bc46142336639bb5d2279c9) | 11 | yes | express | L | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 22 / 8 / 1 |
| [openathlete](https://github.com/openathleteorg/openathlete/tree/d0abed287eeb54464c56e9d70ddc08f2cb9dabc5) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 40 / 0 / 1 |
| [daily-hot-api](https://github.com/HelTi/daily-hot-api/tree/365b40c708b651e23f4079002e37d9447f0a63c5) | 11 | yes | express | L | 5.8.3 fails | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 20 / 0 / 1 |
| [vela-server](https://github.com/VelaPayments/vela-server/tree/9b869afa6ccc12d8f20ad712dc0610e94cae6a15) | 11 | yes | express | S | 5.9.3 fails | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 11 / 0 / 1 |
| [drive-server-wip](https://github.com/internxt/drive-server-wip/tree/adc25e5c55afd33799fe91e9e37de628a77921e4) | 11 | yes | express | L | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 44 / 8 / 0 |
| [ratingo](https://github.com/eurusik/ratingo/tree/12ad46a39a2a1a9dde99b470d097cb35255e0c70) | 11 | yes | fastify | L | 5.9.3 fails | - | unsupported | unsupported | NU0000: TypeScript errors in the program | 33 / 0 / 1 |
| [multiwa](https://github.com/ribato22/MultiWA/tree/06fa9146c08c81eb7ea6264b7c732abbd78b7d63) | 11 | yes | fastify | M | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 18 / 2 / 0 |
| [openclockwork](https://github.com/patrickschiller/openclockwork/tree/61d929564c143125fe143ad9cda76826177de097) | 11 | yes | express | M | 5.9.3 ok | - | unsupported | unsupported | NU0000: TypeScript errors in the program | 9 / 0 / 1 |
| [scrape-dojo](https://github.com/Disane87/scrape-dojo/tree/cfd5e2054fc22b92ac69577669dc410233c8086c) | 11 | yes | express | M | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 19 / 6 / 1 |
| [nestjs-boilerplate](https://github.com/brocoders/nestjs-boilerplate/tree/9620f159eefe38f47747d02ab162852367c5472c) | 11 | yes | express | M | 5.9.3 ok | tsc | unsupported | unsupported | NU0000: TypeScript errors in the program | 22 / 8 / 0 |
| [dx-desk](https://github.com/TLU-OpenCoreSQN/dx-desk/tree/7c2c259dcbb1859dfc530a1ad9a7f199ee0b6246) | 11 | yes | express | M | 5.9.2 | - | unsupported | unsupported | main.ts only (modules not read) | 3 / 2 / 0 |

Unsupported packages each measured app imports at run time: median 22, min 3, max 136; of them `@nestjs/*`: median 5; other npm packages (not Nest integrations): median 16.

#### (a1) Official `@nestjs/*` packages: 21 packages

| Package | apps blocked | imported at run time | named by a diagnostic | of them upgraded | diagnostics |
| --- | --- | --- | --- | --- | --- |
| @nestjs/swagger | 32 | 32 | 6 | 17 | 17 |
| @nestjs/schedule | 24 | 24 | 0 | 13 | 0 |
| @nestjs/jwt | 22 | 22 | 0 | 17 | 0 |
| @nestjs/throttler | 18 | 18 | 0 | 11 | 0 |
| @nestjs/passport | 17 | 17 | 0 | 14 | 0 |
| @nestjs/websockets | 13 | 13 | 0 | 7 | 0 |
| @nestjs/typeorm | 12 | 12 | 0 | 7 | 0 |
| @nestjs/terminus | 11 | 11 | 0 | 2 | 0 |
| @nestjs/bullmq | 10 | 10 | 0 | 5 | 0 |
| @nestjs/axios | 9 | 9 | 0 | 5 | 0 |
| @nestjs/platform-fastify | 7 | 7 | 0 | 4 | 0 |
| @nestjs/testing | 5 | 5 | 0 | 3 | 0 |
| @nestjs/mongoose | 4 | 4 | 0 | 2 | 0 |
| @nestjs/microservices | 3 | 3 | 0 | 2 | 0 |
| @nestjs/platform-ws | 3 | 3 | 0 | 2 | 0 |
| @nestjs/bull | 2 | 2 | 0 | 2 | 0 |
| @nestjs/graphql | 2 | 2 | 0 | 1 | 0 |
| @nestjs/platform-node | 2 | 2 | 0 | 0 | 0 |
| @nestjs/platform-socket.io | 2 | 2 | 0 | 1 | 0 |
| @nestjs/apollo | 1 | 1 | 0 | 1 | 0 |
| @nestjs/sequelize | 1 | 1 | 0 | 1 | 0 |

#### (a2) Third-party Nest integrations: 23 packages

| Package | apps blocked | imported at run time | named by a diagnostic | of them upgraded | diagnostics |
| --- | --- | --- | --- | --- | --- |
| nestjs-pino | 15 | 15 | 0 | 6 | 0 |
| nestjs-cls | 6 | 6 | 0 | 2 | 0 |
| @sentry/nestjs | 5 | 5 | 0 | 3 | 0 |
| @nestjs-modules/mailer | 4 | 4 | 0 | 2 | 0 |
| nestjs-zod | 4 | 4 | 0 | 1 | 0 |
| @nest-lab/throttler-storage-redis | 3 | 3 | 0 | 2 | 0 |
| @opentelemetry/instrumentation-nestjs-core | 3 | 3 | 0 | 2 | 0 |
| nestjs-i18n | 3 | 3 | 0 | 2 | 0 |
| @bull-board/nestjs | 2 | 2 | 0 | 2 | 0 |
| @rekog/mcp-nest | 2 | 2 | 0 | 1 | 0 |
| @willsoto/nestjs-prometheus | 2 | 2 | 0 | 2 | 0 |
| nest-commander | 2 | 2 | 0 | 0 | 0 |
| nestjs-otel | 2 | 2 | 0 | 1 | 0 |
| @graphql-yoga/nestjs | 1 | 1 | 0 | 0 | 0 |
| @immich/nestjs-standard-schema | 1 | 1 | 0 | 0 | 0 |
| @mikro-orm/nestjs | 1 | 1 | 0 | 1 | 0 |
| @nestjs-cls/transactional | 1 | 1 | 0 | 0 | 0 |
| @nestjs-cls/transactional-adapter-drizzle-orm | 1 | 1 | 0 | 0 | 0 |
| @nestjs-modules/ioredis | 1 | 1 | 0 | 1 | 0 |
| @thallesp/nestjs-better-auth | 1 | 1 | 0 | 0 | 0 |
| nestjs-kysely | 1 | 1 | 0 | 0 | 0 |
| nestjs-s3 | 1 | 1 | 0 | 1 | 0 |
| nestjs-typeorm-paginate | 1 | 1 | 0 | 1 | 0 |

#### (a3) Other npm packages called from application code: 410 packages, the 40 that block the most apps

| Package | apps blocked | imported at run time | named by a diagnostic | of them upgraded | diagnostics |
| --- | --- | --- | --- | --- | --- |
| passport-jwt | 17 | 17 | 0 | 14 | 0 |
| zod | 17 | 17 | 0 | 6 | 0 |
| helmet | 16 | 16 | 0 | 12 | 0 |
| nodemailer | 15 | 15 | 0 | 9 | 0 |
| dotenv | 14 | 14 | 1 | 9 | 1 |
| @aws-sdk/client-s3 | 14 | 14 | 0 | 9 | 0 |
| ioredis | 14 | 14 | 0 | 7 | 0 |
| bcrypt | 12 | 12 | 0 | 9 | 0 |
| typeorm | 12 | 12 | 0 | 7 | 0 |
| uuid | 11 | 11 | 0 | 7 | 0 |
| @prisma/client | 10 | 10 | 0 | 7 | 0 |
| axios | 9 | 9 | 0 | 5 | 0 |
| handlebars | 9 | 9 | 0 | 6 | 0 |
| pg | 9 | 9 | 0 | 4 | 0 |
| cookie-parser | 8 | 8 | 0 | 4 | 0 |
| js-yaml | 7 | 7 | 1 | 3 | 1 |
| @aws-sdk/s3-request-presigner | 7 | 7 | 0 | 5 | 0 |
| bcryptjs | 7 | 7 | 0 | 5 | 0 |
| bullmq | 7 | 7 | 0 | 4 | 0 |
| jose | 7 | 7 | 0 | 3 | 0 |
| jsonwebtoken | 7 | 7 | 0 | 5 | 0 |
| qrcode | 7 | 7 | 0 | 5 | 0 |
| @opentelemetry/api | 6 | 6 | 0 | 4 | 0 |
| @opentelemetry/resources | 6 | 6 | 0 | 4 | 0 |
| @prisma/adapter-pg | 6 | 6 | 0 | 2 | 0 |
| argon2 | 6 | 6 | 0 | 4 | 0 |
| compression | 6 | 6 | 0 | 2 | 0 |
| cron | 6 | 6 | 0 | 4 | 0 |
| google-auth-library | 6 | 6 | 0 | 3 | 0 |
| lodash | 6 | 6 | 0 | 3 | 0 |
| multer | 6 | 6 | 0 | 2 | 0 |
| stripe | 6 | 6 | 0 | 4 | 0 |
| undici | 6 | 6 | 0 | 4 | 0 |
| ws | 6 | 6 | 0 | 3 | 0 |
| @aws-sdk/lib-storage | 5 | 5 | 0 | 2 | 0 |
| @fastify/multipart | 5 | 5 | 0 | 4 | 0 |
| @opentelemetry/sdk-metrics | 5 | 5 | 0 | 3 | 0 |
| archiver | 5 | 5 | 0 | 2 | 0 |
| drizzle-orm | 5 | 5 | 0 | 1 | 0 |
| luxon | 5 | 5 | 0 | 3 | 0 |

41 of 41 measured apps import at least one such npm package at run time; 410 different ones in total.

#### (b) Core features: 22 blockers

| Blocker | apps blocked | of them upgraded | diagnostics | apps |
| --- | --- | --- | --- | --- |
| entry file: statements besides `bootstrap()` (imports for side effects aside) | 13 | 5 | 26 | bookorbit, invoicerr, idenplane, mdm-api, nest-admin, report-daily, currencyinfo, lemuria, uhq-panel-os, orderrestro, drive-server-wip, multiwa, dx-desk |
| bootstrap: listen port (or host) from configuration or a variable | 11 | 5 | 18 | bloom-backend, kan, canvhq, veganify-api, pwa-rss-reader, e-invoice-eu, siftgate, orderrestro, drive-server-wip, scrape-dojo, nestjs-boilerplate |
| entry file: `bootstrap()` called in another form (`.catch()`, `.then()`, imported, top-level await) | 11 | 3 | 11 | bookorbit, invoicerr, idenplane, mdm-api, nest-admin, report-daily, currencyinfo, lemuria, uhq-panel-os, multiwa, dx-desk |
| bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 9 | 5 | 35 | kan, canvhq, veganify-api, e-invoice-eu, siftgate, orderrestro, drive-server-wip, scrape-dojo, nestjs-boilerplate |
| bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance) | 8 | 5 | 24 | bloom-backend, kan, pwa-rss-reader, siftgate, orderrestro, drive-server-wip, scrape-dojo, nestjs-boilerplate |
| bootstrap: `app.get()` of a provider (ConfigService, Logger) | 8 | 3 | 10 | bloom-backend, canvhq, veganify-api, pwa-rss-reader, e-invoice-eu, siftgate, drive-server-wip, nestjs-boilerplate |
| NU0004 this call is not supported yet | 7 | 3 | 7 | bloom-backend, kan, veganify-api, e-invoice-eu, siftgate, drive-server-wip, scrape-dojo |
| bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger) | 6 | 4 | 7 | bloom-backend, kan, siftgate, orderrestro, drive-server-wip, scrape-dojo |
| bootstrap: CORS with options | 6 | 4 | 6 | bloom-backend, kan, siftgate, orderrestro, drive-server-wip, nestjs-boilerplate |
| project layout: the entry file is not where nest-cli.json and tsconfig put it (Nx, monorepo, entryFile) | 3 | 2 | 3 | goat-it-api, ghostfolio, wikidocs |
| @nestjs/config: `…` of @nestjs/config at the top level of a file is not supported yet | 2 | 0 | 4 | bloom-backend, report-daily |
| bootstrap: `app.useLogger()` | 2 | 1 | 2 | bloom-backend, scrape-dojo |
| bootstrap: own signal and shutdown handling | 1 | 1 | 5 | siftgate |
| bootstrap: microservices | 1 | 0 | 2 | kan |
| bootstrap: `app.enableVersioning()` | 1 | 1 | 1 | nestjs-boilerplate |
| bootstrap: `app.useStaticAssets()` | 1 | 1 | 1 | orderrestro |
| bootstrap: another HTTP adapter (Fastify, a custom adapter) | 1 | 1 | 1 | siftgate |
| bootstrap: class-validator `useContainer()` | 1 | 1 | 1 | nestjs-boilerplate |
| bootstrap: global enhancers with constructor arguments | 1 | 0 | 1 | bloom-backend |
| bootstrap: global prefix from a variable | 1 | 1 | 1 | nestjs-boilerplate |
| NU0004 `…` is not a parameter or a local of this method | 1 | 1 | 1 | orderrestro |
| project layout: no tsconfig.json in the app directory | 1 | 0 | 1 | swetrix |

#### (c) Version, TypeScript and install: 7 blockers

| Blocker | apps blocked | of them upgraded | diagnostics | apps |
| --- | --- | --- | --- | --- |
| TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump | 9 | 9 | 143 | hoppscotch, tooljet, abc-user-feedback, corvo-nfse, libre-closet, openathlete, daily-hot-api, vela-server, ratingo |
| @nestjs/core: installed version outside the tested range | 3 | 0 | 3 | kan, canvhq, e-invoice-eu |
| TypeScript errors that the app's own TypeScript reports too (setup incomplete here, or the app is built without a type check) | 2 | 0 | 203 | immich, twenty |
| TypeScript errors only under nest-ultrafast's TypeScript 6 (the app's own TypeScript passes) | 2 | 2 | 9 | ever-traduora, dyrectorio |
| express (as @nestjs/core loads it): installed version outside the tested range | 2 | 2 | 2 | orderrestro, scrape-dojo |
| TS5069: the frontend sets `composite: false` but keeps `declarationMap` (a nest-ultrafast bug) | 2 | 1 | 2 | shipkeep, openclockwork |
| install failed: dependencies linked to repositories next to the author's checkout | 1 | 0 | 0 | competition-factory-server |

#### If we fixed blockers in that order: every known blocker

Before any fix: 0 apps at 0 known blockers, 0 at most 1, 0 at most 3 (of 41 measured).

| fixed (in order of apps blocked) | last one added | apps at 0 | at most 1 | at most 3 |
| --- | --- | --- | --- | --- |
| 1 | @nestjs/swagger | 0 | 0 | 0 |
| 2 | @nestjs/schedule | 0 | 0 | 0 |
| 3 | @nestjs/jwt | 0 | 0 | 0 |
| 4 | @nestjs/throttler | 0 | 0 | 0 |
| 5 | @nestjs/passport | 0 | 0 | 0 |
| 6 | passport-jwt | 0 | 0 | 0 |
| 7 | zod | 0 | 0 | 0 |
| 8 | helmet | 0 | 0 | 0 |
| 9 | nestjs-pino | 0 | 0 | 0 |
| 10 | nodemailer | 0 | 0 | 0 |
| 11 | dotenv | 0 | 0 | 0 |
| 12 | @aws-sdk/client-s3 | 0 | 0 | 0 |
| 13 | ioredis | 0 | 0 | 0 |
| 14 | entry file: statements besides `bootstrap()` (imports for side effects aside) | 0 | 0 | 0 |
| 15 | @nestjs/websockets | 0 | 0 | 0 |
| 20 | entry file: `bootstrap()` called in another form (`.catch()`, `.then()`, imported, top-level await) | 0 | 0 | 1 |
| 30 | pg | 0 | 0 | 2 |
| 50 | cron | 0 | 1 | 7 |
| 75 | cron-parser | 0 | 1 | 11 |
| 100 | csv-parse | 1 | 6 | 15 |
| 150 | graphql | 4 | 10 | 18 |
| 200 | @aws-sdk/client-ses | 7 | 14 | 20 |
| 300 | basic-auth | 9 | 17 | 25 |
| 400 | mongodb-connection-string-url | 15 | 26 | 33 |
| 483 | yup | 41 | 41 | 41 |

#### The same, if application code could call any npm package (the (a3) packages gone)

Before any fix: 0 apps at 0 known blockers, 0 at most 1, 1 at most 3 (of 41 measured).

| fixed (in order of apps blocked) | last one added | apps at 0 | at most 1 | at most 3 |
| --- | --- | --- | --- | --- |
| 1 | @nestjs/swagger | 0 | 0 | 4 |
| 2 | @nestjs/schedule | 0 | 0 | 5 |
| 3 | @nestjs/jwt | 0 | 1 | 6 |
| 4 | @nestjs/throttler | 0 | 1 | 6 |
| 5 | @nestjs/passport | 0 | 2 | 6 |
| 6 | nestjs-pino | 0 | 2 | 7 |
| 7 | entry file: statements besides `bootstrap()` (imports for side effects aside) | 0 | 3 | 8 |
| 8 | @nestjs/websockets | 0 | 4 | 8 |
| 9 | @nestjs/typeorm | 0 | 4 | 11 |
| 10 | bootstrap: listen port (or host) from configuration or a variable | 0 | 4 | 11 |
| 11 | entry file: `bootstrap()` called in another form (`.catch()`, `.then()`, imported, top-level await) | 1 | 7 | 14 |
| 12 | @nestjs/terminus | 2 | 8 | 16 |
| 13 | @nestjs/bullmq | 2 | 8 | 20 |
| 14 | TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump | 3 | 8 | 23 |
| 15 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 3 | 8 | 25 |
| 20 | @nestjs/platform-fastify | 6 | 12 | 28 |
| 30 | project layout: the entry file is not where nest-cli.json and tsconfig put it (Nx, monorepo, entryFile) | 13 | 22 | 36 |
| 50 | nestjs-otel | 26 | 35 | 41 |
| 73 | nestjs-typeorm-paginate | 41 | 41 | 41 |

#### The closest apps

| App | known blockers | which |
| --- | --- | --- |
| dx-desk | 5 | entry file: statements besides `bootstrap()` (imports for side effects aside); entry file: `bootstrap()` called in another form (`.catch()`, `.then()`, imported, top-level await); jose; pdfkit; pg |
| wikidocs | 8 | project layout: the entry file is not where nest-cli.json and tsconfig put it (Nx, monorepo, entryFile); @nestjs/jwt; @nestjs/schedule; @nestjs/swagger; date-fns; gray-matter; ip; unzipper |
| e-invoice-eu | 9 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); @nestjs/core: installed version outside the tested range; @nestjs/swagger; bootstrap: `app.get()` of a provider (ConfigService, Logger); bootstrap: listen port (or host) from configuration or a variable; NU0004 this call is not supported yet; ajv; js-yaml; valibot |
| currencyinfo | 10 | entry file: statements besides `bootstrap()` (imports for side effects aside); entry file: `bootstrap()` called in another form (`.catch()`, `.then()`, imported, top-level await); @nestjs/mongoose; @nestjs/schedule; adamant-api; axios; chalk; json5; ms; zod |
| pwa-rss-reader | 10 | bootstrap: `app.get()` of a provider (ConfigService, Logger); bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance); @nestjs/swagger; bootstrap: listen port (or host) from configuration or a variable; @nestjs/schedule; @nestjs/typeorm; compression; rss-parser; sanitize-html; typeorm |
| openclockwork | 10 | TS5069: the frontend sets `composite: false` but keeps `declarationMap` (a nest-ultrafast bug); @nestjs/jwt; @nestjs/passport; @nestjs/swagger; @nestjs/websockets; @prisma/client; argon2; bcrypt; passport-jwt; pdfkit |
| goat-it-api | 12 | project layout: the entry file is not where nest-cli.json and tsconfig put it (Nx, monorepo, entryFile); @nestjs/mongoose; @nestjs/platform-fastify; @nestjs/swagger; @nestjs/terminus; @nestjs/throttler; @sentry/nestjs; mongoose; nestjs-pino; nestjs-zod; radashi; zod |
| veganify-api | 12 | bootstrap: `app.get()` of a provider (ConfigService, Logger); @nestjs/swagger; js-yaml; bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); bootstrap: listen port (or host) from configuration or a variable; NU0004 this call is not supported yet; @nestjs/terminus; deepl; iconv-lite; ini; nestjs-pino; redis |

#### The Nest 11 → 12 bump

22 upgraded apps, 307 version rewrites in 29 files; packages without a Nest 12 release (kept at their version): none.

| | upgraded apps | Nest 12 apps |
| --- | --- | --- |
| installed | 22 / 22 | 19 / 20 |
| needed an install fallback | 13 | 2 |
| of them npm `--legacy-peer-deps` | 11 | 0 |
| of them the engines.node check off | 4 | 1 |
| a direct dependency's peer range excludes the installed Nest or TypeScript | 20 | 7 |
| own TypeScript fails (after the bump for upgraded apps) | 9 | 2 |

| Peer range that excludes the installed version | apps |
| --- | --- |
| @nestjs/schematics → typescript ^6.0.0 | 18: hoppscotch, tooljet, abc-user-feedback, dyrectorio, siftgate, corvo-nfse, wikidocs, libre-closet, uhq-panel-os, orderrestro, openathlete, daily-hot-api, vela-server, drive-server-wip, multiwa, openclockwork, scrape-dojo, nestjs-boilerplate |
| nestjs-pino → @nestjs/common ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 6: tooljet, abc-user-feedback, dyrectorio, corvo-nfse, libre-closet, drive-server-wip |
| @nest-lab/throttler-storage-redis → @nestjs/common ^7.0.0 \|\| ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 4: invoicerr, ghostfolio, ever-traduora, drive-server-wip |
| @nest-lab/throttler-storage-redis → @nestjs/core ^7.0.0 \|\| ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 4: invoicerr, ghostfolio, ever-traduora, drive-server-wip |
| nestjs-zod → @nestjs/common ^10.0.0 \|\| ^11.0.0 | 4: goat-it-api, kan, canvhq, openathlete |
| nestjs-zod → @nestjs/swagger ^7.4.2 \|\| ^8.0.0 \|\| ^11.0.0 | 4: goat-it-api, kan, canvhq, openathlete |
| @sentry/nestjs → @nestjs/common ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 3: tooljet, corvo-nfse, multiwa |
| @sentry/nestjs → @nestjs/core ^8.0.0 \|\| ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 3: tooljet, corvo-nfse, multiwa |
| @nestjs/schematics → typescript >=6.0.0 | 2: twenty, invoicerr |
| @bull-board/nestjs → @nestjs/bull-shared ^10.0.0 \|\| ^11.0.0 | 1: tooljet |
| @bull-board/nestjs → @nestjs/common ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 1: tooljet |
| @bull-board/nestjs → @nestjs/core ^9.0.0 \|\| ^10.0.0 \|\| ^11.0.0 | 1: tooljet |
| @mikro-orm/nestjs → @nestjs/common ^10.0.0 \|\| ^11.0.5 | 1: libre-closet |
| @mikro-orm/nestjs → @nestjs/core ^10.0.0 \|\| ^11.0.5 | 1: libre-closet |
| @nestjs/swagger → typescript ^5.5.0 \|\| ^6.0.0 | 1: veganify-api |
| @nx/nest → @nestjs/common >=10.0.0 <12.0.0 | 1: ghostfolio |
| @nx/nest → @nestjs/core >=10.0.0 <12.0.0 | 1: ghostfolio |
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
