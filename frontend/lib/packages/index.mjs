// Supported packages: one module per package, by import specifier.
//
// The core frontend asks this registry about a symbol that a package declares. A
// package module says which of its exports it handles and how it reads them:
//
//   export default {
//     specifier: '@nestjs/serve-static',   // the import specifier
//     versions: ['12.1.1'],               // installed versions the runtime reproduces
//     runtime: [['express'], ['serve-static', ['2.2.1']], ...],
//                                         // what it runs, resolved as Node loads it,
//                                         // each from the one before; pinned when
//                                         // versions are given
//     modules: { ServeStaticModule: { forRoot(context, call) { ... } } },
//   };
//
// A module method's reader checks the call's arguments (`values.mjs` evaluates
// literals) and returns the `options` JSON the translator's package module reads
// (crates/nest-ultrafast-translate/src/packages/), or null after reporting
// diagnostics. Packages that the registry does not list keep the core's diagnostics
// ("dynamic modules of packages are not supported yet").
//
// Decorators, injectable services and enhancer classes of packages are the next kinds
// of export a package module will list (docs/architecture.md#packages).

import fs from 'node:fs';
import path from 'node:path';

import { Code } from '../diagnostics.mjs';
import serveStatic from './serve-static.mjs';

export const PACKAGES = [serveStatic];

const HELP = `nest-ultrafast supports ${PACKAGES.map((p) => `${p.specifier} ${p.versions.join(' or ')}`).join(', ')}`;

/** The registered package that declares `declaration`, and its installed directory. */
export function packageOf(declaration) {
  const file = declaration.getSourceFile().fileName.split(path.sep).join('/');
  for (const pkg of PACKAGES) {
    const marker = `/node_modules/${pkg.specifier}/`;
    const at = file.lastIndexOf(marker);
    if (at !== -1) return { pkg, dir: file.slice(0, at + marker.length - 1) };
  }
  return null;
}

/**
 * `Export.method(...)` of a package in a module's `imports`: the IR's `package`
 * record, null after a diagnostic, or undefined when no registered package declares
 * the class (the caller reports it as before).
 */
export function readPackageModule(project, bag, call, owner, method) {
  const found = packageOf(owner);
  if (!found) return undefined;
  const { pkg, dir } = found;
  const name = owner.name.text;
  const versionProblem = checkVersions(pkg, dir);
  if (versionProblem) {
    bag.at(call, Code.PACKAGE, versionProblem, { help: HELP });
    return null;
  }
  const reader = Object.hasOwn(pkg.modules, name) && Object.hasOwn(pkg.modules[name], method) ? pkg.modules[name][method] : null;
  if (!reader) {
    const supported = Object.entries(pkg.modules).flatMap(([cls, methods]) => Object.keys(methods).map((m) => `\`${cls}.${m}()\``));
    bag.at(call, Code.PACKAGE, `\`${name}.${method}()\` of ${pkg.specifier} is not supported yet`, { help: `nest-ultrafast supports ${supported.join(', ')} of ${pkg.specifier}` });
    return null;
  }
  const problems = [];
  const options = reader({ project, report: (node, message) => problems.push({ node, message }) }, call);
  for (const { node, message } of problems) bag.at(node, Code.PACKAGE, message, { help: pkg.help });
  if (problems.length > 0 || options === null) return null;
  return { specifier: pkg.specifier, version: readVersion(dir), export: name, method, options };
}

function readVersion(dir) {
  try {
    return JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8')).version ?? null;
  } catch {
    return null;
  }
}

/**
 * The version policy: the package and each pinned package it runs must be installed
 * in a version the support was written and difftested against. A message, or null.
 */
function checkVersions(pkg, dir) {
  const version = readVersion(dir);
  if (!pkg.versions.includes(version)) {
    return `${pkg.specifier} ${version ?? '(unknown version)'} is installed; nest-ultrafast supports ${pkg.versions.join(', ')}`;
  }
  let from = dir;
  for (const [name, versions] of pkg.runtime ?? []) {
    const found = resolvePackageDir(from, name);
    if (!found) return `${pkg.specifier} needs \`${name}\`, which is not installed where Node would load it from`;
    const installed = readVersion(found);
    if (versions && !versions.includes(installed)) {
      return `${pkg.specifier} runs ${name} ${installed}, which nest-ultrafast does not reproduce: it supports ${name} ${versions.join(', ')}`;
    }
    from = found;
  }
  return null;
}

/** Node's lookup of a bare specifier from `dir`: `node_modules/<name>` upwards. */
function resolvePackageDir(dir, name) {
  for (let current = dir; ; current = path.dirname(current)) {
    if (path.basename(current) !== 'node_modules') {
      const candidate = path.join(current, 'node_modules', name);
      if (fs.existsSync(path.join(candidate, 'package.json'))) return candidate;
    }
    if (path.dirname(current) === current) return null;
  }
}
