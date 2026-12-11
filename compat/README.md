# Compatibility ledger

The difftest checks apps we wrote. The ledger will check nest-ultrafast against nestjs/nest's
**own test suite**, the tests the Nest maintainers use to define Nest's behavior.

## Status

Nothing has been ported yet. No tests have been counted, so this file gives no totals.

## Plan

Sources in nestjs/nest. Use the same pinned commit as the [corpus](../corpus/README.md)
unless there is a reason to move:

- `packages/*/test`: unit tests per package (`common`, `core`, `platform-express`, …).
- `integration/*`: end-to-end tests that boot real Nest applications and send HTTP
  requests.

Steps:

1. **Inventory.** For each package and integration suite, list the test files and
   cases at the pinned commit. Record the real counts in the ledger. Do not estimate them.
2. **Classify** each case:
   - `in_scope`: describes behavior a translated app shows over HTTP (routing, status
     codes, serialization, exception bodies, pipes, guards, …).
   - `out_of_scope`: tests Node-only internals that a native binary does not have
     (module loader internals, the reflection API, microservice transports not on the
     roadmap). Each one needs a written reason.
3. **Port** in-scope cases. Integration tests become difftest apps and cases: the Nest
   app under test is built with `nest-ultrafast build` and compared against the Node oracle.
   Unit tests whose behavior lives in `nest-ultrafast-translate` or `nest-ultrafast-runtime` become
   Rust tests that cite the original file and test name.
4. **Ledger.** There will be one file per package or suite (for example
   `compat/common.toml`, `compat/integration-hello-world.toml`). Each entry names the
   upstream file and test, its class, and its status: `not_ported`, `ported_pass`,
   `ported_fail` or `out_of_scope`. A summary per package is computed from those files,
   never written by hand.

Porting follows the milestones in the [README](../README.md#roadmap). Tests for a
feature are ported when the feature is being built, so the ledger shows what is
missing as well as what is done.
