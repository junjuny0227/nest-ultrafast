#!/usr/bin/env node
// Whether a CI run needs its code jobs, or the commit changed documentation only.
//
// A push that touches only Markdown, the site (built and link-checked by pages.yml) or
// committed benchmark results cannot change what the code jobs test, and those jobs
// take about an hour. So the workflow's first job runs this script and the code jobs
// run only when it prints `code=true`.
//
// What a run is compared with: on a push, the newest commit of the same workflow that
// passed on this branch, not the previous commit. A push replaces a CI run still
// waiting in the concurrency queue, so the commit before this one may never have been
// tested; diffing against the last green one keeps an untested code change in the
// diff until a run passes with it. On a pull request, the merge base with the target
// branch. Any other event (schedule, workflow_dispatch) and any failure to find a base
// runs everything: the script never skips on doubt.
//
//   node scripts/ci/changes.mjs --workflow <file>        (in GitHub Actions)
//   node scripts/ci/changes.mjs --base <rev> [--head <rev>]   (locally: what would run)
//
// Writes `code=true|false` to $GITHUB_OUTPUT when set, and the reason with the changed
// paths to stdout and $GITHUB_STEP_SUMMARY.

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';

// Markdown files that code reads, so they count as code: pack.mjs fills the platform
// packages' README from the first, corpus/real/analyze.mjs rewrites tables in the second.
const CODE_MARKDOWN = new Set(['npm/platform/README.md', 'corpus/real/README.md']);

// Directories that only documentation and the site read.
const DOCS_DIRS = ['site/', 'docs/', 'bench/results/'];

// Workflows that build documentation only.
const DOCS_FILES = new Set(['.github/workflows/pages.yml']);

export function isDocsOnly(file) {
  if (CODE_MARKDOWN.has(file)) return false;
  if (DOCS_FILES.has(file)) return true;
  if (file.endsWith('.md')) return true;
  return DOCS_DIRS.some((dir) => file.startsWith(dir));
}

// The paths that need the code jobs; an empty list means documentation only.
export function codePaths(files) {
  return files.filter((file) => !isDocsOnly(file));
}

function git(args) {
  const result = spawnSync('git', args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  return { ok: result.status === 0, out: (result.stdout ?? '').trim(), err: (result.stderr ?? '').trim() };
}

function changedFiles(base, head) {
  // --no-renames lists both sides of a move, so moving a file out of docs/ counts as code.
  const diff = git(['diff', '--name-only', '--no-renames', base, head]);
  if (!diff.ok) throw new Error(`cannot diff ${base}..${head}: ${diff.err}`);
  return diff.out.split('\n').filter(Boolean);
}

async function lastGreen(workflow, head) {
  const api = process.env.GITHUB_API_URL ?? 'https://api.github.com';
  const repo = process.env.GITHUB_REPOSITORY;
  const branch = process.env.GITHUB_REF_NAME;
  const token = process.env.GITHUB_TOKEN;
  if (!repo || !branch || !token) throw new Error('GITHUB_REPOSITORY, GITHUB_REF_NAME and GITHUB_TOKEN are required');
  const url = `${api}/repos/${repo}/actions/workflows/${workflow}/runs?branch=${encodeURIComponent(branch)}&event=push&status=success&per_page=30`;
  const response = await fetch(url, { headers: { authorization: `Bearer ${token}`, accept: 'application/vnd.github+json' } });
  if (!response.ok) throw new Error(`GET ${url}: ${response.status}`);
  const { workflow_runs: runs = [] } = await response.json();
  for (const run of runs) {
    // A rerun of this very commit is asked for on purpose: compare with an older one.
    if (run.head_sha === head) continue;
    // Only an ancestor of this commit says something about it (a rewritten branch does not).
    if (git(['merge-base', '--is-ancestor', run.head_sha, head]).ok) return run.head_sha;
  }
  return null;
}

async function findBase(workflow, head) {
  const event = process.env.GITHUB_EVENT_NAME;
  if (event === 'push') {
    const base = await lastGreen(workflow, head);
    return base ? { base, why: `the last commit where ${workflow} passed on this branch` } : null;
  }
  if (event === 'pull_request') {
    const payload = JSON.parse(fs.readFileSync(process.env.GITHUB_EVENT_PATH, 'utf8'));
    const merge = git(['merge-base', payload.pull_request.base.sha, head]);
    return merge.ok ? { base: merge.out, why: 'the merge base with the target branch' } : null;
  }
  return null;
}

function report(code, lines) {
  const text = [`code=${code}`, ...lines].join('\n');
  console.log(text);
  if (process.env.GITHUB_STEP_SUMMARY) {
    fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, `### Code jobs: ${code ? 'run' : 'skipped (documentation only)'}\n\n${lines.map((line) => `- ${line}`).join('\n')}\n`);
  }
  if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, `code=${code}\n`);
}

async function main(argv) {
  const option = (name) => {
    const index = argv.indexOf(name);
    return index === -1 ? undefined : argv[index + 1];
  };
  const workflow = option('--workflow');
  const head = git(['rev-parse', option('--head') ?? 'HEAD']).out;
  let found;
  try {
    const base = option('--base');
    found = base ? { base: git(['rev-parse', base]).out || base, why: `--base ${base}` } : await findBase(workflow, head);
  } catch (error) {
    report(true, [`no base to compare with (${error.message}): running everything`]);
    return;
  }
  if (!found) {
    report(true, [`event ${process.env.GITHUB_EVENT_NAME ?? '(local, no --base)'} or no earlier green run: running everything`]);
    return;
  }
  let files;
  try {
    files = changedFiles(found.base, head);
  } catch (error) {
    report(true, [`${error.message}: running everything`]);
    return;
  }
  const code = codePaths(files);
  const header = `compared ${head.slice(0, 7)} with ${found.base.slice(0, 7)}, ${found.why}: ${files.length} changed paths`;
  if (code.length > 0) {
    report(true, [header, `${code.length} need the code jobs, e.g. ${code.slice(0, 10).join(', ')}`]);
  } else {
    report(false, [header, 'all documentation (Markdown, site/, docs/, bench/results/)']);
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main(process.argv.slice(2));
}
