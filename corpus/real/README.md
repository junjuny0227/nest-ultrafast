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
node corpus/real/run.mjs                 # every app (4 min with checkouts and installs cached;
                                         # about an hour from scratch, network-bound)
node corpus/real/run.mjs --app kan       # one app (repeat --app for more); other results are kept
node corpus/real/run.mjs --no-build      # check only
node corpus/real/analyze.mjs             # the blocker tables below, from results.json (and,
                                         # for before -> after, the previous one from git)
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

**No real app builds yet: 0 of 42, as before.** 41 apps were measured (one could not be
installed from its repository, see above); every one stops at `check` with located
diagnostics, all from the frontend: no app got as far as the wiring check (NU0009) or the
lowering (NU0011). So none was built in engine or native mode, and none was compared with
real Nest (the three apps that start without services, e-invoice-eu, lemuria and wikidocs,
do not pass the check either).

This measurement is at nest-ultrafast `1012db9` (the frontend of `0f99d65` plus the `.catch()` handler check of `64af690`, which adds 2 NU0006, and a help-text fix). The previous one (`results.json` at
`5858dd0`, measured at `1ed7322`) came before four changes: TypeScript 5 tsconfigs read with
TypeScript 5's rules plus the TS5069 fix (`e0aa360`), the tsconfig and entry file chosen the
way `nest build` does (`e55df76`), and two rounds of `main.ts` forms (`c7aa033`/`4d69334`:
call forms, consts, listen host, CORS, `.catch()`; `95fa548`/`0f99d65`: ConfigService,
Logger, `useLogger`). The "Before → after" table below has the numbers; in short:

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
  `corpus/.cache/real/<app>.as-is.diagnostics.json`.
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
  integrations); everything else. ORMs and passport strategies (`typeorm`, `@prisma/client`,
  `passport-jwt`) fall in the last group.
- How diagnostics were attributed to packages is in the "Attribution" line under the Apps
  table. A diagnostic that names no package (the application's own code, statements in
  `main.ts`) is grouped as a core feature by code and message.
- "Where it stops" is read from the diagnostics: the frontend reads the modules whenever
  `main.ts` names the root module, so an app counted as "main.ts diagnostics only" may have
  had its modules read without a diagnostic; module diagnostics count only outside the
  files the bootstrap is read from.

### Tables

The tables are generated from `results.json` by `node corpus/real/analyze.mjs --write`; the
"before" columns come from `results.json` at `5858dd0`, read with `git show`.
"own TS" is the app's installed TypeScript, with `ok`/`fails` where its own `tsc` ran (only
where the check stopped at NU0000). "nest build" is the builder in the app's
`nest-cli.json` (`-`: none in the app directory). "known blockers" counts distinct
blockers per group.

<!-- analysis:start (generated by node corpus/real/analyze.mjs --write) -->
Measured 2026-12-14 on darwin arm64, Apple M5, 32 GB, Node.js v26.13.0, nest-ultrafast `1012db9e8334`; Nest 12 bump target `12.6.3`.

#### Status

| | apps | drop-in check |
| --- | --- | --- |
| Nest 12, as-is | 20 | install_error 1, unsupported 19 |
| Nest 11, upgraded | 22 | unsupported 22 |
| all | 42 | install_error 1, unsupported 41 |

#### Before → after

Before: `results.json` at 5858dd0 (measured 2026-12-14 at nest-ultrafast `1ed7322`, with the retired pass ts6-config). After: this measurement (`1012db9`), the drop-in check only. Apps counted; NU0006 diagnostics counted.

| | before, drop-in | before, pass ts6-config | after, drop-in |
| --- | --- | --- | --- |
| where it stops: install failed | 1 | 1 | 1 |
| where it stops: NU0000, the app's own tsc fails too | 11 | 11 | 12 |
| where it stops: NU0000, the app's own tsc passes | 13 | 4 | 1 |
| where it stops: NU0008: project layout | 3 | 4 | 0 |
| where it stops: main.ts diagnostics only (NU0006, NU0010) | 14 | 22 | 21 |
| where it stops: module diagnostics | 0 | 0 | 7 |
| apps with NU0000 | 24 | 15 | 13 |
| of them the app's own tsc passes | 13 | 4 | 1 |
| apps with main.ts diagnostics (NU0006) | 14 | 22 | 28 |
| NU0006 diagnostics | 68 | 172 | 301 |
| apps with module diagnostics (the modules were read) | 0 | 0 | 7 |
| apps past the frontend (wiring, lowering, check passes) | 0 | 0 | 0 |
| builds | 0 | 0 | 0 |

#### Blockers diagnosed now that the drop-in check did not report before: 131, the 40 in the most apps

What the fixes uncovered (behind NU0000, NU0008 and main.ts), and new or more precise messages for the same code.

