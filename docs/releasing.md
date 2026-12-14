# Releasing

A release is seven npm packages at one version, published together, and a GitHub Release
with the bare binaries:

| Package | Contents |
|---|---|
| `nest-ultrafast` | the launcher, the TypeScript frontend, and `optionalDependencies` on the six below at exactly the same version |
| `@nest-ultrafast/darwin-arm64`, `darwin-x64`, `linux-x64-gnu`, `linux-arm64-gnu`, `linux-x64-musl`, `linux-arm64-musl` | the CLI and the engine for one platform |

The one version is `[workspace.package] version` in `Cargo.toml`; `scripts/npm/pack.mjs`
stamps it into every `package.json`, and a release tag must be `v` plus that version. How
the packages are laid out and why: [architecture.md, Distribution](architecture.md#distribution).

**Nothing has been published yet.** The first release is 0.1.0 (the version in
`Cargo.toml` today). On 2026-12-14 none of the seven names was on npm (`npm view`
answered `E404` for each). Publishing needs the npm setup below, which only the owner of
the project can do.

## What `release.yml` does

`.github/workflows/release.yml` runs on a pushed `v*` tag, or by hand
(`workflow_dispatch`, a dry run unless told otherwise). Its jobs, in order:

| Job | What it does |
|---|---|
| `version and mode` | `scripts/release/version.mjs`: the workspace version; on a `v*` tag, the tag must be `v<version>`. Decides whether this run publishes: only for a pushed `v*` tag, or a dispatch on a `v*` tag with `dry_run` unticked. `dry_run=false` on a branch is an error. |
| `build <platform>` (6) | `cargo build --release --locked --target <triple> -p nest-ultrafast-cli -p nest-ultrafast-engine` on a runner of the platform's own cpu, then `scripts/release/stage.sh` runs what it built. macOS on `macos-26` and `macos-26-intel`; glibc Linux on `ubuntu-22.04` and `ubuntu-22.04-arm`, so the binaries need glibc 2.35 at most; musl Linux on `ubuntu-24.04` and `ubuntu-24.04-arm` (static). No caches: a release is built from the source alone. |
| `pack` | `node scripts/npm/pack.mjs --platforms all`: all six platforms or nothing; checks each binary's format, cpu and libc. Uploads the tarballs and `manifest.json` (artifact `npm-packages`) and per-platform `nest-ultrafast-<version>-<platform>.tar.gz` with `SHA256SUMS` (artifact `release-assets`), kept 7 days. |
| `install and run <platform>` (6) | The packed tarballs on every platform before anything is published: macOS and glibc Linux run `scripts/release/e2e.sh` (a local registry, a fresh Nest app, a build with no Rust on `PATH`, every `hello-world` case compared with real NestJS); musl runs `scripts/release/docker-e2e.sh` (the [Docker example](../examples/docker/README.md)). |
| `publish to npm` | Always `npm publish --dry-run` of every tarball, in manifest order (the six platform packages, then `nest-ultrafast`, which pins them). Then, only when publishing: the real `npm publish --access public --provenance`, with dist-tag `latest` (or `next` for a pre-release such as `0.2.0-rc.1`). A version already on npm is skipped, so a run that failed half way can be re-run. |
| `GitHub Release` | Only when publishing: a release named `nest-ultrafast <version>` for the tag, with the six binary tarballs, `SHA256SUMS` and generated notes. |

The publish step authenticates in this order, and fails with an error rather than
skipping:

1. the repository secret `NPM_TOKEN`, if set (written to a temporary npmrc as
   `${NPM_TOKEN}`, so the token itself never touches the disk);
2. else npm trusted publishing (OIDC), if the repository variable
   `NPM_TRUSTED_PUBLISHING` is `true`;
3. else `::error::no way to publish: ...` and the job fails. Nothing is published.

`scripts/release/publish.mjs --publish` refuses to run outside GitHub Actions and needs
npm 11.5.1 or newer (the workflow uses Node 24, which brings npm 11).

## Dry run

Any time, on any branch; every job runs, `npm publish --dry-run` checks each package
against registry.npmjs.org, and nothing is sent:

```sh
gh workflow run release.yml --repo junjuny0227/nest-ultrafast --ref main -f dry_run=true
gh run list --repo junjuny0227/nest-ultrafast --workflow release.yml --limit 1
gh run watch <run id> --repo junjuny0227/nest-ultrafast
```

Expected: `version and mode`, six `build`, `pack`, six `install and run`, and
`publish to npm (dry run)` green, ending in `dry run passed for` the seven packages;
`GitHub Release` skipped.

Locally, after packing (`node scripts/npm/pack.mjs`, see
[architecture.md](architecture.md#packing-and-testing)):

```sh
node scripts/release/publish.mjs --manifest target/npm/manifest.json   # npm publish --dry-run of each package
```

## One-time setup (the owner)

### npm account, 2FA and the org

1. Create an account at <https://www.npmjs.com/signup> and verify the email address.
2. Turn on two-factor authentication (Account Settings, Two-Factor Authentication).
   Publishing by hand then asks for the second factor, and staged publishing requires it.
3. Create the organization `nest-ultrafast` (avatar menu, Add Organization; the free
   plan, which holds public packages only). The org owns the `@nest-ultrafast` scope the
   six platform packages are published under; without it, npm refuses the scoped names.
   The main package `nest-ultrafast` is unscoped and belongs to your account.

### How CI may publish: what npm allows today

npm has been changing how CI publishes. What its documentation says, read on 2026-12-14:

- **Trusted publishing** (OIDC, no stored secret) is configured per package, in the
  package's settings on npmjs.com ([Trusted publishing for npm
  packages](https://docs.npmjs.com/trusted-publishers)). The page describes no way to
  add a trusted publisher for a name that has never been published, so the first
  release of each of the seven packages most likely cannot use it. That page does not
  say so in a sentence; it is our reading of where the setting lives, not a test.
- A trusted publisher **created after 2026-09-03 allows only `npm stage publish`**
  unless you also allow `npm publish`. `release.yml` runs `npm publish`, so that box
  must be ticked.
- A new trusted publisher **expires unless its first publish succeeds within 2 days**;
  an expired one has to be deleted and created again. Set it up when a release is
  ready to run.
- Trusted publishing needs npm 11.5.1 and Node.js 22.14.0 or newer (the workflow uses
  Node 24).
- **Publishing directly with a granular access token "will be removed in January
  2027"** ([About access tokens](https://docs.npmjs.com/about-access-tokens)). Until
  then a token with *Read and write (publish and stage)* and *Bypass two-factor
  authentication* can publish from CI. After that, the `NPM_TOKEN` route of
  `release.yml` stops working, and trusted publishing is what remains for CI.
- `npm stage publish` (npm 11.15.0 or newer) can create a new package and holds each
  version until a maintainer approves it with 2FA ([Staged
  publishing](https://docs.npmjs.com/staged-publishing)). `release.yml` does not use it.

So the first release, 0.1.0, goes out one of two ways, and every later one with trusted
publishing.

### First release, way A: a short-lived token (before January 2027)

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

3. Release as in [Releasing a version](#releasing-a-version) (for 0.1.0 there is no
   version to bump: tag `v0.1.0`).
4. After it succeeded, set up trusted publishing (below) before the next release, then
   delete the secret and revoke the token on npmjs.com:

   ```sh
   gh secret delete NPM_TOKEN --repo junjuny0227/nest-ultrafast
   ```

   `release.yml` prefers `NPM_TOKEN` whenever it is set, so a leftover secret would keep
   being used instead of trusted publishing.

### First release, way B: by hand, from your machine

This works whatever npm does with tokens, because you publish interactively with 2FA. It
has not been run in this repository yet.

1. Push the tag as in [Releasing a version](#releasing-a-version), with neither
   `NPM_TOKEN` nor `NPM_TRUSTED_PUBLISHING` set. Every job runs; the publish job's dry
   run passes and its real step stops with `no way to publish`. Nothing is published,
   and the run's artifacts hold the tested tarballs.
2. Download them (within 7 days) into a checkout of the tagged commit:

   ```sh
   gh run download <run id> --repo junjuny0227/nest-ultrafast -n npm-packages -D target/npm
   gh run download <run id> --repo junjuny0227/nest-ultrafast -n release-assets -D target/assets
   ```

3. Log in (a browser window, with 2FA), check, then publish in the manifest's order,
   platform packages first and `nest-ultrafast` last:

   ```sh
   npm login
   node scripts/release/publish.mjs --manifest target/npm/manifest.json   # dry run
   for tarball in $(node -p "require('./target/npm/manifest.json').packages.map(p => p.tarball).join(' ')"); do
     npm publish "target/npm/$tarball" --access public
   done
   ```

   npm asks for 2FA as it publishes. Packages published from a laptop carry no
   provenance; later releases from CI do.
4. Create the GitHub Release the workflow skipped:

   ```sh
   gh release create v0.1.0 target/assets/* --repo junjuny0227/nest-ultrafast --verify-tag --title "nest-ultrafast 0.1.0" --generate-notes
   ```

### Trusted publishing, for every release after the first

Once the seven packages exist, for each of them (`nest-ultrafast` and the six
`@nest-ultrafast/<platform>`): npmjs.com, the package, Settings, Trusted Publisher,
GitHub Actions:

| Field | Value |
|---|---|
| Organization or user | `junjuny0227` |
| Repository | `nest-ultrafast` |
| Workflow filename | `release.yml` |
| Environment name | empty (`release.yml` uses no environment) |
| Allowed actions | tick `npm publish` |

Then tell the workflow to use it, and make sure no token is left:

```sh
gh variable set NPM_TRUSTED_PUBLISHING --body true --repo junjuny0227/nest-ultrafast
gh secret list --repo junjuny0227/nest-ultrafast     # NPM_TOKEN must not be listed
```

Because a new trusted publisher expires after 2 days without a successful publish, do
this right before tagging the next version. Once a release has gone out this way, npm
recommends restricting token publishing in each package's settings (require 2FA and
disallow tokens).

## Releasing a version

1. Bump the version, if this is not 0.1.0: `[workspace.package] version` in `Cargo.toml`
   (for example `0.1.1`), then refresh the lockfile, which the release builds read with
   `--locked`:

   ```sh
   cargo update --workspace
   ```

2. Run the checks in [README, From source](../README.md#from-source), commit the version
   bump on `main`, push it, and wait for CI to be green on that commit.
3. Optionally, a [dry run](#dry-run) of the release on `main`.
4. Tag that commit and push the tag. **This publishes** once `NPM_TOKEN` or trusted
   publishing is set up; there is no confirmation step after it.

   ```sh
   git tag v0.1.1
   git push origin v0.1.1
   ```

   A tag that is not `v` plus the workspace version stops the run in its first job.
5. Watch it:

   ```sh
   gh run list --repo junjuny0227/nest-ultrafast --workflow release.yml --limit 1
   gh run watch <run id> --repo junjuny0227/nest-ultrafast
   ```

   `publish to npm` prints `publish: npm publish ... --provenance` for each package and
   ends with `published` and the seven names; `GitHub Release` creates the release.
6. Check what npm serves, from a directory outside the repository:

   ```sh
   npm view nest-ultrafast@0.1.1 version optionalDependencies
   npx -y nest-ultrafast@0.1.1 --version     # nest-ultrafast 0.1.1
   ```

   and, in a Nest app, `npm i -D nest-ultrafast@0.1.1`, `npx nest-ultrafast check`,
   `npx nest-ultrafast build`, `./dist/app`.
7. After the first release only: drop the "not on npm yet" notes from `README.md`,
   `site/src/getting-started.md`, `site/src/ko/getting-started.md`,
   `site/src/deployment.md`, `site/src/ko/deployment.md` and
   `examples/docker/README.md`.

If a run fails after some packages were published, fix the cause and re-run the failed
jobs (`gh run rerun <run id> --failed --repo junjuny0227/nest-ultrafast`): versions
already on npm are skipped. A published version cannot be published again with
different contents, so a broken release is fixed with the next patch version.

Never push a `v*` tag to try something out; use the dry run. A dispatch on a tag with
`dry_run` unticked publishes too.
