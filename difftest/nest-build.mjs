#!/usr/bin/env node
// `nest build` (tsc builder) for a difftest app whose nest-cli.json lists compiler
// plugins: the repository does not install @nestjs/cli, so this does what its
// TypeScript compiler does (lib/compiler/compiler.js of @nestjs/cli 12): one program
// from tsconfig.build.json, each plugin's `before`/`after`/`afterDeclarations` hook
// (`require('<name>/plugin').before(options, program)`) passed to `program.emit()`, `deleteOutDir`.
// Path aliases (tsconfig-paths) are not rewritten: the apps that use this have none.
// Usage: node difftest/nest-build.mjs <appDir>
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

const appDir = path.resolve(process.argv[2]);
const require = createRequire(path.join(appDir, 'package.json'));
const ts = require('typescript');
const cli = JSON.parse(fs.readFileSync(path.join(appDir, 'nest-cli.json'), 'utf8'));
const tsconfig = path.join(appDir, cli.compilerOptions?.tsConfigPath ?? 'tsconfig.build.json');
const read = ts.getParsedCommandLineOfConfigFile(tsconfig, undefined, { ...ts.sys, onUnRecoverableConfigFileDiagnostic: (d) => fail(d) });
if (read.errors.length > 0) fail(read.errors[0]);
const options = { ...read.options, incremental: false, tsBuildInfoFile: undefined };
if (cli.compilerOptions?.deleteOutDir && options.outDir) fs.rmSync(options.outDir, { recursive: true, force: true });
const program = ts.createProgram({ rootNames: read.fileNames, options, projectReferences: read.projectReferences });
const hooks = { before: [], after: [], afterDeclarations: [] };
for (const listed of cli.compilerOptions?.plugins ?? []) {
  const { name, options: pluginOptions = {} } = typeof listed === 'string' ? { name: listed } : listed;
  // `<name>/plugin` first, then `<name>` (plugins-loader.js).
  let entry;
  try {
    entry = require.resolve(`${name}/plugin`);
  } catch {
    entry = require.resolve(name);
  }
  const plugin = require(entry);
  for (const kind of Object.keys(hooks)) {
    if (typeof plugin[kind] === 'function') hooks[kind].push(plugin[kind](pluginOptions, program));
  }
}
const result = program.emit(undefined, undefined, undefined, undefined, hooks);
const errors = ts.getPreEmitDiagnostics(program).concat(result.diagnostics).filter((d) => d.category === ts.DiagnosticCategory.Error);
if (errors.length > 0) fail(errors[0]);

function fail(diagnostic) {
  console.error(`nest-build: ${ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n')}${diagnostic.file ? ` (${diagnostic.file.fileName})` : ''}`);
  process.exit(1);
}