| Blocker | apps | which |
| --- | --- | --- |
| bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 21 | bookorbit, swetrix, invoicerr, idenplane, goat-it-api, mdm-api, bloom-backend, nest-admin, currencyinfo, lemuria, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, multiwa, openclockwork, scrape-dojo, nestjs-boilerplate, dx-desk |
| bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance) | 9 | swetrix, idenplane, currencyinfo, siftgate, uhq-panel-os, orderrestro, drive-server-wip, scrape-dojo, nestjs-boilerplate |
| entry file: statements besides `bootstrap()` (imports for side effects aside) | 7 | shipkeep, ever-traduora, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, multiwa |
| NU0004 `…` statements are not supported yet | 7 | canvhq, veganify-api, pwa-rss-reader, e-invoice-eu, openclockwork, scrape-dojo, nestjs-boilerplate |
| `Logger` (@nestjs/common): `…` is supported for classes of this application only | 6 | canvhq, veganify-api, pwa-rss-reader, e-invoice-eu, openclockwork, scrape-dojo |
| bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger) | 6 | bookorbit, nest-admin, siftgate, wikidocs, uhq-panel-os, orderrestro |
| NU0004 this call is not supported yet | 6 | canvhq, pwa-rss-reader, drive-server-wip, openclockwork, scrape-dojo, nestjs-boilerplate |
| NU0007 constructor bodies are not supported yet | 6 | canvhq, pwa-rss-reader, e-invoice-eu, openclockwork, scrape-dojo, nestjs-boilerplate |
| @nestjs/swagger | 5 | wikidocs, uhq-panel-os, openclockwork, scrape-dojo, nestjs-boilerplate |
| `Res` (@nestjs/common): `…` is not supported yet | 5 | canvhq, veganify-api, e-invoice-eu, openclockwork, scrape-dojo |
| nestjs-pino | 5 | bookorbit, nest-admin, veganify-api, lemuria, drive-server-wip |
| NU0004 `…` is not a parameter or a local of this method | 5 | canvhq, e-invoice-eu, openclockwork, scrape-dojo, nestjs-boilerplate |
| NU0004 destructuring is not supported yet | 5 | canvhq, pwa-rss-reader, e-invoice-eu, openclockwork, scrape-dojo |
| NU0004 method parameters must be plain ASCII names (no defaults, rest or destructuring) here | 5 | canvhq, pwa-rss-reader, openclockwork, scrape-dojo, nestjs-boilerplate |
| NU0004 optional chaining is not supported yet | 5 | canvhq, veganify-api, openclockwork, scrape-dojo, nestjs-boilerplate |
| NU0007 class inheritance is not supported yet | 5 | canvhq, e-invoice-eu, openclockwork, scrape-dojo, nestjs-boilerplate |
| `Req` (@nestjs/common): `…` is not supported yet | 4 | canvhq, veganify-api, openclockwork, scrape-dojo |
| bootstrap: `app.get()` of a provider (ConfigService, Logger) | 4 | invoicerr, idenplane, currencyinfo, uhq-panel-os |
| bootstrap: `app.useStaticAssets()` | 4 | idenplane, nest-admin, uhq-panel-os, orderrestro |
| bootstrap: listen port (or host) from configuration or a variable | 4 | nest-admin, currencyinfo, siftgate, drive-server-wip |
| bootstrap: own signal and shutdown handling | 4 | invoicerr, idenplane, siftgate, uhq-panel-os |
| @nestjs/jwt | 3 | openclockwork, scrape-dojo, nestjs-boilerplate |
| @nestjs/passport | 3 | openclockwork, scrape-dojo, nestjs-boilerplate |
| bootstrap: `app.enableVersioning()` | 3 | swetrix, idenplane, nestjs-boilerplate |
| NU0002 only a single string literal path is supported yet | 3 | canvhq, veganify-api, nestjs-boilerplate |
| NU0003 `…` is not supported yet | 3 | canvhq, openclockwork, scrape-dojo |
| NU0004 `…` is not supported yet | 3 | pwa-rss-reader, openclockwork, scrape-dojo |
| NU0004 `…` is supported for classes of this application only | 3 | canvhq, openclockwork, scrape-dojo |
| NU0004 functions are supported only as the callback of `…`, `…`, `…` and `…` | 3 | canvhq, veganify-api, openclockwork |
| NU0004 spread elements and holes in arrays are not supported yet | 3 | canvhq, openclockwork, scrape-dojo |
| NU0004 this expression is not supported yet | 3 | canvhq, openclockwork, scrape-dojo |
| NU0007 `…` methods are not supported yet | 3 | canvhq, e-invoice-eu, scrape-dojo |
| NU0010 `…` is not supported yet: nest-ultrafast does not validate the environment | 3 | canvhq, pwa-rss-reader, e-invoice-eu |
| @nestjs/config: `…` of @nestjs/config at the top level of a file is not supported yet | 2 | swetrix, goat-it-api |
| @nestjs/schedule | 2 | canvhq, pwa-rss-reader |
| @nestjs/typeorm | 2 | pwa-rss-reader, scrape-dojo |
| `APP_FILTER` (@nestjs/core): `…` providers are not supported yet | 2 | pwa-rss-reader, scrape-dojo |
| `ParseUUIDPipe` (@nestjs/common): `…` is not supported yet | 2 | pwa-rss-reader, openclockwork |
| `Sse` (@nestjs/common): `…` is not supported yet | 2 | canvhq, scrape-dojo |
| `Subject` (rxjs): `…` is supported for classes of this application only | 2 | canvhq, scrape-dojo |

#### Blockers the drop-in check reported before and no longer reports: 14

| Blocker | apps | which |
| --- | --- | --- |
| TypeScript 6 rejects the tsconfig (TS5101) | 19 | invoicerr, hoppscotch, tooljet, abc-user-feedback, ever-traduora, dyrectorio, siftgate, corvo-nfse, wikidocs, libre-closet, uhq-panel-os, orderrestro, openathlete, daily-hot-api, vela-server, drive-server-wip, ratingo, multiwa, scrape-dojo |
| entry file: `bootstrap()` called in another form (`.catch()`, `.then()`, imported, top-level await) | 8 | bookorbit, idenplane, mdm-api, nest-admin, report-daily, currencyinfo, lemuria, dx-desk |
| TypeScript 6 rejects the tsconfig (TS5011) | 8 | dyrectorio, siftgate, libre-closet, uhq-panel-os, openathlete, daily-hot-api, drive-server-wip, nestjs-boilerplate |
| TypeScript errors only under nest-ultrafast's TypeScript 6 (the app's own TypeScript passes) | 8 | invoicerr, ever-traduora, uhq-panel-os, orderrestro, drive-server-wip, multiwa, scrape-dojo, nestjs-boilerplate |
| bootstrap: listen port (or host) from configuration or a variable | 6 | bloom-backend, kan, canvhq, veganify-api, pwa-rss-reader, e-invoice-eu |
| bootstrap: `app.get()` of a provider (ConfigService, Logger) | 5 | bloom-backend, canvhq, veganify-api, pwa-rss-reader, e-invoice-eu |
| entry file: statements besides `bootstrap()` (imports for side effects aside) | 5 | bookorbit, mdm-api, currencyinfo, lemuria, dx-desk |
| TypeScript 6 rejects the tsconfig (TS5107) | 5 | twenty, hoppscotch, tooljet, libre-closet, multiwa |
| bootstrap: CORS with options | 2 | bloom-backend, kan |
| project layout: the entry file is not where nest-cli.json and tsconfig put it (Nx, monorepo, entryFile) | 2 | goat-it-api, ghostfolio |
| TS5069: the frontend sets `composite: false` but keeps `declarationMap` (a nest-ultrafast bug) | 2 | shipkeep, openclockwork |
| NU0004 this call is not supported yet | 1 | bloom-backend |
| project layout: no tsconfig.json in the app directory | 1 | swetrix |
| TypeScript 6 rejects the tsconfig (TS2593) | 1 | corvo-nfse |

#### Where the drop-in check stops

