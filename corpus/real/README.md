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
node corpus/real/run.mjs                 # every app (5-6 min with checkouts and installs cached;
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

**No real app builds yet: 0 of 42.** This measurement is at nest-ultrafast `74bf5e1` (after
M12: JavaScript standard library calls and Node built-ins), on 2026-12-16 at 04:07 KST
(`results.json` records the UTC date, 2026-12-15) with Node.js v26.13.0 on darwin arm64
(Apple M5, 32 GB); the full `node corpus/real/run.mjs` took 4 minutes 24 seconds with
checkouts and installs cached (check and build only, no port bound). 41 apps
were measured (one could not be installed from its repository,
see above); every one stops at `check` with located diagnostics, all from the frontend: no
app got as far as the wiring check (NU0009) or the lowering (NU0011). So none was built in
engine or native mode, and none was compared with real Nest (the three apps that start
without services, e-invoice-eu, lemuria and wikidocs, do not pass the check either).

### M12 (JavaScript standard library): before → after

Before: `results.json` measured at `db01ad0` (the M11 file, committed at `6ddc6c5`, which is
`analyze.mjs`'s `BASELINE` now; the 0.5.0 release has the same file). After: this measurement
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
after" table below now compares `74bf5e1` with `db01ad0`, the M12 round):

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
  integrations); everything else. ORMs and other npm packages (`typeorm`, `@prisma/client`,
  `bcrypt`) fall in the last group.
- How diagnostics were attributed to packages is in the "Attribution" line under the Apps
  table. A diagnostic that names no package (the application's own code, statements in
  `main.ts`) is grouped as a core feature by code and message.
- "Where it stops" is read from the diagnostics: the frontend reads the modules whenever
  `main.ts` names the root module, so an app counted as "main.ts diagnostics only" may have
  had its modules read without a diagnostic; module diagnostics count only outside the
  files the bootstrap is read from.

### Tables

The tables are generated from `results.json` by `node corpus/real/analyze.mjs --write`; the
"before" columns come from `results.json` at `6ddc6c5` (the `db01ad0` measurement), read
with `git show`.
"own TS" is the app's installed TypeScript, with `ok`/`fails` where its own `tsc` ran (only
where the check stopped at NU0000). "nest build" is the builder in the app's
`nest-cli.json` (`-`: none in the app directory). "known blockers" counts distinct
blockers per group.

<!-- analysis:start (generated by node corpus/real/analyze.mjs --write) -->
Measured 2026-12-15 on darwin arm64, Apple M5, 32 GB, Node.js v26.13.0, nest-ultrafast `74bf5e19d2cc`; Nest 12 bump target `12.6.3`.

#### Status

| | apps | drop-in check |
| --- | --- | --- |
| Nest 12, as-is | 20 | install_error 1, unsupported 19 |
| Nest 11, upgraded | 22 | unsupported 22 |
| all | 42 | install_error 1, unsupported 41 |

#### Before → after

Before: `results.json` at 6ddc6c5 (measured 2026-12-15 at nest-ultrafast `db01ad0`). After: this measurement (`74bf5e1`). Both the drop-in check. Apps counted; NU0006 diagnostics counted.

| | before | after |
| --- | --- | --- |
| where it stops: install failed | 1 | 1 |
| where it stops: NU0000, the app's own tsc fails too | 12 | 12 |
| where it stops: NU0000, the app's own tsc passes | 1 | 1 |
| where it stops: main.ts diagnostics only (NU0006, NU0010) | 21 | 21 |
| where it stops: module diagnostics | 7 | 7 |
| apps with NU0000 | 13 | 13 |
| of them the app's own tsc passes | 1 | 1 |
| apps with main.ts diagnostics (NU0006) | 28 | 28 |
| NU0006 diagnostics | 301 | 301 |
| apps with module diagnostics (the modules were read) | 7 | 7 |
| apps past the frontend (wiring, lowering, check passes) | 0 | 0 |
| builds | 0 | 0 |

#### Blockers diagnosed now that the drop-in check did not report before: 14

What the fixes uncovered (behind diagnostics that hid the rest of a method, route or file), and new or more precise messages for the same code.

| Blocker | apps | which |
| --- | --- | --- |
| NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) | 4 | canvhq, veganify-api, openclockwork, scrape-dojo |
| NU0004 `…` is not supported: its result depends on ICU locale data (collation, CLDR), which nest-ultrafast does not reproduce | 2 | openclockwork, scrape-dojo |
| NU0004 `…` is supported on strings, numbers and booleans only yet; this receiver may be an object | 2 | veganify-api, scrape-dojo |
| NU0004 `…` takes one arrow function here | 2 | openclockwork, nestjs-boilerplate |
| NU0004 only constant keys are supported in `…` yet | 2 | pwa-rss-reader, openclockwork |
| NU0004 regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `…` yet | 2 | canvhq, veganify-api |
| `randomStringGenerator` (@nestjs/common): this call is not supported yet | 1 | nestjs-boilerplate |
| NU0004 `…` can only be used for calling its methods as a statement (`…`) here | 1 | veganify-api |
| NU0004 `…` is not supported yet | 1 | canvhq |
| NU0004 `…` is not supported: it takes a regular expression, and nest-ultrafast has no engine with V8's `…` semantics yet | 1 | scrape-dojo |
| NU0004 `…` is supported only as `…` yet | 1 | scrape-dojo |
| NU0004 iterating a value of type `…` is not supported yet: only arrays, strings, `…`s, `…`s and their iterators are | 1 | openclockwork |
| NU0004 the `…` operator is not supported yet | 1 | openclockwork |
| NU0004 this promise must be awaited or returned here | 1 | veganify-api |

