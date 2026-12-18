// Tests of the documentation-only rule in changes.mjs (node --test scripts/ci/changes.test.mjs).

import assert from 'node:assert/strict';
import test from 'node:test';

import { codePaths, isDocsOnly } from './changes.mjs';

test('Markdown anywhere, the site, docs/ and benchmark results are documentation', () => {
  for (const file of [
    'README.md',
    'bench/README.md',
    'corpus/README.md',
    'site/src/ko/features.md',
    'site/.vitepress/config.mts',
    'site/package.json',
    'docs/history/milestones.md',
    'docs/assets/banner-light.svg',
    'bench/results/2026-12-17-374c06a-db.json',
    '.github/workflows/pages.yml',
  ]) {
    assert.equal(isDocsOnly(file), true, file);
  }
});

test('code, its inputs and the Markdown that code reads are code', () => {
  for (const file of [
    'Cargo.toml',
    'Cargo.lock',
    'crates/nest-ultrafast-runtime/src/lib.rs',
    'frontend/lib/versions.mjs',
    'difftest/cases/hello-world.json',
    'bench/run.mjs',
    'npm/platform/README.md',
    'corpus/real/README.md',
    'corpus/results.json',
    'package-lock.json',
    'scripts/ci/changes.mjs',
    '.github/workflows/ci.yml',
    'LICENSE',
    'sitemap.mjs',
    'docsgen/x.rs',
  ]) {
    assert.equal(isDocsOnly(file), false, file);
  }
});

test('one code path among documentation runs the code jobs', () => {
  assert.deepEqual(codePaths(['README.md', 'site/src/index.md', 'Cargo.toml']), ['Cargo.toml']);
  assert.deepEqual(codePaths(['README.md', 'site/src/index.md', 'docs/difftest.md']), []);
  assert.deepEqual(codePaths([]), []);
});
