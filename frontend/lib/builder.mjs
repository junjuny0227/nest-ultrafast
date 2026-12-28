// Which compiler `nest build` runs, and what its JavaScript has that TypeScript's own does
// not, or the other way round: the metadata of the decorators (design-type.mjs) and the
// fields of a class without an initializer.
//
//   tsc      the tsconfig decides both.
//   webpack  ts-loader, one file at a time (`transpileOnly`) unless nest-cli.json has a
//            compiler plugin: a type another file declares is looked at when the program runs.
//   swc      the Nest CLI's options (swc-defaults.js) under the application's `.swcrc`:
//            metadata whatever the tsconfig says, no fields.
//   rspack   `builtin:swc-loader`: metadata, and fields.
//
// The builder is nest-cli.json's (`getBuilder` of @nestjs/cli 12, the project's own first),
// or the one the `build` script of package.json names: `nest build -b swc`. A bundler's own
// configuration file is not read.

import fs from 'node:fs';
import path from 'node:path';

import ts from 'typescript';

const BUILDERS = ['tsc', 'webpack', 'swc', 'rspack'];
/** By program: `{ builder, metadata, fields, serializer }`. */
const BUILDS = new WeakMap();

/** The builder `nest build` uses for the application of `nest` (project.mjs `nestCli`). */
export function nestBuilder({ nest }) {
  if (!nest?.get) return 'tsc';
  return scriptBuilder(nest.cwd) ?? configuredBuilder(nest);
}

function configuredBuilder(nest) {
  const own = nest.own('compilerOptions') ?? {};
  // A project's builder wins over the `webpack: true` it inherits.
  const projects = own.builder !== undefined && own.webpack === undefined;
  if (!projects && nest.get('compilerOptions', 'webpack')) return 'webpack';
  const value = nest.get('compilerOptions', 'builder') ?? 'tsc';
  return typeof value === 'string' ? value : value?.type ?? 'tsc';
}

/** `nest build --builder swc` as the `build` script, or undefined. */
function scriptBuilder(cwd) {
  let script;
  try {
    script = JSON.parse(fs.readFileSync(path.join(cwd, 'package.json'), 'utf8')).scripts?.build;
  } catch {
    return undefined;
  }
  const command = typeof script === 'string' && /\bnest\s+build\b([^&|;]*)/.exec(script);
  if (!command) return undefined;
  if (/\s--webpack\b(?!\S)/.test(command[1])) return 'webpack';
  const named = /\s(?:-b\s*|--builder[\s=]\s*)["']?(\w+)/.exec(command[1])?.[1];
  return BUILDERS.includes(named) ? named : undefined;
}

/** Works out how the project is compiled; read with [`compiled`]. */
export function readBuild(project) {
  const { program, nest } = project;
  const options = program.getCompilerOptions();
  const builder = nestBuilder(project);
  const fields = options.useDefineForClassFields ?? (options.target ?? ts.ScriptTarget.ES5) >= ts.ScriptTarget.ES2022;
  let build = { builder, metadata: options.emitDecoratorMetadata === true, fields, serializer: 'tsc' };
  if (builder === 'webpack') {
    const plugins = nest.get('compilerOptions', 'plugins');
    if (!(Array.isArray(plugins) && plugins.length > 0)) build.serializer = 'isolated';
  } else if (builder === 'swc') {
    const transform = swcrc(nest)?.jsc?.transform ?? {};
    build = { builder, metadata: transform.decoratorMetadata ?? true, fields: transform.useDefineForClassFields ?? false, serializer: 'swc' };
  } else if (builder === 'rspack') {
    build = { builder, metadata: true, fields: true, serializer: 'swc' };
  }
  BUILDS.set(program, build);
}

/** `.swcrc`, or the file `builder.options.swcrcPath` names: JSON with comments. */
function swcrc(nest) {
  const named = nest.get('compilerOptions', 'builder')?.options?.swcrcPath;
  const file = path.resolve(nest.cwd, named ?? '.swcrc');
  if (!fs.existsSync(file)) return null;
  return ts.parseConfigFileTextToJson(file, fs.readFileSync(file, 'utf8')).config ?? null;
}

/** How `nest build` compiles the application: see the top. */
export function compiled(program) {
  return BUILDS.get(program);
}

/** `useDefineForClassFields`: a field without an initializer is defined as `undefined`. */
export function definesFields(program) {
  return compiled(program).fields;
}