#### Blockers the drop-in check reported before and no longer reports: 6

| Blocker | apps | which |
| --- | --- | --- |
| NU0004 `…` is supported for classes of this application only | 3 | canvhq, openclockwork, nestjs-boilerplate |
| NU0004 functions are supported only as the callback of `…`, `…`, `…` and `…` | 3 | canvhq, veganify-api, openclockwork |
| @nestjs/config: this call is not supported yet | 2 | openclockwork, scrape-dojo |
| NU0004 iterating a value of type `…` is not supported yet: only arrays and strings are | 2 | openclockwork, scrape-dojo |
| NU0004 `…` is not a parameter or a local of this method | 1 | openclockwork |
| NU0004 `…` is not supported yet | 1 | pwa-rss-reader |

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
| [immich](https://github.com/immich-app/immich/tree/a24ee80125fa0450527b52065fc80d4c57e82e19) | 12 |  | express | L | 6.0.2 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 67 / 0 / 1 |
| [twenty](https://github.com/twentyhq/twenty/tree/68df7f825b41540ac5f205722f3814405563ccb5) | 12 |  | express | XL | 5.9.3 fails | swc, no type check | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 133 / 0 / 1 |
| [bookorbit](https://github.com/bookorbit/bookorbit/tree/db95b854e2d430ec2ff020acc834b2b98193466f) | 12 |  | fastify | XL | 6.0.3 | swc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 37 / 4 / 0 |
| [swetrix](https://github.com/Swetrix/swetrix/tree/a9c96899f208afe53fb8d855813d06971bd7a7d4) | 12 |  | express | L | 6.0.3 | - | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 29 / 4 / 0 |
| [invoicerr](https://github.com/invoicerr-app/invoicerr/tree/592a3dbb498f0a4d69c39d173209c9b51ac19730) | 12 |  | express | XL | 5.9.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 38 / 4 / 1 |
| [idenplane](https://github.com/idenplane/idenplane/tree/a5a8f16ed1b900f52bb54bfb68534de75231363e) | 12 |  | express | XL | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 29 / 10 / 0 |
| [shipkeep](https://github.com/shipkeepdev/shipkeep/tree/4faf72d08ea44c99e8a6c1dc4f4ec2148e25ceca) | 12 |  | express | L | 6.0.3 | - | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 26 / 1 / 1 |
| [competition-factory-server](https://github.com/CourtHive/competition-factory-server/tree/7005064245fb3415f8bcb9793dae0a2500eb73ba) | 12 |  | express | L | - | tsc | install_error | install failed | install failed | 0 / 0 / 1 |
| [goat-it-api](https://github.com/antoinezanardi/goat-it-api/tree/c25ee7badf3a00540a8fd1e5192e10d246b833fc) | 12 |  | fastify | M | 6.0.3 | - | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 10 / 2 / 0 |
| [mdm-api](https://github.com/UK-Export-Finance/mdm-api/tree/86def9e139b5c0913e5748c170efcc2c1d866d86) | 12 |  | express | M | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 11 / 2 / 0 |
| [bloom-backend](https://github.com/chaynHQ/bloom-backend/tree/5fd1bbe4a159313b976f67a4c4fc23b1c86479f1) | 12 |  | express | M | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 23 / 6 / 0 |
| [kan](https://github.com/kanbn/kan/tree/17b6689245d74b7e7b483f98f91b7e55fd7b41c4) | 12 |  | express | M | 5.9.2 | swc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 6 / 5 / 1 |
| [nest-admin](https://github.com/buqiyuan/nest-admin/tree/40be7066d14141783a952c9b24693bb428fee15f) | 12 |  | express | M | 6.0.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 23 / 7 / 0 |
| [report-daily](https://github.com/daetojecactus/report-daily/tree/0f9ba7ce7b64b11ab98d958042432bacd658cd8d) | 12 |  | fastify | M | 6.0.3 | swc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 18 / 2 / 0 |
| [canvhq](https://github.com/qaribhaider/canvhq/tree/1003f17224a27a65bb997b39353468a60d1f989f) | 12 |  | express | M | 6.0.3 | tsc | unsupported | module diagnostics | module diagnostics | 11 / 25 / 1 |
| [currencyinfo](https://github.com/Adamant-im/currencyinfo/tree/e9cf32e21d5db6a42dea6042bb7923155c99fb54) | 12 |  | express | M | 6.0.3 | swc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 8 / 5 / 2 |
| [veganify-api](https://github.com/frontendnetwork/Veganify-API/tree/d47f67208890bce934cde94e9a9bc2378dcf84a8) | 12 |  | express | S | 7.0.2 | - | unsupported | module diagnostics | module diagnostics | 7 / 16 / 0 |
| [pwa-rss-reader](https://github.com/dsyncerek/pwa-rss-reader/tree/c2126c7c900ef2c6ed68e869ec8c36b8e81698e7) | 12 |  | express | S | 6.0.3 | tsc | unsupported | module diagnostics | module diagnostics | 6 / 12 / 0 |
| [e-invoice-eu](https://github.com/gflohr/e-invoice-eu/tree/849848c6203b5191d45b4b09f1005dd7c6e30484) | 12 |  | express | S | 6.0.3 | tsc | unsupported | module diagnostics | module diagnostics | 3 / 13 / 2 |
| [lemuria](https://github.com/7185/lemuria/tree/5dc2deef38fdeca55a87354137fb4e4e0d80c583) | 12 |  | express | S | 6.0.3 | swc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 9 / 2 / 0 |
| [ghostfolio](https://github.com/ghostfolio/ghostfolio/tree/e078f713b1650ea033b684b6fba64b1a0c3578c0) | 11 | yes | express | L | 6.0.3 fails | - | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 38 / 0 / 1 |
| [hoppscotch](https://github.com/hoppscotch/hoppscotch/tree/f690151d3f262c97305f87ddf141c6c39699b21e) | 11 | yes | express | M | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 20 / 0 / 1 |
| [tooljet](https://github.com/ToolJet/ToolJet/tree/62ca4eb4df2335f8cfd2db4bb8237c30edc8941e) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 76 / 0 / 1 |
| [abc-user-feedback](https://github.com/line/abc-user-feedback/tree/25abd1c02b4afabe894e3e66fb0fa68fb7c28697) | 11 | yes | fastify | L | 5.9.3 fails | swc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 29 / 0 / 1 |
| [ever-traduora](https://github.com/ever-co/ever-traduora/tree/70e86b5a3b28365c56109336ab19a4b557b3ded6) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 31 / 3 / 0 |
| [dyrectorio](https://github.com/dyrector-io/dyrectorio/tree/8e801e937088e75329575e0abdd97054fe1b697c) | 11 | yes | express | L | 5.9.3 ok | tsc | unsupported | NU0000, the app's own tsc passes | NU0000, the app's own tsc passes | 21 / 0 / 1 |
| [siftgate](https://github.com/seanbabalala/SiftGate/tree/aa0b312432bcf9e731b6c955adec906c17421037) | 11 | yes | express | XL | 5.9.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 8 / 6 / 0 |
| [corvo-nfse](https://github.com/corvo-technology/corvo-nfse/tree/f2b8b1be0e40e8abc38315cb24cc2876eb734df0) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 47 / 0 / 1 |
| [wikidocs](https://github.com/Zavy86/WikiDocs/tree/0f3f8b14328c613d1b7ac2e6bc9c745660019a3f) | 11 | yes | express | S | 5.9.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 5 / 5 / 0 |
| [libre-closet](https://github.com/Lazztech/Libre-Closet/tree/08f66dd9fe071e3b62e529d0ca4050169d31532d) | 11 | yes | fastify | M | 5.9.3 fails | swc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 24 / 0 / 1 |
| [uhq-panel-os](https://github.com/BloumeSAS/UHQ-Panel-OS/tree/0e97c621db5a511b271a429b3eef5353e018439a) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 16 / 8 / 0 |
| [orderrestro](https://github.com/Raktim94/orderrestro/tree/90dfac63914dd0294bc46142336639bb5d2279c9) | 11 | yes | express | L | 5.9.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 18 / 5 / 1 |
| [openathlete](https://github.com/openathleteorg/openathlete/tree/d0abed287eeb54464c56e9d70ddc08f2cb9dabc5) | 11 | yes | express | XL | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 35 / 0 / 1 |
| [daily-hot-api](https://github.com/HelTi/daily-hot-api/tree/365b40c708b651e23f4079002e37d9447f0a63c5) | 11 | yes | express | L | 5.8.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 20 / 0 / 1 |
| [vela-server](https://github.com/VelaPayments/vela-server/tree/9b869afa6ccc12d8f20ad712dc0610e94cae6a15) | 11 | yes | express | S | 5.9.3 fails | tsc | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 7 / 0 / 1 |
| [drive-server-wip](https://github.com/internxt/drive-server-wip/tree/adc25e5c55afd33799fe91e9e37de628a77921e4) | 11 | yes | express | L | 5.9.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 39 / 6 / 0 |
| [ratingo](https://github.com/eurusik/ratingo/tree/12ad46a39a2a1a9dde99b470d097cb35255e0c70) | 11 | yes | fastify | L | 5.9.3 fails | - | unsupported | NU0000, the app's own tsc fails too | NU0000, the app's own tsc fails too | 30 / 0 / 1 |
| [multiwa](https://github.com/ribato22/MultiWA/tree/06fa9146c08c81eb7ea6264b7c732abbd78b7d63) | 11 | yes | fastify | M | 5.9.3 | tsc | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 14 / 4 / 0 |
| [openclockwork](https://github.com/patrickschiller/openclockwork/tree/61d929564c143125fe143ad9cda76826177de097) | 11 | yes | express | M | 5.9.3 | - | unsupported | module diagnostics | module diagnostics | 5 / 25 / 1 |
| [scrape-dojo](https://github.com/Disane87/scrape-dojo/tree/cfd5e2054fc22b92ac69577669dc410233c8086c) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | module diagnostics | module diagnostics | 16 / 41 / 2 |
| [nestjs-boilerplate](https://github.com/brocoders/nestjs-boilerplate/tree/9620f159eefe38f47747d02ab162852367c5472c) | 11 | yes | express | M | 5.9.3 | tsc | unsupported | module diagnostics | module diagnostics | 19 / 19 / 0 |
| [dx-desk](https://github.com/TLU-OpenCoreSQN/dx-desk/tree/7c2c259dcbb1859dfc530a1ad9a7f199ee0b6246) | 11 | yes | express | M | 5.9.2 | - | unsupported | main.ts diagnostics only (NU0006, NU0010) | main.ts diagnostics only (NU0006, NU0010) | 3 / 1 / 0 |

Attribution: 1201 diagnostics other than NU0000; 361 name a package (337 by the import of the symbol at the location, 24 by the message, 0 by the file), 569 point at the application's own code and 271 at nothing resolvable.

Unsupported packages each measured app imports at run time: median 20, min 3, max 133; of them `@nestjs/*`: median 3; other npm packages (not Nest integrations): median 15.

#### (a1) Official `@nestjs/*` packages: 18 packages

| Package | apps blocked | imported at run time | named by a diagnostic | of them upgraded | diagnostics |
| --- | --- | --- | --- | --- | --- |
| @nestjs/schedule | 24 | 24 | 2 | 13 | 6 |
| @nestjs/throttler | 18 | 18 | 1 | 11 | 7 |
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

#### (a3) Other npm packages called from application code: 409 packages, the 40 that block the most apps

| Package | apps blocked | imported at run time | named by a diagnostic | of them upgraded | diagnostics |
| --- | --- | --- | --- | --- | --- |
| zod | 17 | 17 | 1 | 6 | 1 |
| helmet | 16 | 16 | 0 | 12 | 0 |
| nodemailer | 15 | 15 | 1 | 9 | 1 |
| @aws-sdk/client-s3 | 14 | 14 | 1 | 9 | 9 |
| dotenv | 14 | 14 | 2 | 9 | 2 |
| ioredis | 14 | 14 | 0 | 7 | 0 |
| typeorm | 12 | 12 | 2 | 7 | 98 |
| bcrypt | 12 | 12 | 2 | 9 | 7 |
| uuid | 11 | 11 | 1 | 7 | 1 |
| @prisma/client | 10 | 10 | 2 | 7 | 4 |
| axios | 9 | 9 | 1 | 5 | 3 |
| handlebars | 9 | 9 | 0 | 6 | 0 |
| pg | 9 | 9 | 0 | 4 | 0 |
| cookie-parser | 8 | 8 | 0 | 4 | 0 |
| bcryptjs | 7 | 7 | 1 | 5 | 3 |
| js-yaml | 7 | 7 | 2 | 3 | 2 |
| qrcode | 7 | 7 | 1 | 5 | 1 |
| @aws-sdk/s3-request-presigner | 7 | 7 | 0 | 5 | 0 |
| bullmq | 7 | 7 | 0 | 4 | 0 |
| jose | 7 | 7 | 0 | 3 | 0 |
| google-auth-library | 6 | 6 | 1 | 3 | 2 |
| argon2 | 6 | 6 | 1 | 4 | 1 |
| @opentelemetry/api | 6 | 6 | 0 | 4 | 0 |
| @opentelemetry/resources | 6 | 6 | 0 | 4 | 0 |
| @prisma/adapter-pg | 6 | 6 | 0 | 2 | 0 |
| compression | 6 | 6 | 0 | 2 | 0 |
| cron | 6 | 6 | 0 | 4 | 0 |
| lodash | 6 | 6 | 0 | 3 | 0 |
| multer | 6 | 6 | 0 | 2 | 0 |
| stripe | 6 | 6 | 0 | 4 | 0 |
| undici | 6 | 6 | 0 | 4 | 0 |
| ws | 6 | 6 | 0 | 3 | 0 |
| otplib | 5 | 5 | 1 | 2 | 3 |
| ms | 5 | 5 | 1 | 2 | 2 |
| @aws-sdk/lib-storage | 5 | 5 | 0 | 2 | 0 |
| @fastify/multipart | 5 | 5 | 0 | 4 | 0 |
| @opentelemetry/sdk-metrics | 5 | 5 | 0 | 3 | 0 |
| archiver | 5 | 5 | 0 | 2 | 0 |
| drizzle-orm | 5 | 5 | 0 | 1 | 0 |
| luxon | 5 | 5 | 0 | 3 | 0 |

41 of 41 measured apps import at least one such npm package at run time; 409 different ones in total.

#### (b) Core features: 109 blockers

| Blocker | apps blocked | of them upgraded | diagnostics | apps |
| --- | --- | --- | --- | --- |
| bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 26 | 11 | 186 | bookorbit, swetrix, invoicerr, idenplane, goat-it-api, mdm-api, bloom-backend, kan, nest-admin, canvhq, currencyinfo, veganify-api, pwa-rss-reader, e-invoice-eu, lemuria, ever-traduora, siftgate, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, multiwa, openclockwork, scrape-dojo, nestjs-boilerplate, dx-desk |
| bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance) | 12 | 6 | 40 | swetrix, idenplane, bloom-backend, kan, currencyinfo, pwa-rss-reader, siftgate, uhq-panel-os, orderrestro, drive-server-wip, scrape-dojo, nestjs-boilerplate |
| entry file: statements besides `bootstrap()` (imports for side effects aside) | 10 | 6 | 14 | idenplane, shipkeep, nest-admin, report-daily, ever-traduora, wikidocs, uhq-panel-os, orderrestro, drive-server-wip, multiwa |
| NU0004 this call is not supported yet | 9 | 4 | 245 | kan, canvhq, veganify-api, pwa-rss-reader, e-invoice-eu, drive-server-wip, openclockwork, scrape-dojo, nestjs-boilerplate |
| bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger) | 8 | 4 | 9 | bookorbit, bloom-backend, kan, nest-admin, siftgate, wikidocs, uhq-panel-os, orderrestro |
| NU0010 the compiler plugin of @nestjs/swagger is not supported: with the tsc builder it adds code that runs while classes are defined (each DTO field's initializer as `…`, `…` of the files that declare enums and response types), which the build does not reproduce | 5 | 1 | 5 | invoicerr, nest-admin, pwa-rss-reader, e-invoice-eu, uhq-panel-os |
| NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) | 4 | 2 | 103 | canvhq, veganify-api, openclockwork, scrape-dojo |
| NU0004 `…` is not supported yet | 4 | 2 | 33 | canvhq, veganify-api, openclockwork, scrape-dojo |
| NU0004 only constant keys are supported in `…` yet | 4 | 2 | 16 | canvhq, pwa-rss-reader, openclockwork, scrape-dojo |
| NU0004 regular expression literals are not supported: nest-ultrafast has no engine with the semantics of V8's `…` yet | 4 | 2 | 12 | canvhq, veganify-api, openclockwork, scrape-dojo |
| bootstrap: own signal and shutdown handling | 4 | 2 | 7 | invoicerr, idenplane, siftgate, uhq-panel-os |
| @nestjs/config: `…` of @nestjs/config at the top level of a file is not supported yet | 4 | 0 | 6 | swetrix, goat-it-api, bloom-backend, report-daily |
| bootstrap: `app.get()` of a provider (ConfigService, Logger) | 4 | 1 | 6 | invoicerr, idenplane, currencyinfo, uhq-panel-os |
| bootstrap: `app.useStaticAssets()` | 4 | 2 | 5 | idenplane, nest-admin, uhq-panel-os, orderrestro |
| bootstrap: listen port (or host) from configuration or a variable | 4 | 2 | 5 | nest-admin, currencyinfo, siftgate, drive-server-wip |
| NU0004 `…` can only be used for reading and writing its properties (`…`) here | 4 | 1 | 5 | canvhq, veganify-api, e-invoice-eu, scrape-dojo |
| NU0007 extending `…` of a package is not supported yet | 4 | 2 | 4 | canvhq, e-invoice-eu, openclockwork, scrape-dojo |
| NU0004 `…` can only be used for calling its methods as a statement (`…`) here | 3 | 2 | 8 | veganify-api, openclockwork, scrape-dojo |
| NU0002 only a single string literal path is supported yet | 3 | 1 | 7 | canvhq, veganify-api, nestjs-boilerplate |
| NU0010 `…`: `…` runs code when the class is defined: nest-ultrafast accepts literals, object and array literals, classes, enums, module-level `…`s and functions (which it does not call) here | 3 | 2 | 7 | mdm-api, drive-server-wip, nestjs-boilerplate |
| NU0004 `…` takes one arrow function here | 3 | 3 | 5 | openclockwork, scrape-dojo, nestjs-boilerplate |
| bootstrap: global enhancers with constructor arguments | 3 | 0 | 4 | bookorbit, idenplane, bloom-backend |
| NU0004 this promise must be awaited or returned here | 3 | 2 | 4 | veganify-api, openclockwork, scrape-dojo |
| bootstrap: `app.enableVersioning()` | 3 | 1 | 3 | swetrix, idenplane, nestjs-boilerplate |
| bootstrap: `app.useLogger()` | 3 | 1 | 3 | bloom-backend, currencyinfo, scrape-dojo |
| NU0010 `…` is not supported yet: nest-ultrafast does not validate the environment | 3 | 0 | 3 | canvhq, pwa-rss-reader, e-invoice-eu |
| NU0004 `…` is an injected provider: only its methods can be called (`…`) | 2 | 2 | 24 | openclockwork, scrape-dojo |
| NU0004 this expression is not supported yet | 2 | 1 | 17 | canvhq, openclockwork |
| NU0004 `…` is supported only as `…` or `…` here, a read of one variable | 2 | 2 | 9 | scrape-dojo, nestjs-boilerplate |
| NU0004 `…` is async: its promise must be awaited or returned here | 2 | 2 | 5 | openclockwork, scrape-dojo |
| NU0004 `…` holds a caught error: it can be thrown again (`…`), tested with `…`, read with `…`, `…`, `…`, `…` `…` `…` and `…` (and `…`, `…` where it is an HttpException), and printed by `…` and `…`; other uses (other properties, passing it to a function or storing it) are not supported yet | 2 | 1 | 4 | canvhq, scrape-dojo |
| NU0004 `…` is not a parameter or a local of this method | 2 | 1 | 4 | e-invoice-eu, scrape-dojo |
| NU0004 `…` is supported for classes of this application only | 2 | 1 | 4 | e-invoice-eu, scrape-dojo |
| NU0004 the `…` operator is not supported yet | 2 | 2 | 4 | openclockwork, scrape-dojo |
| NU0007 module classes with members other than static methods are not supported yet | 2 | 1 | 4 | veganify-api, scrape-dojo |
| NU0004 `…` is not supported: its result depends on ICU locale data (collation, CLDR), which nest-ultrafast does not reproduce | 2 | 2 | 3 | openclockwork, scrape-dojo |
| NU0004 `…` is supported on strings, numbers and booleans only yet; this receiver may be an object | 2 | 1 | 3 | veganify-api, scrape-dojo |
| NU0004 only `…`, `…` and `…` of a caught error are supported yet | 2 | 2 | 3 | openclockwork, nestjs-boilerplate |
| `APP_FILTER` (@nestjs/core): `…` providers are not supported yet | 2 | 1 | 2 | pwa-rss-reader, scrape-dojo |
| `Sse` (@nestjs/common): `…` is not supported yet | 2 | 1 | 2 | canvhq, scrape-dojo |
| `Subject` (rxjs): `…` is supported for classes of this application only | 2 | 1 | 2 | canvhq, scrape-dojo |
| bootstrap: another HTTP adapter (Fastify, a custom adapter) | 2 | 1 | 2 | lemuria, siftgate |
| bootstrap: global prefix from a variable | 2 | 1 | 2 | nest-admin, nestjs-boilerplate |
| NU0004 `…` can only be used for calling its methods (`…`): it is an injected provider here | 2 | 2 | 2 | openclockwork, scrape-dojo |
| NU0004 `…` is supported only as `…` yet | 2 | 1 | 2 | veganify-api, scrape-dojo |
| NU0007 methods of `…` are not supported yet: it is created with `…` in translated code | 1 | 1 | 13 | scrape-dojo |
| `SerializeOptions` (@nestjs/common): `…` is not supported yet | 1 | 1 | 11 | nestjs-boilerplate |
| NU0005 `…` entries must be classes declared in this application | 1 | 1 | 5 | nestjs-boilerplate |
| NU0010 `…`: `…` iterates a value that is not known to be an array when this decorator runs: nest-ultrafast spreads array literal `…`s here | 1 | 1 | 5 | multiwa |
| `Logger` (@nestjs/common): `…` is supported for classes of this application only | 1 | 1 | 4 | scrape-dojo |
| NU0004 async callbacks are not supported yet | 1 | 1 | 4 | scrape-dojo |
| NU0007 constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here | 1 | 1 | 4 | scrape-dojo |
| @nestjs/jwt: `…` of @nestjs/jwt at the top level of a file is not supported yet | 1 | 1 | 3 | multiwa |
| `ConflictException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 0 | 3 | canvhq |
| `HttpException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 1 | 3 | openclockwork |
| NU0005 this token is not supported yet | 1 | 1 | 3 | nestjs-boilerplate |
| `FileFieldsInterceptor` (@nestjs/platform-express): this interceptor is not supported yet | 1 | 0 | 2 | e-invoice-eu |
| `forwardRef` (@nestjs/common): `…` are not supported yet | 1 | 1 | 2 | scrape-dojo |
| `Logger` (@nestjs/common): `…` entries must be classes declared in this application | 1 | 0 | 2 | e-invoice-eu |
| `Logger` (@nestjs/common): injecting `…` from a package is not supported yet | 1 | 0 | 2 | e-invoice-eu |
| `randomStringGenerator` (@nestjs/common): this call is not supported yet | 1 | 1 | 2 | nestjs-boilerplate |
| `UploadedFiles` (@nestjs/common): `…` is not supported yet | 1 | 0 | 2 | e-invoice-eu |
| bootstrap: microservices | 1 | 0 | 2 | kan |
| class-transformer: `…` cannot validate `…` yet: it has `…` | 1 | 0 | 2 | pwa-rss-reader |
| NU0001 `…` options (scopes) are not supported yet | 1 | 1 | 2 | scrape-dojo |
| NU0002 wildcards, optional parts and parameters inside a segment are not supported yet | 1 | 0 | 2 | veganify-api |
| NU0003 `…` cannot validate `…` yet: it has class inheritance | 1 | 0 | 2 | pwa-rss-reader |
| NU0003 `…` is inherited from a JavaScript prototype; reading it is not supported | 1 | 0 | 2 | canvhq |
| NU0004 `…` is not supported: it takes a regular expression, and nest-ultrafast has no engine with V8's `…` semantics yet | 1 | 1 | 2 | scrape-dojo |
| NU0004 setting `…` is not supported: it changes how the body is framed | 1 | 0 | 2 | canvhq |
| @nestjs/config: `…` entries must be classes declared in this application | 1 | 0 | 1 | veganify-api |
| @nestjs/config: injecting `…` of @nestjs/config is not supported yet | 1 | 0 | 1 | bookorbit |
| @nestjs/passport: `…` of @nestjs/passport at the top level of a file is not supported yet | 1 | 1 | 1 | ever-traduora |
| @nestjs/serve-static: `…` of @nestjs/serve-static is not supported yet | 1 | 0 | 1 | canvhq |
| `All` (@nestjs/common): `…` is not supported yet | 1 | 0 | 1 | canvhq |
| `Delete` (@nestjs/common): a handler may have only one route decorator | 1 | 0 | 1 | veganify-api |
| `DiscoveryModule` (@nestjs/core): `…` entries must be classes declared in this application | 1 | 0 | 1 | canvhq |
| `FileInterceptor` (@nestjs/platform-express): this interceptor is not supported yet | 1 | 1 | 1 | openclockwork |
| `Injectable` (@nestjs/common): `…` is created with `…`: class decorators on it are not supported yet | 1 | 1 | 1 | scrape-dojo |
| `Logger` (@nestjs/common): this call is not supported yet | 1 | 1 | 1 | scrape-dojo |
| `mergeMap` (rxjs): only the RxJS operators `…` and `…` are supported yet | 1 | 1 | 1 | nestjs-boilerplate |
| `MulterModule` (@nestjs/platform-express): dynamic modules of packages are not supported yet (`…`) | 1 | 0 | 1 | e-invoice-eu |
| `Observable` (rxjs): an Observable is supported only as the value `…` returns: `…`, optionally with `…` | 1 | 1 | 1 | scrape-dojo |
| `Optional` (@nestjs/common): constructor parameters must be plain names (no defaults, rest, destructuring or parameter properties) here | 1 | 1 | 1 | scrape-dojo |
| `Options` (@nestjs/common): `…` is not supported yet | 1 | 0 | 1 | veganify-api |
| `UnprocessableEntityException` (@nestjs/common): `…` is supported for classes of this application only | 1 | 1 | 1 | nestjs-boilerplate |
| `UploadedFile` (@nestjs/common): `…` is not supported yet | 1 | 1 | 1 | openclockwork |
| bootstrap: class-validator `useContainer()` | 1 | 1 | 1 | nestjs-boilerplate |
| bootstrap: CORS with options | 1 | 0 | 1 | idenplane |
| class-transformer: this call is not supported yet | 1 | 1 | 1 | nestjs-boilerplate |
| NU0003 `…` cannot validate `…` yet: it has field initializers | 1 | 0 | 1 | pwa-rss-reader |
| NU0004 `…` and `…` can only be passed to a `…` method or read for `…` here | 1 | 0 | 1 | canvhq |
| NU0004 `…` can only be used for calling its methods (`…`): it is the instance `…` gives the factory here | 1 | 0 | 1 | canvhq |
| NU0004 `…` is not supported: write `…` instead | 1 | 1 | 1 | openclockwork |
| NU0004 `…` must be set to a string literal here | 1 | 1 | 1 | openclockwork |
| NU0004 `…` of binary data is not supported yet | 1 | 1 | 1 | openclockwork |
| NU0004 `…` statements are not supported yet | 1 | 0 | 1 | canvhq |
| NU0004 a `…` argument typed `…` or `…` is not supported: it may hold an error or an object, which Nest's `…` prints with its stack or with `…`, and nest-ultrafast does not reproduce those | 1 | 0 | 1 | pwa-rss-reader |
| NU0004 an Observable is supported only as the value `…` returns: `…`, optionally with `…` | 1 | 0 | 1 | canvhq |
| NU0004 cookie options must be an object literal here | 1 | 0 | 1 | canvhq |
| NU0004 iterating a value of type `…` is not supported yet: only arrays, strings, `…`s, `…`s and their iterators are | 1 | 1 | 1 | openclockwork |
| NU0004 optional chaining on the injected provider `…` is not supported yet | 1 | 1 | 1 | scrape-dojo |
| NU0005 `…` is not an @Injectable() class | 1 | 1 | 1 | openclockwork |
| NU0005 `…` providers are supported with one `…` or `…` yet | 1 | 1 | 1 | scrape-dojo |
| NU0005 spread elements in `…` are not supported yet | 1 | 0 | 1 | pwa-rss-reader |
| NU0010 `…` takes tag names (strings) here: for an object, @nestjs/swagger reads `…` and warns about `…` and `…` when the class is defined | 1 | 0 | 1 | idenplane |
| NU0010 `…`: `…` is `…` when this decorator runs: its file is still loading (a circular import) | 1 | 1 | 1 | wikidocs |
| NU0010 `…`: `…` is not a value of the module scope: nest-ultrafast accepts literals, object and array literals, classes, enums, module-level `…`s and functions (which it does not call) here | 1 | 1 | 1 | nestjs-boilerplate |
| NU0010 the compiler plugin `…` is not supported: with the tsc builder it rewrites the JavaScript that `…` emits, which the build does not reproduce | 1 | 1 | 1 | wikidocs |

#### (c) Version, TypeScript and install: 10 blockers

| Blocker | apps blocked | of them upgraded | diagnostics | apps |
| --- | --- | --- | --- | --- |
| TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump | 10 | 10 | 129 | ghostfolio, hoppscotch, tooljet, abc-user-feedback, corvo-nfse, libre-closet, openathlete, daily-hot-api, vela-server, ratingo |
| @nestjs/core: installed version outside the tested range | 4 | 0 | 4 | kan, canvhq, currencyinfo, e-invoice-eu |
| @nestjs/swagger: installed version outside the tested range | 3 | 0 | 3 | invoicerr, shipkeep, e-invoice-eu |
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
| 1 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 0 | 0 | 1 |
| 2 | @nestjs/schedule | 0 | 0 | 1 |
| 3 | @nestjs/throttler | 0 | 0 | 1 |
| 4 | zod | 0 | 0 | 1 |
| 5 | helmet | 0 | 0 | 1 |
| 6 | nestjs-pino | 0 | 0 | 1 |
| 7 | nodemailer | 0 | 0 | 1 |
| 8 | @aws-sdk/client-s3 | 0 | 0 | 1 |
| 9 | dotenv | 0 | 0 | 1 |
| 10 | ioredis | 0 | 0 | 1 |
| 11 | @nestjs/websockets | 0 | 0 | 1 |
| 12 | typeorm | 0 | 0 | 1 |
| 13 | bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance) | 0 | 0 | 1 |
| 14 | @nestjs/typeorm | 0 | 0 | 1 |
| 15 | bcrypt | 0 | 0 | 1 |
| 20 | @prisma/client | 0 | 0 | 1 |
| 30 | js-yaml | 0 | 0 | 1 |
| 50 | otplib | 0 | 1 | 4 |
| 75 | cron-parser | 0 | 2 | 5 |
| 100 | @casl/ability | 1 | 3 | 6 |
| 150 | @fastify/helmet | 3 | 5 | 11 |
| 200 | web-push | 3 | 8 | 12 |
| 300 | @connectrpc/connect-node | 7 | 16 | 20 |
| 400 | date-fns-tz | 10 | 18 | 26 |
| 569 | yup | 41 | 41 | 41 |

#### The same, if application code could call any npm package (the (a3) packages gone)

Before any fix: 0 apps at 0 known blockers, 1 at most 1, 2 at most 3 (of 41 measured).

| fixed (in order of apps blocked) | last one added | apps at 0 | at most 1 | at most 3 |
| --- | --- | --- | --- | --- |
| 1 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls) | 1 | 1 | 2 |
| 2 | @nestjs/schedule | 1 | 1 | 2 |
| 3 | @nestjs/throttler | 1 | 2 | 2 |
| 4 | nestjs-pino | 1 | 2 | 3 |
| 5 | @nestjs/websockets | 1 | 2 | 3 |
| 6 | bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance) | 1 | 2 | 3 |
| 7 | @nestjs/typeorm | 1 | 2 | 4 |
| 8 | @nestjs/terminus | 1 | 2 | 4 |
| 9 | TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump | 2 | 2 | 8 |
| 10 | entry file: statements besides `bootstrap()` (imports for side effects aside) | 2 | 2 | 11 |
| 11 | @nestjs/bullmq | 2 | 2 | 12 |
| 12 | NU0004 this call is not supported yet | 2 | 2 | 12 |
| 13 | @nestjs/axios | 2 | 3 | 14 |
| 14 | bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger) | 2 | 3 | 15 |
| 15 | @nestjs/platform-fastify | 2 | 3 | 17 |
| 20 | NU0004 functions are supported only as the callback of an array method (`…`, `…`, `…`, `…`, ...) or another built-in that calls them (`…`, `…`, `…`) | 3 | 7 | 23 |
| 30 | @nestjs/core: installed version outside the tested range | 3 | 10 | 28 |
| 50 | TypeScript errors that the app's own TypeScript reports too (setup incomplete here, or the app is built without a type check) | 11 | 18 | 33 |
| 75 | @nestjs/platform-socket.io | 15 | 24 | 33 |
| 100 | NU0002 wildcards, optional parts and parameters inside a segment are not supported yet | 19 | 30 | 36 |
| 150 | @mikro-orm/nestjs | 33 | 40 | 41 |
| 160 | nestjs-typeorm-paginate | 41 | 41 | 41 |

#### The closest apps

| App | known blockers | which |
| --- | --- | --- |
| dx-desk | 4 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); jose; pdfkit; pg |
| vela-server | 8 | TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump; @nestjs/throttler; @prisma/client; @simplewebauthn/server; @stellar/stellar-sdk; compression; helmet; joi |
| wikidocs | 10 | entry file: statements besides `bootstrap()` (imports for side effects aside); bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger); NU0010 the compiler plugin `…` is not supported: with the tsc builder it rewrites the JavaScript that `…` emits, which the build does not reproduce; NU0010 `…`: `…` is `…` when this decorator runs: its file is still loading (a circular import); @nestjs/schedule; date-fns; gray-matter; ip; unzipper |
| lemuria | 11 | bootstrap: another HTTP adapter (Fastify, a custom adapter); nestjs-pino; bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); @nestjs/axios; @nestjs/platform-node; @nestjs/platform-ws; @nestjs/terminus; @nestjs/websockets; better-sqlite3; drizzle-orm; ws |
| goat-it-api | 12 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); @nestjs/config: `…` of @nestjs/config at the top level of a file is not supported yet; @nestjs/mongoose; @nestjs/platform-fastify; @nestjs/terminus; @nestjs/throttler; @sentry/nestjs; mongoose; nestjs-pino; nestjs-zod; radashi; zod |
| kan | 12 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); @nestjs/core: installed version outside the tested range; bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger); bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance); bootstrap: microservices; NU0004 this call is not supported yet; @nestjs/microservices; @rekog/mcp-nest; drizzle-orm; nestjs-zod; rate-limiter-flexible; zod |
| mdm-api | 13 | bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); NU0010 `…`: `…` runs code when the class is defined: nest-ultrafast accepts literals, object and array literals, classes, enums, module-level `…`s and functions (which it does not call) here; axios; @nestjs/axios; @nestjs/terminus; @nestjs/typeorm; compression; dotenv; express-basic-auth; lodash; nestjs-pino; notifications-node-client; typeorm |
| siftgate | 14 | bootstrap: another HTTP adapter (Fastify, a custom adapter); bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger); bootstrap: other code in `bootstrap()` (variables, conditions, helper calls); bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance); bootstrap: own signal and shutdown handling; bootstrap: listen port (or host) from configuration or a variable; @nestjs/typeorm; @opentelemetry/api; bcryptjs; helmet; js-yaml; typeorm; undici; uuid |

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
