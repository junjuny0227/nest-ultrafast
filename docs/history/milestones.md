# Milestone history

How the project got to its current state: what each IR and LIR version added, a refactor
that changed how the native backend is built, and the first release. The current design is
in [architecture.md](../architecture.md), the release procedure in
[releasing.md](../releasing.md), and measurements that later ones replaced in
[measurements.md](measurements.md). What each milestone and release brought to users is on
the site's [roadmap](https://junjuny0227.github.io/nest-ultrafast/roadmap.html) and
[supported features](https://junjuny0227.github.io/nest-ultrafast/features.html) pages.

## IR versions

The IR is the versioned JSON document between the frontend and the translator
([architecture.md, Why an IR boundary](../architecture.md#why-an-ir-boundary)); `irVersion`
is 40. What each version added: version 4 added `async` on methods and routes, `await` and the `Promise.*` and
`console.*` calls; version 5 added guards, interceptors, pipes and metadata on
controllers and routes, `APP_*` enhancers on modules, `bootstrap.globals` and
`afterListen`, DTOs with their validation rules, parameter metatypes, and the
`ExecutionContext`/`Reflector`/RxJS expressions; version 6 added custom providers,
string and symbol tokens, a dependency's `optional`, `kind` and `usage`, modules'
`metatype`, `global`, `dynamicImports` and `args`, and exports by token; version 7 the
bootstrap's global prefix and exclusions, shutdown hooks, `module.hot` and the entities; version 8 a module's `package`
record, the call of a supported package's dynamic module; version 9 the
`new Promise(resolve => setTimeout(resolve, ms))` expression; version 10 a package's
tokens (`Token::Package`), enhancer classes (`Enhancer::Package`) and method decorators
(`Method.decorators`); version 11 `bootstrap.instrument`; version 12 the `process.env`
global call, `useFactory` providers in a package module's `providers`, and the method
`''` of a package module imported by itself; M10's version 13 the syntax forms (optional
chains, loops, `switch`, `typeof`, `instanceof`), 14 the module scope (`scope`,
`functions`), 15 `try`/`catch`/`finally` and caught errors, 16 the request and the
response of `@Req()`/`@Res()`, and 17 a DTO's `defineFields`; M11's version 18 factory
parameters holding class instances (`Receiver::Local`, `Function.objects`), 19
`checkedMember`, 20 `Expr::Package` and 21 the reads of caught errors, `CaughtRead`; M12's version 22 `Expr::Builtin`, one node for
every standard library call; M14's 23 function values passed to package code; M15's 24 the
bootstrap as code; M16's 25 `abortOnError: false`, 26 the Swagger setup record and
`index` reads, 27 uploaded files, package enhancer options and `ParseFilePipe`, 28
`contextStatus` and `index` assignment targets, and 29 `bootstrap.serveFiles`, whether the
installed `@nestjs/platform-express` wraps static files in `serveFiles()`; M16b's 30 a
`FileTypeValidator`'s `regexp`, `skipMagicNumbersValidation`, `fallbackToMimetype` and
`overrideMimeType`; M18's 31 `bootstrap.releases`, the record of switches that say which
fixes the installed Nest core has; M17b's 32 the timer globals as `builtin` calls whose
callback is a `function` argument, `Timeout` receivers, and `package` calls of `new`
and of statics (`cron.job`, `cron.from`, `cron.time`) carrying function values and cron's
release switches; M19's 33 `bootstrap.context`, a standalone application context; M21's 34
the schemas of the Standard Schema pipe and serializer; M22's 35 the view calls of the
bootstrap and `@Render()` as a field of the route; M23's 36 the adapter, 37 Fastify's
static mounts and views, and 38 `Receiver::Value`, a method called in place on what
`app.get(X)` returns; M24's 39 gateways, exception filters around their messages and the releases
of their packages, and 40 `@Ack()` and the releases of Socket.IO. M20 changed none.

## LIR versions

`LIR_VERSION` ([architecture.md, LIR](../architecture.md#lir)) is 34. What each version
added: LIR 1 had no enhancers, entities or packages,
LIR 2 no `process.env` global, LIR 3 no listen host, CORS or `.catch()` exit status,
LIR 4 no `Logger`, `app.get()` providers or port and host computed at startup, LIR 5 no
custom parameter decorators, `ParseUUIDPipe` or parse-pipe options; M10 then added LIR 7
loops, `switch` and the syntax operations, LIR 8 the module scope and top-level functions,
LIR 9 `try`/`catch`/`finally`, LIR 10 `@Req()`/`@Res()` and LIR 11 the DTO's defined
fields; M11 LIR 12 `CallValue` for factories' class instances, LIR 13 `GetChecked`, LIR 14
`Op::Package` and LIR 15 the reads of caught errors; M12 LIR 16 `Op::Builtin`, one op
for every standard library call; M14 LIR 17 `Op::Function` and async closures, function
values passed to package code; M15 LIR 18 the bootstrap as code; M16 LIR 19 `abortOnError`
for the ExceptionsZone, LIR 20 `Program.blob` and `GetIndex` for Swagger setup, LIR 21
uploaded files and `ParseFilePipe`, LIR 22 `SetIndex` and the response's status code,
LIR 23 `Bootstrap.serveFiles`, the release of `serveFiles()` the static layer follows;
M16b LIR 24 the options of a `FileTypeValidator` that reads the file's bytes; M17 LIR 25
the data of `@nestjs/schedule` (the scheduled methods and `forRoot()`'s options) and of
`@nestjs/throttler` (its storage). M17 changed no IR format: the decorators and the guard
are existing IR nodes (package decorators, package bases, `Expr::Package`), so `irVersion`
stays 30. M18 LIR 26 `Bootstrap.releases` (left out of the JSON when every switch is on)
and `GlobalPrefix.written`, the global prefix as the application wrote it. M17b LIR 27 the
timer ids in `lir::BUILTINS` and the `Timeout` receiver, and `schedule::Kind::Cron.release`
(cron's two switches for decorator jobs); its `schedule::Text` for environment reads is an
untagged enum, so constants serialize as before and needed no new version. M19 LIR 28
`Bootstrap.context`; M21 LIR 29 the schemas; M22 LIR 30 the view calls and the route's view;
M23 LIR 31 the adapter and LIR 32 Fastify's static mounts and views; M24
LIR 33 `Program.gateways` and LIR 34 `@Ack()` and the releases of Socket.IO.

## M17b: jobs made at run time and Node's timers

M17 had left `@nestjs/schedule`'s run-time API to M17b. Its scope report (2026-12-22 at
`3429cbb`, read-only) found that the named API alone would clear about 4 visible diagnostics
and no sample, since most of its 50 static sites sit behind apps' own TypeScript errors or the
Fastify adapter, while the machinery it needs (functions that outlive their call, timers that
run them) would also reach Node's timer globals (98 visible sites) and fire-and-forget
promises (218). Put to the owner the same day, he chose A+T: run-time jobs and the timer
globals, fire-and-forget promises later as M17c, cron 4.4.0 to 4.4.2 exactly, exit 1 when a
timer callback's error escapes, and the engine-js spike after M17b. It ran as a dag from
0.13.0 (`3429cbb`): a baseline, two build nodes at the same time on disjoint files (b1 cron's
releases, the `CronTime` value and luxon's `DateTime` in the runtime; b2 the timer globals,
IR 32 / LIR 27), b3 the dynamic jobs through all five layers, b4 M17's leftovers, a re-measure
of the real-app corpus, these docs and a read-only verification.

What came up on the way:

- `npm install` without the lockfile hoisted the difftest app's own cron 4.4.2 to the root
  and nested @nestjs/schedule's 4.4.0, so two `CronJob` types met in two apps and the cron
  oracle read the wrong copy; the root now depends on cron 4.4.0 itself, and `drift.mjs`
  pairs that dependency with the release the newest in-range @nestjs/schedule pins instead of
  overriding a list of exact releases (`paired()`), with luxon read through cron
  (`LOADED_BY`).
- CI's Ubuntu runner lacks the zoneinfo files of legacy link names (`CET`, `ROK`, ...), where
  Node computes local time in UTC; the oracle test of the default zone now compares only the
  names the host has a file for, and the difference is a known one.
- The re-measure found 18 timer sites still generic in the four corpus apps on `@types/node`
  26, which declares the timers in `web-globals/timers.d.ts`; `ffb3f35` resolves that layout
  too, with a regression test over 26.6.12's declaration files.
- The engine grew by 117,824 B, above the scope's estimate of under 100 KB, without a new crate
  or a change of the Rust version.
- A pre-existing gap surfaced with the environment forms of `@Cron()`: dotenv loaded outside the
  bootstrap is neither refused nor run, so module-level `process.env` reads can differ from
  Node; it is documented as a known gap and on the roadmap.

The result, the numbers and what stays refused are on the site's
[roadmap](https://junjuny0227.github.io/nest-ultrafast/roadmap.html#m17b) and in
[diagnostics.md](../diagnostics.md#cron-luxon-and-jobs-made-at-run-time-m17b).

## M18: Nest core from 12.0.0

The owner's wish of 2026-12-18 (cover the whole 12.x major below the tested release, with
M16's floor rule, not by widening the spec) had waited behind M17; it ran unattended on
the night of 2026-12-21 at `569e3fe` (0.12.0) as a dag: a read-only scope report (every
12.x release and its pins, the `dist` diff from 12.0.0 to 12.5.0 with 13 reachable
differences and 3 refusals, probes at 14 releases and the repository's difftest at 12.0.0's
JavaScript), a skeleton (the `releases` record end to end, IR 31 / LIR 26, the `exports`
fix), five build nodes at the same time on disjoint files (404s, exception bodies and
pipes; Express 5.2.1; Logger and lifecycle; the upload refusals; the difftest and the floor
job), one repair node, a re-measure of the real-app corpus, these docs and a read-only
verification. The run's decisions, defaults taken for the owner under his standing wish: file uploads below 12.5.0 stay refused;
the floor job pins 12.0.1 (12.0.0's JavaScript, installable without
`--legacy-peer-deps`) with express 5.2.1; a difference only a pathological body reaches
(common 12.3.3's `stripProtoKeys` on bodies nested about 10⁴ deep) is a known difference;
wiring-error texts keep the newest wording.

What came up on the way:

- Below 12.2.0 the Nest packages' `exports` lack `./package.json`, so
  `require.resolve('@nestjs/platform-express/package.json')` threw and the frontend crashed
  (exit 2) on any app at the floor; it now walks `node_modules`.
- R1 could not be reproduced from the runtime alone: the lowering normalized the global
  prefix, so `'api'` and `'/api'` looked alike; LIR `GlobalPrefix.written` was added by the
  repair node, which owned the LIR files the runtime node lacked.
- The probes found three differences the dist diff had grouped elsewhere: core 12.0.2 adds
  `errorCode` to a string response's body (keyed on core, apart from common's switch, since
  overrides can mix them), and the adapter's Content-Type check changed at 12.1.2 and
  12.2.0; fixing that check for old releases showed two bugs at the newest one too
  (`text/json` did not warn, and a preset `application/problem+json` was replaced), and
  Express's 404 after middleware headers sent two Content-Type values. All three are fixed
  at every release.
- R13's boundary was 12.1.1, neither 12.0.2 nor 12.1.3 as the scope guessed (probed at
  five releases), and U1 (the "object is expected" 400) came in common 12.2.0, not 12.5.0.
- Below common 12.1.1 Nest writes FATAL to stdout, so `startup.mjs` and `logs.mjs` sorted
  the binary's (correct) lines differently from Nest's; they now take the stdout levels
  from the installed release.
- The R7 switch tells `Logger`s apart by context and `timestamp` option only (the runtime
  has no identity per `new Logger()`); the ambiguous cases are refused when the
  application sets levels. R8's `e.stack` printed as a context with V8's frames is refused
  at run time, which no build-time check sees, so the floor job leaves `caught-errors` out
  by name.
- `drift.mjs` stopped on every run once Nest core and multer ranged
  `@nestjs/platform-express` differently (`>=12.0.0` and `>=12.5.0`); it now takes the range
  both accept, reports the rows of a registry refused at the floor instead of failing,
  and checks every difftest app, with or without a `package.json` of its own.
- Two timer checks failed under the load of five gate runs at once (a runtime unit test of
  a 10 ms interval, and the oracle's order of 60 and 80 ms timeouts); both now wait for
  counts and wider delays.

The result, the numbers and what stays refused are on the site's
[roadmap](https://junjuny0227.github.io/nest-ultrafast/roadmap.html#m18) and in
[diagnostics.md](../diagnostics.md#releases-before-a-fix).

## M17: @nestjs/schedule and @nestjs/throttler

The last of the owner's five runs (decided 2026-12-15), started on 2026-12-21 at `fa56d18`
(0.11.1) as a dag of nodes: a skeleton (registry entries, refusing stubs, LIR 25, constant
folding of decorator arguments), then the cron and zone port and the throttler at the same
time, then the schedule layer, a re-measure of the real-app corpus, these docs and a
read-only verification. The scope report counted 154 visible schedule and throttler
diagnostics in 10 real apps, none of which would reach zero; the reason to do it was the
24 and 18 apps that import the packages and the official sample `27-scheduling`, whose
only blockers they were.

The owner's calls on 2026-12-21: bundle the tz database (jiff with jiff-tzdb, behind a
runtime cargo feature, the Rust version staying 1.89) rather than read the system's;
floors at schedule 12.0.0 and throttler 6.6.0 with every in-range difference reproduced or
refused by version; jobs made at run time, Redis and application storages refused (the
first come with M17b); sample 27, which has no routes, counted as matching by a log
comparison of both programs started at the same instant (`difftest/schedule.mjs`); and no
test-only clock: DST is proven on the pure functions against Node.

What came up on the way:

- Every package needs a module in the engine too, not only in the translator and the
  runtime: the throttler node had no write access there, native mode passed and engine
  mode said `this engine does not support @nestjs/throttler` until the module was added
  (`5cc27cf`).
- luxon resolves a wall-clock time with the zone's offset *now*, so a fixed oracle needs
  `Settings.now` fixed per case, and the port takes `now` as an argument; chained
  fire instants around a fall-back can go backward in Node, and do here.
- The timer driver's condition-variable wait was coalesced by about 60 ms on macOS, which
  shifted 30 ms intervals against Node; the driver now parks on the tokio runtime's timer.
- The oracle test of cron first skipped when cron was not installed, so CI would have
  passed without running it; once a difftest app depended on @nestjs/schedule (which
  installs cron 4.4.0 at the root), it fails instead.
- A known difference first said throttler 6.7.0 counted hits by expiry time; the packages
  show 6.6.0 and 6.7.0 with a timer per hit and 6.7.1 with expiry times
  ([diagnostics.md](../diagnostics.md#known-differences) has the corrected text).

The result, the numbers and what stays refused are on the site's
[roadmap](https://junjuny0227.github.io/nest-ultrafast/roadmap.html#m17) and in
[architecture.md](../architecture.md#nestjsschedule-m17).

## M6: the native backend moves onto LIR

Until M6 the native backend printed Rust from the IR; since then it prints from the same
lowered program (LIR) the engine reads
([architecture.md, The native backend: Rust from LIR](../architecture.md#the-native-backend-rust-from-lir)).
What that removed: `handler.rs` (IR bodies to Rust), the IR-reading half of
`codegen.rs`, the packages' IR-based `on_module_init` and `items`, and the Rust strings
`PackageClass` carried next to its engine data are gone; a package's native side now
prints from the same data the engine reads (`rust_factory`, `rust_layers`,
`rust_enhancer`, `rust_items`). Local names are gone from the generated code too: LIR
has slots, not names, so `v_cat` became `s1`. Comments still give each method's source
location.

Its effect on the generated code and the binaries is in
[measurements.md](measurements.md#the-native-backend-on-lir-before-and-after).

## The first release

The state after 0.1.0, as [releasing.md](../releasing.md) described it then:

**0.1.0 is published** (2026-12-14): all seven packages are on registry.npmjs.org
(`npm view <package> dist-tags.latest` answers `0.1.0` for each), and the GitHub Release
[v0.1.0](https://github.com/junjuny0227/nest-ultrafast/releases/tag/v0.1.0) holds the six
per-platform `tar.gz` files and `SHA256SUMS`. It went out [way B](../releasing.md#first-release-way-b-by-hand-from-your-machine),
by hand; see [The first release, as it went](#the-first-release-as-it-went). Later releases
still need the one-time [trusted publishing](../releasing.md#trusted-publishing-for-every-release-after-the-first)
setup, which only the owner of the project can do.

A first release could go out one of two ways
([releasing.md, How CI may publish](../releasing.md#how-ci-may-publish-what-npm-allows-today)).
Way B, by hand, is still in [releasing.md](../releasing.md#first-release-way-b-by-hand-from-your-machine)
as the fallback; way A was:

### Way A: a short-lived token (before January 2027)

1. npmjs.com, avatar menu, Access Tokens, Generate New Token (a granular token):
   - name `nest-ultrafast release`, expiration 7 days;
   - *Bypass two-factor authentication*: ticked (CI cannot answer a 2FA prompt);
   - Packages and scopes: *Read and write (publish and stage)*, **All Packages**. The
     unscoped `nest-ultrafast` cannot be picked from the list before it exists; with
     *Only select packages and scopes* the token would cover the `@nest-ultrafast`
     scope but not the main package. Whether npm lets such a token create brand-new
     names has not been tried here; if the publish fails with `E404` on `PUT`, use way B.
2. Store it as the repository secret (the command asks for the value; do not put it on
   the command line):

   ```sh
   gh secret set NPM_TOKEN --repo junjuny0227/nest-ultrafast
   ```

3. Release as in [Releasing a version](../releasing.md#releasing-a-version) (for 0.1.0 there is no
   version to bump: tag `v0.1.0`).
4. After it succeeded, set up [trusted publishing](../releasing.md#trusted-publishing-for-every-release-after-the-first) before the next release, then
   delete the secret and revoke the token on npmjs.com:

   ```sh
   gh secret delete NPM_TOKEN --repo junjuny0227/nest-ultrafast
   ```

   `release.yml` prefers `NPM_TOKEN` whenever it is set, so a leftover secret would keep
   being used instead of trusted publishing.


### The first release, as it went

0.1.0 was published on 2026-12-14 as [way B](../releasing.md#first-release-way-b-by-hand-from-your-machine) describes. Tag `v0.1.0` was pushed with neither
`NPM_TOKEN` nor trusted publishing set up; release run
[49192393583](https://github.com/junjuny0227/nest-ultrafast/actions/runs/49192393583)
built, packed and install-tested all six platforms, and its publish job stopped with
`no way to publish`, as designed. The `npm-packages` artifact was downloaded and
published by hand in manifest order with `npm login --auth-type=web` and
`npm publish <tarball> --access public --auth-type=web`. What to expect:

- **2FA needs a TTY.** Run from a script or a CI-like shell whose stdin is not a
  terminal, `npm publish` fails at once with `EOTP`. In a real terminal it prints an
  `https://www.npmjs.com/auth/cli/<id>` URL and waits until you approve it in the
  browser. Each package asks once: seven approvals.
- **New names are staged first.** npm put each brand-new package name through staged
  publishing on its own. Right after `npm publish`, the name showed only a public
  placeholder, `0.0.0-stage` ("Temporary Holding Version"), and
  `npm view <package>@0.1.0` answered 404. The real 0.1.0 replaced it with no manual
  approval within about 2 to 5 minutes (the main package and the darwin ones after
  about 2, the last linux one after about 5). Don't panic and don't publish again:
  wait, then verify.
- **Verify** from a directory outside the repository:

  ```sh
  for p in nest-ultrafast @nest-ultrafast/darwin-arm64 @nest-ultrafast/darwin-x64 \
      @nest-ultrafast/linux-x64-gnu @nest-ultrafast/linux-arm64-gnu \
      @nest-ultrafast/linux-x64-musl @nest-ultrafast/linux-arm64-musl; do
    echo "$p $(npm view "$p" dist-tags.latest)"   # 0.1.0 for each
  done
  ```

  then, in a fresh copy of `difftest/apps/hello-world`: `npm install`,
  `npm i -D nest-ultrafast`, `npx nest-ultrafast --version`, `npx nest-ultrafast check`,
  `npx nest-ultrafast build`, `./dist/app`. For 0.1.0 on macOS arm64 that installed only
  `@nest-ultrafast/darwin-arm64`; with no `cargo` or `rustc` on `PATH` it printed
  `nest-ultrafast 0.1.0`, `check` and `build` exited 0, and `./dist/app` answered 200
  `Hello World!`. `npm ci` from the `package-lock.json` made there (npm 11.20.0), which
  lists all six platform packages, installed exactly the matching one in
  `node:24-alpine` (linux-arm64-musl) and `node:24-bookworm-slim` (linux-arm64-gnu), and
  each built and served `Hello World!` with no cargo.

What remains, once, before the next release: [trusted
publishing](../releasing.md#trusted-publishing-for-every-release-after-the-first) for each of the seven
packages and the repository variable `NPM_TRUSTED_PUBLISHING=true`.