| first stop | Nest 12 apps | upgraded apps |
| --- | --- | --- |
| install failed | 1 | 0 |
| NU0000, the app's own tsc fails too | 2 | 10 |
| NU0000, the app's own tsc passes | 0 | 1 |
| main.ts diagnostics only (NU0006, NU0010) | 13 | 8 |
| module diagnostics | 4 | 3 |

The check stops at NU0000 on 13 apps (2 Nest 12, 11 upgraded). The app's own TypeScript (`tsc --noEmit` on the tsconfig `nest build` uses, after the bump for upgraded apps) passes on 1 of them (dyrectorio) and fails on 12. Their own TypeScript versions: 5.8.3 1, 5.9.3 10, 6.0.2 1, 6.0.3 1. TypeScript installed by all measured apps: 5.x 24, 6.x 16, 7.x 1.

#### Apps

| App | Nest | upgraded | adapter | size | own TS | nest build | status | where it stopped before (drop-in) | where it stops now | known blockers: packages / features / version |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [immich](https://github.com/immich-app/immich/tree/a24ee80125fa0450527b52065fc80d4c57e82e19) | 12 |  | express | L | 6.0.2 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 69 / 0 / 1 |
| [twenty](https://github.com/twentyhq/twenty/tree/68df7f825b41540ac5f205722f3814405563ccb5) | 12 |  | express | XL | 5.9.3 fails | swc, no type check | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 136 / 0 / 1 |
| [bookorbit](https://github.com/bookorbit/bookorbit/tree/db95b854e2d430ec2ff020acc834b2b98193466f) | 12 |  | fastify | XL | 6.0.3 | swc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 41 / 4 / 0 |
| [swetrix](https://github.com/Swetrix/swetrix/tree/a9c96899f208afe53fb8d855813d06971bd7a7d4) | 12 |  | express | L | 6.0.3 | - | unsupported | NU0008: project layout | main.ts diagnostics only (NU0006, NU0010) | 33 / 4 / 0 |
| [invoicerr](https://github.com/invoicerr-app/invoicerr/tree/592a3dbb498f0a4d69c39d173209c9b51ac19730) | 12 |  | express | XL | 5.9.3 | tsc | unsupported | NU0000, the app's own tsc passes | main.ts diagnostics only (NU0006, NU0010) | 39 / 3 / 0 |
| [idenplane](https://github.com/idenplane/idenplane/tree/a5a8f16ed1b900f52bb54bfb68534de75231363e) | 12 |  | express | XL | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 30 / 9 / 0 |
| [shipkeep](https://github.com/shipkeepdev/shipkeep/tree/4faf72d08ea44c99e8a6c1dc4f4ec2148e25ceca) | 12 |  | express | L | 6.0.3 | - | unsupported | NU0000, the app's own tsc passes | main.ts diagnostics only (NU0006, NU0010) | 27 / 1 / 0 |
| [competition-factory-server](https://github.com/CourtHive/competition-factory-server/tree/7005064245fb3415f8bcb9793dae0a2500eb73ba) | 12 |  | express | L | - | tsc | install_error | install failed | install failed | 0 / 0 / 1 |
| [goat-it-api](https://github.com/antoinezanardi/goat-it-api/tree/c25ee7badf3a00540a8fd1e5192e10d246b833fc) | 12 |  | fastify | M | 6.0.3 | - | unsupported | NU0008: project layout | main.ts diagnostics only (NU0006, NU0010) | 11 / 2 / 0 |
| [mdm-api](https://github.com/UK-Export-Finance/mdm-api/tree/86def9e139b5c0913e5748c170efcc2c1d866d86) | 12 |  | express | M | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 13 / 1 / 0 |
| [bloom-backend](https://github.com/chaynHQ/bloom-backend/tree/5fd1bbe4a159313b976f67a4c4fc23b1c86479f1) | 12 |  | express | M | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 24 / 6 / 0 |
| [kan](https://github.com/kanbn/kan/tree/17b6689245d74b7e7b483f98f91b7e55fd7b41c4) | 12 |  | express | M | 5.9.2 | swc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 7 / 5 / 1 |
| [nest-admin](https://github.com/buqiyuan/nest-admin/tree/40be7066d14141783a952c9b24693bb428fee15f) | 12 |  | express | M | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 25 / 6 / 0 |
| [report-daily](https://github.com/daetojecactus/report-daily/tree/0f9ba7ce7b64b11ab98d958042432bacd658cd8d) | 12 |  | fastify | M | 6.0.3 | swc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 18 / 2 / 0 |
| [canvhq](https://github.com/qaribhaider/canvhq/tree/1003f17224a27a65bb997b39353468a60d1f989f) | 12 |  | express | M | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | module diagnostics | 12 / 29 / 1 |
| [currencyinfo](https://github.com/Adamant-im/currencyinfo/tree/e9cf32e21d5db6a42dea6042bb7923155c99fb54) | 12 |  | express | M | 6.0.3 | swc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 8 / 5 / 2 |
| [veganify-api](https://github.com/frontendnetwork/Veganify-API/tree/d47f67208890bce934cde94e9a9bc2378dcf84a8) | 12 |  | express | S | 7.0.2 | - | unsupported | main.ts diagnostics only (NU0006, NU0010) | module diagnostics | 8 / 17 / 0 |
| [pwa-rss-reader](https://github.com/dsyncerek/pwa-rss-reader/tree/c2126c7c900ef2c6ed68e869ec8c36b8e81698e7) | 12 |  | express | S | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | module diagnostics | 7 / 15 / 0 |
| [e-invoice-eu](https://github.com/gflohr/e-invoice-eu/tree/849848c6203b5191d45b4b09f1005dd7c6e30484) | 12 |  | express | S | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | module diagnostics | 4 / 16 / 1 |
| [lemuria](https://github.com/7185/lemuria/tree/5dc2deef38fdeca55a87354137fb4e4e0d80c583) | 12 |  | express | S | 6.0.3 | swc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 10 / 2 / 0 |
| [ghostfolio](https://github.com/ghostfolio/ghostfolio/tree/e078f713b1650ea033b684b6fba64b1a0c3578c0) | 11 | yes | express | L | 6.0.3 fails | - | unsupported | NU0008: project layout | NU0000, the app's own tsc fails too | 42 / 0 / 1 |
| [hoppscotch](https://github.com/hoppscotch/hoppscotch/tree/f690151d3f262c97305f87ddf141c6c39699b21e) | 11 | yes | express | M | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 24 / 0 / 1 |
| [tooljet](https://github.com/ToolJet/ToolJet/tree/62ca4eb4df2335f8cfd2db4bb8237c30edc8941e) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 79 / 0 / 1 |
| [abc-user-feedback](https://github.com/line/abc-user-feedback/tree/25abd1c02b4afabe894e3e66fb0fa68fb7c28697) | 11 | yes | fastify | L | 5.9.3 fails | swc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 33 / 0 / 1 |
| [ever-traduora](https://github.com/ever-co/ever-traduora/tree/70e86b5a3b28365c56109336ab19a4b557b3ded6) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | NU0000, the app's own tsc passes | main.ts diagnostics only (NU0006, NU0010) | 35 / 2 / 0 |
| [dyrectorio](https://github.com/dyrector-io/dyrectorio/tree/8e801e937088e75329575e0abdd97054fe1b697c) | 11 | yes | express | L | 5.9.3 ok | tsc | unsupported | NU0000, the app's own tsc passes | NU0000, the app's own tsc passes | 25 / 0 / 1 |
| [siftgate](https://github.com/seanbabalala/SiftGate/tree/aa0b312432bcf9e731b6c955adec906c17421037) | 11 | yes | express | XL | 5.9.3 | tsc | unsupported | NU0000, the app's own tsc passes | main.ts diagnostics only (NU0006, NU0010) | 10 / 6 / 0 |
| [corvo-nfse](https://github.com/corvo-technology/corvo-nfse/tree/f2b8b1be0e40e8abc38315cb24cc2876eb734df0) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 48 / 0 / 1 |
| [wikidocs](https://github.com/Zavy86/WikiDocs/tree/0f3f8b14328c613d1b7ac2e6bc9c745660019a3f) | 11 | yes | express | S | 5.9.3 | tsc | unsupported | NU0000, the app's own tsc passes | main.ts diagnostics only (NU0006, NU0010) | 7 / 3 / 0 |
| [libre-closet](https://github.com/Lazztech/Libre-Closet/tree/08f66dd9fe071e3b62e529d0ca4050169d31532d) | 11 | yes | fastify | M | 5.9.3 fails | swc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 25 / 0 / 1 |
| [uhq-panel-os](https://github.com/BloumeSAS/UHQ-Panel-OS/tree/0e97c621db5a511b271a429b3eef5353e018439a) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | NU0000, the app's own tsc passes | main.ts diagnostics only (NU0006, NU0010) | 18 / 7 / 0 |
| [orderrestro](https://github.com/Raktim94/orderrestro/tree/90dfac63914dd0294bc46142336639bb5d2279c9) | 11 | yes | express | L | 5.9.3 | tsc | unsupported | NU0000, the app's own tsc passes | main.ts diagnostics only (NU0006, NU0010) | 22 / 5 / 1 |
| [openathlete](https://github.com/openathleteorg/openathlete/tree/d0abed287eeb54464c56e9d70ddc08f2cb9dabc5) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 40 / 0 / 1 |
| [daily-hot-api](https://github.com/HelTi/daily-hot-api/tree/365b40c708b651e23f4079002e37d9447f0a63c5) | 11 | yes | express | L | 5.8.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 20 / 0 / 1 |
| [vela-server](https://github.com/VelaPayments/vela-server/tree/9b869afa6ccc12d8f20ad712dc0610e94cae6a15) | 11 | yes | express | S | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 11 / 0 / 1 |
| [drive-server-wip](https://github.com/internxt/drive-server-wip/tree/adc25e5c55afd33799fe91e9e37de628a77921e4) | 11 | yes | express | L | 5.9.3 | tsc | unsupported | NU0000, the app's own tsc passes | main.ts diagnostics only (NU0006, NU0010) | 44 / 5 / 0 |
| [ratingo](https://github.com/eurusik/ratingo/tree/12ad46a39a2a1a9dde99b470d097cb35255e0c70) | 11 | yes | fastify | L | 5.9.3 fails | - | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 33 / 0 / 1 |
| [multiwa](https://github.com/ribato22/MultiWA/tree/06fa9146c08c81eb7ea6264b7c732abbd78b7d63) | 11 | yes | fastify | M | 5.9.3 | tsc | unsupported | NU0000, the app's own tsc passes | main.ts diagnostics only (NU0006, NU0010) | 18 / 2 / 0 |
| [openclockwork](https://github.com/patrickschiller/openclockwork/tree/61d929564c143125fe143ad9cda76826177de097) | 11 | yes | express | M | 5.9.3 | - | unsupported | NU0000, the app's own tsc passes | module diagnostics | 9 / 35 / 1 |
| [scrape-dojo](https://github.com/Disane87/scrape-dojo/tree/cfd5e2054fc22b92ac69577669dc410233c8086c) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | NU0000, the app's own tsc passes | module diagnostics | 19 / 43 / 2 |
| [nestjs-boilerplate](https://github.com/brocoders/nestjs-boilerplate/tree/9620f159eefe38f47747d02ab162852367c5472c) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | NU0000, the app's own tsc passes | module diagnostics | 22 / 21 / 0 |
| [dx-desk](https://github.com/TLU-OpenCoreSQN/dx-desk/tree/7c2c259dcbb1859dfc530a1ad9a7f199ee0b6246) | 11 | yes | express | M | 5.9.2 | - | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 3 / 1 / 0 |

Attribution: 2260 diagnostics other than NU0000; 953 name a package (936 by the import of the symbol at the location, 17 by the message, 0 by the file), 874 point at the application's own code and 433 at nothing resolvable.

Unsupported packages each measured app imports at run time: median 22, min 3, max 136; of them `@nestjs/*`: median 5; other npm packages (not Nest integrations): median 16.

#### (a1) Official `@nestjs/*` packages: 21 packages

| Package | apps blocked | imported at run time | named by a diagnostic | of them upgraded | diagnostics |
| --- | --- | --- | --- | --- | --- |
| @nestjs/swagger | 32 | 32 | 9 | 17 | 435 |
| @nestjs/schedule | 24 | 24 | 2 | 13 | 5 |
| @nestjs/jwt | 22 | 22 | 3 | 17 | 10 |
| @nestjs/throttler | 18 | 18 | 1 | 11 | 7 |
| @nestjs/passport | 17 | 17 | 3 | 14 | 9 |
| @nestjs/websockets | 13 | 13 | 0 | 7 | 0 |
| @nestjs/typeorm | 12 | 12 | 2 | 7 | 24 |
| @nestjs/terminus | 11 | 11 | 1 | 2 | 9 |
| @nestjs/bullmq | 10 | 10 | 0 | 5 | 0 |
| @nestjs/axios | 9 | 9 | 0 | 5 | 0 |
| @nestjs/platform-fastify | 7 | 7 | 1 | 4 | 1 |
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
| nestjs-pino | 15 | 15 | 5 | 6 | 7 |
| nestjs-cls | 6 | 6 | 0 | 2 | 0 |
| @sentry/nestjs | 5 | 5 | 0 | 3 | 0 |
| @nestjs-modules/mailer | 4 | 4 | 0 | 2 | 0 |
| nestjs-zod | 4 | 4 | 0 | 1 | 0 |
| nestjs-i18n | 3 | 3 | 1 | 2 | 4 |
| @nest-lab/throttler-storage-redis | 3 | 3 | 0 | 2 | 0 |
| @opentelemetry/instrumentation-nestjs-core | 3 | 3 | 0 | 2 | 0 |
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
| dotenv | 14 | 14 | 2 | 9 | 2 |
| @aws-sdk/client-s3 | 14 | 14 | 0 | 9 | 0 |
| ioredis | 14 | 14 | 0 | 7 | 0 |
| typeorm | 12 | 12 | 2 | 7 | 83 |
| bcrypt | 12 | 12 | 2 | 9 | 4 |
| uuid | 11 | 11 | 0 | 7 | 0 |
| @prisma/client | 10 | 10 | 1 | 7 | 8 |
| axios | 9 | 9 | 0 | 5 | 0 |
| handlebars | 9 | 9 | 0 | 6 | 0 |
| pg | 9 | 9 | 0 | 4 | 0 |
| cookie-parser | 8 | 8 | 0 | 4 | 0 |
| js-yaml | 7 | 7 | 2 | 3 | 2 |
| bcryptjs | 7 | 7 | 1 | 5 | 1 |
| qrcode | 7 | 7 | 1 | 5 | 1 |
| @aws-sdk/s3-request-presigner | 7 | 7 | 0 | 5 | 0 |
| bullmq | 7 | 7 | 0 | 4 | 0 |
| jose | 7 | 7 | 0 | 3 | 0 |
| jsonwebtoken | 7 | 7 | 0 | 5 | 0 |
| google-auth-library | 6 | 6 | 1 | 3 | 1 |
| @opentelemetry/api | 6 | 6 | 0 | 4 | 0 |
| @opentelemetry/resources | 6 | 6 | 0 | 4 | 0 |
| @prisma/adapter-pg | 6 | 6 | 0 | 2 | 0 |
| argon2 | 6 | 6 | 0 | 4 | 0 |
| compression | 6 | 6 | 0 | 2 | 0 |
| cron | 6 | 6 | 0 | 4 | 0 |
| lodash | 6 | 6 | 0 | 3 | 0 |
| multer | 6 | 6 | 0 | 2 | 0 |
| stripe | 6 | 6 | 0 | 4 | 0 |
| undici | 6 | 6 | 0 | 4 | 0 |
| ws | 6 | 6 | 0 | 3 | 0 |
| otplib | 5 | 5 | 1 | 2 | 3 |
| ms | 5 | 5 | 1 | 2 | 1 |
| @aws-sdk/lib-storage | 5 | 5 | 0 | 2 | 0 |
| @fastify/multipart | 5 | 5 | 0 | 4 | 0 |
| @opentelemetry/sdk-metrics | 5 | 5 | 0 | 3 | 0 |
| archiver | 5 | 5 | 0 | 2 | 0 |

41 of 41 measured apps import at least one such npm package at run time; 410 different ones in total.

#### (b) Core features: 101 blockers

| Blocker | apps blocked | of them upgraded | diagnostics | apps |
| --- | --- | --- | --- | --- |
| bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 25 | 11 | 166 | bookorbit, swetrix, invoicerr, idenplane, goat-it-api, mdm-api, bloom-backend, kan, nest-admin, canvhq, currencyinfo, veganify-api, e-invoice-eu, lemuria, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, multiwa, openclockwork, scrape-dojo, nestjs-boilerplate, dx-desk |
| bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance) | 12 | 6 | 40 | swetrix, idenplane, bloom-backend, kan, currencyinfo, pwa-rss-reader, siftgate, uhq-panel-os, orderrestro, drive-server-wip, scrape-dojo, nestjs-boilerplate |
| entry file: statements besides `bootstrap()` (imports for side effects aside) | 10 | 6 | 14 | idenplane, shipkeep, nest-admin, report-daily, ever-traduora, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, multiwa |
| NU0004 this call is not supported yet | 9 | 4 | 367 | kan, canvhq, veganify-api, pwa-rss-reader, e-invoice-eu, drive-server-wip, openclockwork, scrape-dojo, nestjs-boilerplate |
| bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger) | 8 | 4 | 9 | bookorbit, bloom-backend, kan, nest-admin, siftgate, wikidocs, uhq-panel-os, orderrestro |
| NU0004 `…` statements are not supported yet | 7 | 3 | 85 | canvhq, veganify-api, pwa-rss-reader, e-invoice-eu, openclockwork, scrape-dojo, nestjs-boilerplate |
| `Logger` (@nestjs/common): `…` is supported for classes of this application only | 6 | 2 | 55 | canvhq, veganify-api, pwa-rss-reader, e-invoice-eu, openclockwork, scrape-dojo |
| NU0007 constructor bodies are not supported yet | 6 | 3 | 28 | canvhq, pwa-rss-reader, e-invoice-eu, openclockwork, scrape-dojo, nestjs-boilerplate |
| NU0004 method parameters must be plain ASCII names (no defaults, rest or destructuring) here | 5 | 3 | 43 | canvhq, pwa-rss-reader, openclockwork, scrape-dojo, nestjs-boilerplate |
| `Res` (@nestjs/common): `…` is not supported yet | 5 | 2 | 42 | canvhq, veganify-api, e-invoice-eu, openclockwork, scrape-dojo |
| NU0004 `…` is not a parameter or a local of this method | 5 | 3 | 20 | canvhq, e-invoice-eu, openclockwork, scrape-dojo, nestjs-boilerplate |
| NU0004 optional chaining is not supported yet | 5 | 3 | 19 | canvhq, veganify-api, openclockwork, scrape-dojo, nestjs-boilerplate |
| NU0004 destructuring is not supported yet | 5 | 2 | 18 | canvhq, pwa-rss-reader, e-invoice-eu, openclockwork, scrape-dojo |
| NU0007 class inheritance is not supported yet | 5 | 3 | 14 | canvhq, e-invoice-eu, openclockwork, scrape-dojo, nestjs-boilerplate |
| `Req` (@nestjs/common): `…` is not supported yet | 4 | 2 | 9 | canvhq, veganify-api, openclockwork, scrape-dojo |
| bootstrap: own signal and shutdown handling | 4 | 2 | 7 | invoicerr, idenplane, siftgate, uhq-panel-os |
| @nestjs/config: `…` of @nestjs/config at the top level of a file is not supported yet | 4 | 0 | 6 | swetrix, goat-it-api, bloom-backend, report-daily |
| bootstrap: `app.get()` of a provider (ConfigService, Logger) | 4 | 1 | 6 | invoicerr, idenplane, currencyinfo, uhq-panel-os |
| bootstrap: `app.useStaticAssets()` | 4 | 2 | 5 | idenplane, nest-admin, uhq-panel-os, orderrestro |
| bootstrap: listen port (or host) from configuration or a variable | 4 | 2 | 5 | nest-admin, currencyinfo, siftgate, drive-server-wip |
| NU0003 `…` is not supported yet | 3 | 2 | 193 | canvhq, openclockwork, scrape-dojo |
| NU0004 functions are supported only as the callback of `…`, `…`, `…` and `…` | 3 | 1 | 54 | canvhq, veganify-api, openclockwork |
| NU0004 `…` is supported for classes of this application only | 3 | 2 | 48 | canvhq, openclockwork, scrape-dojo |
| NU0004 this expression is not supported yet | 3 | 2 | 19 | canvhq, openclockwork, scrape-dojo |
| NU0007 `…` methods are not supported yet | 3 | 1 | 13 | canvhq, e-invoice-eu, scrape-dojo |
| NU0002 only a single string literal path is supported yet | 3 | 1 | 7 | canvhq, veganify-api, nestjs-boilerplate |
| bootstrap: global enhancers with constructor arguments | 3 | 0 | 4 | bookorbit, idenplane, bloom-backend |
| bootstrap: `app.enableVersioning()` | 3 | 1 | 3 | swetrix, idenplane, nestjs-boilerplate |
| bootstrap: `app.useLogger()` | 3 | 1 | 3 | bloom-backend, currencyinfo, scrape-dojo |
| NU0004 `…` is not supported yet | 3 | 2 | 3 | pwa-rss-reader, openclockwork, scrape-dojo |
| NU0004 spread elements and holes in arrays are not supported yet | 3 | 2 | 3 | canvhq, openclockwork, scrape-dojo |
| NU0010 `…` is not supported yet: nest-ultrafast does not validate the environment | 3 | 0 | 3 | canvhq, pwa-rss-reader, e-invoice-eu |
| `ParseUUIDPipe` (@nestjs/common): `…` is not supported yet | 2 | 1 | 101 | pwa-rss-reader, openclockwork |
| NU0004 `…` is not an HttpException of @nestjs/common | 2 | 1 | 11 | veganify-api, scrape-dojo |
| NU0004 `…` is an injected provider: only its methods can be called (`…`) | 2 | 2 | 8 | openclockwork, scrape-dojo |
| NU0004 `…` is not a field of `…` | 2 | 2 | 4 | openclockwork, scrape-dojo |
| NU0007 module classes with members other than static methods are not supported yet | 2 | 1 | 4 | veganify-api, scrape-dojo |
| NU0007 only fields, methods and a constructor are supported in classes yet | 2 | 2 | 4 | openclockwork, scrape-dojo |
| NU0003 default parameter values are not supported yet | 2 | 1 | 3 | veganify-api, scrape-dojo |
| NU0004 the `…` operator is not supported yet | 2 | 2 | 3 | openclockwork, scrape-dojo |
| `APP_FILTER` (@nestjs/core): `…` providers are not supported yet | 2 | 1 | 2 | pwa-rss-reader, scrape-dojo |
| `Sse` (@nestjs/common): `…` is not supported yet | 2 | 1 | 2 | canvhq, scrape-dojo |
| `Subject` (rxjs): `…` is supported for classes of this application only | 2 | 1 | 2 | canvhq, scrape-dojo |
| bootstrap: another HTTP adapter (Fastify, a custom adapter) | 2 | 1 | 2 | lemuria, siftgate |
| bootstrap: global prefix from a variable | 2 | 1 | 2 | nest-admin, nestjs-boilerplate |
| NU0004 only `…` is supported yet | 2 | 2 | 2 | openclockwork, nestjs-boilerplate |
| NU0004 this promise must be awaited or returned here | 2 | 2 | 2 | openclockwork, scrape-dojo |
| custom decorators of the application | 1 | 1 | 52 | openclockwork |
| `SerializeOptions` (@nestjs/common): `…` is not supported yet | 1 | 1 | 11 | nestjs-boilerplate |
| NU0007 `…` fields are not supported yet | 1 | 1 | 8 | scrape-dojo |
| `Request` (@nestjs/common): `…` is not supported yet | 1 | 1 | 5 | nestjs-boilerplate |
| NU0005 `…` entries must be classes declared in this application | 1 | 1 | 5 | nestjs-boilerplate |
| NU0007 constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here | 1 | 1 | 4 | scrape-dojo |
| `ConflictException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 0 | 3 | canvhq |
| `HttpException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 1 | 3 | openclockwork |
| NU0003 options of `…` are not supported yet | 1 | 1 | 3 | openclockwork |
| NU0004 `…` is inherited from a JavaScript prototype; reading it is not supported | 1 | 1 | 3 | scrape-dojo |
| NU0004 only constant keys are supported in `…` yet | 1 | 1 | 3 | scrape-dojo |
| NU0005 this token is not supported yet | 1 | 1 | 3 | nestjs-boilerplate |
| `FileFieldsInterceptor` (@nestjs/platform-express): this interceptor is not supported yet | 1 | 0 | 2 | e-invoice-eu |
| `forwardRef` (@nestjs/common): `…` are not supported yet | 1 | 1 | 2 | scrape-dojo |
| `HttpStatus` (@nestjs/common): `…` is not a parameter or a local of this method | 1 | 1 | 2 | nestjs-boilerplate |
| `Logger` (@nestjs/common): `…` entries must be classes declared in this application | 1 | 0 | 2 | e-invoice-eu |
| `Logger` (@nestjs/common): injecting `…` from a package is not supported yet | 1 | 0 | 2 | e-invoice-eu |
| `UploadedFiles` (@nestjs/common): `…` is not supported yet | 1 | 0 | 2 | e-invoice-eu |
| bootstrap: microservices | 1 | 0 | 2 | kan |
| class-transformer: `…` cannot validate `…` yet: it has `…` | 1 | 0 | 2 | pwa-rss-reader |
| NU0001 `…` options (scopes) are not supported yet | 1 | 1 | 2 | scrape-dojo |
| NU0002 wildcards, optional parts and parameters inside a segment are not supported yet | 1 | 0 | 2 | veganify-api |
| NU0003 `…` cannot validate `…` yet: it has class inheritance | 1 | 0 | 2 | pwa-rss-reader |
| NU0003 `…` is inherited from a JavaScript prototype; reading it is not supported | 1 | 0 | 2 | canvhq |
| NU0004 `…` is async: its promise must be awaited or returned here | 1 | 1 | 2 | openclockwork |
| @nestjs/config: `…` entries must be classes declared in this application | 1 | 0 | 1 | veganify-api |
| @nestjs/config: constructor bodies are not supported yet | 1 | 1 | 1 | openclockwork |
| @nestjs/config: injecting `…` of @nestjs/config is not supported yet | 1 | 0 | 1 | bookorbit |
| @nestjs/serve-static: `…` of @nestjs/serve-static is not supported yet | 1 | 0 | 1 | canvhq |
| `All` (@nestjs/common): `…` is not supported yet | 1 | 0 | 1 | canvhq |
| `Delete` (@nestjs/common): a handler may have only one route decorator | 1 | 0 | 1 | veganify-api |
| `DiscoveryModule` (@nestjs/core): `…` entries must be classes declared in this application | 1 | 0 | 1 | canvhq |
| `FileInterceptor` (@nestjs/platform-express): this interceptor is not supported yet | 1 | 1 | 1 | openclockwork |
| `Logger` (@nestjs/common): this call is not supported yet | 1 | 1 | 1 | scrape-dojo |
| `mergeMap` (rxjs): only the RxJS operators `…` and `…` are supported yet | 1 | 1 | 1 | nestjs-boilerplate |
| `MulterModule` (@nestjs/platform-express): dynamic modules of packages are not supported yet (`…`) | 1 | 0 | 1 | e-invoice-eu |
| `Observable` (rxjs): an Observable is supported only as the value `…` returns: `…`, optionally with `…` | 1 | 1 | 1 | scrape-dojo |
| `Options` (@nestjs/common): `…` is not supported yet | 1 | 0 | 1 | veganify-api |
| `Reflector` (@nestjs/core): this call is not supported yet | 1 | 1 | 1 | openclockwork |
| `UnprocessableEntityException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 1 | 1 | nestjs-boilerplate |
| `UploadedFile` (@nestjs/common): `…` is not supported yet | 1 | 1 | 1 | openclockwork |
| bootstrap: class-validator `useContainer()` | 1 | 1 | 1 | nestjs-boilerplate |
| bootstrap: CORS with options | 1 | 0 | 1 | idenplane |
| NU0003 `…` cannot validate `…` yet: it has field initializers | 1 | 0 | 1 | pwa-rss-reader |
| NU0004 `…` and `…` can only be passed to a `…` method or read for `…` here | 1 | 0 | 1 | canvhq |
| NU0004 `…` is not supported: write `…` instead | 1 | 1 | 1 | openclockwork |
| NU0004 `…` is supported only as `…` or `…` here, a read of one variable | 1 | 1 | 1 | scrape-dojo |
| NU0004 `…` is supported only as `…` yet | 1 | 0 | 1 | veganify-api |
| NU0004 `…` takes one arrow function here | 1 | 1 | 1 | scrape-dojo |
| NU0004 an Observable is supported only as the value `…` returns: `…`, optionally with `…` | 1 | 0 | 1 | canvhq |
| NU0004 async callbacks are not supported yet | 1 | 1 | 1 | scrape-dojo |
| NU0005 `…` is not an @Injectable() class | 1 | 1 | 1 | openclockwork |
| NU0005 `…` providers are supported with one `…` or `…` yet | 1 | 1 | 1 | scrape-dojo |
| NU0005 spread elements in `…` are not supported yet | 1 | 0 | 1 | pwa-rss-reader |

#### (c) Version, TypeScript and install: 9 blockers

| Blocker | apps blocked | of them upgraded | diagnostics | apps |
| --- | --- | --- | --- | --- |
| TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump | 10 | 10 | 129 | ghostfolio, hoppscotch, tooljet, abc-user-feedback, corvo-nfse, libre-closet, openathlete, daily-hot-api, vela-server, ratingo |
| @nestjs/core: installed version outside the tested range | 4 | 0 | 4 | kan, canvhq, currencyinfo, e-invoice-eu |
| TypeScript errors that the app's own TypeScript reports too (setup incomplete here, or the app is built without a type check) | 2 | 0 | 203 | immich, twenty |
| express (as @nestjs/core loads it): installed version outside the tested range | 2 | 2 | 2 | orderrestro, scrape-dojo |
| @nestjs/config: installed version outside the tested range | 1 | 0 | 1 | currencyinfo |
| class-validator (as @nestjs/common loads it): installed version outside the tested range | 1 | 1 | 1 | scrape-dojo |
| rxjs (as @nestjs/core loads it): installed version outside the tested range | 1 | 1 | 1 | openclockwork |
| TypeScript errors only under nest-ultrafast's TypeScript 6 (the app's own TypeScript passes) | 1 | 1 | 1 | dyrectorio |
| install failed: dependencies linked to repositories next to the author's checkout | 1 | 0 | 0 | competition-factory-server |

#### If we fixed blockers in that order: every known blocker

Before any fix: 0 apps at 0 known blockers, 0 at most 1, 0 at most 3 (of 41 measured).

| fixed (in order of apps blocked) | last one added | apps at 0 | at most 1 | at most 3 |
| --- | --- | --- | --- | --- |
| 1 | @nestjs/swagger | 0 | 0 | 0 |
| 2 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 0 | 0 | 1 |
| 3 | @nestjs/schedule | 0 | 0 | 1 |
| 4 | @nestjs/jwt | 0 | 0 | 1 |
| 5 | @nestjs/throttler | 0 | 0 | 1 |
| 6 | @nestjs/passport | 0 | 0 | 1 |
| 7 | passport-jwt | 0 | 0 | 1 |
| 8 | zod | 0 | 0 | 1 |
| 9 | helmet | 0 | 0 | 1 |
| 10 | nestjs-pino | 0 | 0 | 1 |
| 11 | nodemailer | 0 | 0 | 1 |
| 12 | dotenv | 0 | 0 | 1 |
| 13 | @aws-sdk/client-s3 | 0 | 0 | 1 |
| 14 | ioredis | 0 | 0 | 1 |
| 15 | @nestjs/websockets | 0 | 0 | 1 |
| 20 | @nestjs/terminus | 0 | 0 | 1 |
| 30 | pg | 0 | 0 | 1 |
| 50 | cron | 0 | 1 | 3 |
| 75 | `Req` (@nestjs/common): `…` is not supported yet | 0 | 1 | 5 |
| 100 | NU0007 `…` methods are not supported yet | 1 | 3 | 8 |
| 150 | rss-parser | 3 | 5 | 12 |
| 200 | protobufjs | 4 | 8 | 13 |
| 300 | @fastify/static | 7 | 15 | 20 |
| 400 | email-reply-parser | 10 | 19 | 26 |
| 564 | yup | 41 | 41 | 41 |

#### The same, if application code could call any npm package (the (a3) packages gone)

Before any fix: 0 apps at 0 known blockers, 1 at most 1, 1 at most 3 (of 41 measured).

| fixed (in order of apps blocked) | last one added | apps at 0 | at most 1 | at most 3 |
| --- | --- | --- | --- | --- |
| 1 | @nestjs/swagger | 0 | 1 | 3 |
| 2 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 1 | 1 | 3 |
| 3 | @nestjs/schedule | 1 | 1 | 4 |
| 4 | @nestjs/jwt | 1 | 1 | 4 |
| 5 | @nestjs/throttler | 1 | 1 | 4 |
| 6 | @nestjs/passport | 1 | 2 | 4 |
| 7 | nestjs-pino | 1 | 2 | 5 |
| 8 | @nestjs/websockets | 1 | 2 | 5 |
| 9 | bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance) | 1 | 2 | 5 |
| 10 | @nestjs/typeorm | 1 | 2 | 6 |
| 11 | @nestjs/terminus | 1 | 3 | 6 |
| 12 | TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump | 2 | 3 | 10 |
| 13 | entry file: statements besides `bootstrap()` (imports for side effects aside) | 2 | 5 | 12 |
| 14 | @nestjs/bullmq | 2 | 5 | 13 |
| 15 | NU0004 this call is not supported yet | 2 | 5 | 13 |
| 20 | `Logger` (@nestjs/common): `…` is supported for classes of this application only | 4 | 6 | 19 |
| 30 | @sentry/nestjs | 6 | 10 | 23 |
| 50 | bootstrap: `app.useLogger()` | 10 | 20 | 30 |
| 75 | @bull-board/nestjs | 15 | 23 | 33 |
| 100 | `Logger` (@nestjs/common): injecting `…` from a package is not supported yet | 20 | 31 | 36 |
| 150 | @thallesp/nestjs-better-auth | 38 | 41 | 41 |
| 154 | nestjs-typeorm-paginate | 41 | 41 | 41 |

#### The closest apps

| App | known blockers | which |
| --- | --- | --- |
| dx-desk | 4 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); jose; pdfkit; pg |
| wikidocs | 10 | entry file: statements besides `bootstrap()` (imports for side effects aside); bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger); @nestjs/swagger; @nestjs/jwt; @nestjs/schedule; date-fns; gray-matter; ip; unzipper |
| lemuria | 12 | bootstrap: another HTTP adapter (Fastify, a custom adapter); nestjs-pino; bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); @nestjs/axios; @nestjs/jwt; @nestjs/platform-node; @nestjs/platform-ws; @nestjs/terminus; @nestjs/websockets; better-sqlite3; drizzle-orm; ws |
| vela-server | 12 | TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump; @nestjs/passport; @nestjs/swagger; @nestjs/throttler; @prisma/client; @simplewebauthn/server; @stellar/stellar-sdk; compression; helmet; joi; jsonwebtoken; passport-jwt |
| goat-it-api | 13 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); @nestjs/config: `…` of @nestjs/config at the top level of a file is not supported yet; @nestjs/mongoose; @nestjs/platform-fastify; @nestjs/swagger; @nestjs/terminus; @nestjs/throttler; @sentry/nestjs; mongoose; nestjs-pino; nestjs-zod; radashi; zod |
| kan | 13 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); @nestjs/core: installed version outside the tested range; bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger); bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance); bootstrap: microservices; NU0004 this call is not supported yet; @nestjs/microservices; @nestjs/swagger; @rekog/mcp-nest; drizzle-orm; nestjs-zod; rate-limiter-flexible; zod |
| mdm-api | 14 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); @nestjs/axios; @nestjs/passport; @nestjs/swagger; @nestjs/terminus; @nestjs/typeorm; axios; compression; dotenv; express-basic-auth; lodash; nestjs-pino; notifications-node-client; typeorm |
| currencyinfo | 15 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); @nestjs/core: installed version outside the tested range; @nestjs/config: installed version outside the tested range; bootstrap: `app.useLogger()`; bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance); bootstrap: listen port (or host) from configuration or a variable; bootstrap: `app.get()` of a provider (ConfigService, Logger); @nestjs/mongoose; @nestjs/schedule; adamant-api; axios; chalk; json5; ms; zod |

#### The Nest 11 → 12 bump

22 upgraded apps, 307 version rewrites in 29 files; packages without a Nest 12 release (kept at their version): none.

| | upgraded apps | Nest 12 apps |
| --- | --- | --- |
| installed | 22 / 22 | 19 / 20 |
| needed an install fallback | 13 | 2 |
| of them npm `--legacy-peer-deps` | 11 | 0 |
| of them the engines.node check off | 4 | 1 |
| a direct dependency's peer range excludes the installed Nest or TypeScript | 20 | 7 |
| own TypeScript fails (after the bump for upgraded apps) | 10 | 2 |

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
