// Loads the application like `nest build` does: the tsconfig and entry file nest-cli.json
// names (see "Which tsconfig, which entry file" below), and a full type check.
//
// The type check uses nest-ultrafast's own TypeScript (the frontend's dependency, 6.x), never
// the application's: the frontend needs the compiler API, which TypeScript 7 no longer has.
// What differs between TypeScript majors is how a tsconfig is read (defaults, deprecations,
// the inferred rootDir), so the tsconfig is read with the rules of the TypeScript major the
// application installs: see `TYPESCRIPT_5` below.
//
// Which tsconfig, which entry file: what the Nest CLI (@nestjs/cli 12: start.action.js,
// get-tsc-config.path.js, get-value-or-default.js, nest-configuration.loader.js) builds
// and starts, in this order:
//
//   nest-cli.json   `nest-cli.json`, else `.nest-cli.json`, in the application directory.
//                   With neither there, the nearest ancestor directory holding one is a Nest
//                   monorepo workspace if one of its `projects` has the application
//                   directory as `root`: that project is read the way `nest build <name>`
//                   reads it, from the workspace directory (the Nest CLI's working
//                   directory, which its paths are relative to). Otherwise no nest-cli.json:
//                   the defaults. A project's own value wins over the top-level one, as
//                   in `getValueOrDefault`; a workspace's top-level values are its default
//                   project's (`nest build` without a name).
//   tsconfig        `compilerOptions.tsConfigPath`, else a tsc builder's
//                   `builder.options.configPath`, else tsconfig.build.json if it exists,
//                   else tsconfig.json.
//   solution style  A tsconfig with no files of its own and `references` (`files: []`, as Nx
//                   and `tsc --init` solutions write) is not a program: `tsc -b` builds each
//                   referenced project. The program is the first referenced project, in the
//                   order listed and depth first through nested solutions, whose program
//                   holds the entry file; references without it (specs, e2e, tooling) are
//                   not read further, and NU0008 names them all when none holds it.
//   entry file      `entryFile` (default `main`) under `sourceRoot` (default `src`). For the
//                   tsc builder (the default) both are a path into the BUILD OUTPUT: `nest
//                   start` runs `<outDir>/<sourceRoot>/<entryFile>.js` if it exists, else
//                   `<outDir>/<entryFile>.js` (`dist` when the tsconfig sets no outDir). The
//                   entry is the source file TypeScript emits to the first of those, found
//                   with TypeScript's own output paths (outDir, rootDir or the inferred
//                   common source directory), so an `entryFile` like `backend/src/main` under
//                   `rootDir: ".."` maps back to `backend/src/main.ts`. When no source file
//                   compiles to either path, `nest start` cannot start the layout at all
//                   (no outDir, or an application built otherwise, like an Nx webpack build
//                   with its rootDir at the workspace root), and the entry is
//                   `<sourceRoot>/<entryFile>.ts`, what such builds and the conventions
//                   name. The swc builder compiles `sourceRoot` into outDir with that prefix
//                   stripped (or kept, which `nest start`'s first path then finds), and
//                   webpack/rspack bundle `<sourceRoot>/<entryFile>.ts`: for them that file
//                   is the entry.

import fs from 'node:fs';
import path from 'node:path';

import ts from 'typescript';

import { nestBuilder, readBuild } from './builder.mjs';
import { Code } from './diagnostics.mjs';

/**
 * @returns {{ appDir: string, program: ts.Program, checker: ts.TypeChecker,
 *             entryFile: ts.SourceFile } | null}
 */
export function loadProject(appDir, bag) {
  const nest = readNestCli(appDir, bag);
  if (!nest) return null;
  const configPath = tsconfigOf(nest, bag);
  if (!configPath) return null;

  const installed = installedTypeScript(appDir);
  const rules = installed?.major === 5 ? TYPESCRIPT_5 : null;
  const help = typeScriptHelp(installed, rules);

  const parsed = parseConfig(configPath, bag, help);
  if (!parsed) return null;
  if (!isSolution(parsed)) {
    const program = createProgram(parsed, rules);
    if (reportErrors(program, bag, configPath, help)) return null;
    const entry = entryOf(nest, program);
    if (!entry.file) {
      missingEntry(bag, entry, 'the TypeScript program');
      return null;
    }
    return loaded({ appDir, program, checker: program.getTypeChecker(), entryFile: entry.file, nest, configPath });
  }

  // A solution: the first referenced project holding the entry file.
  const tried = [];
  for (const referencePath of referencedConfigs(parsed, new Set([configPath]))) {
    const reference = parseConfig(referencePath, bag, help);
    if (!reference) return null;
    tried.push(bag.relative(referencePath));
    if (isSolution(reference)) continue;
    const program = createProgram(reference, rules);
    const entry = entryOf(nest, program);
    if (!entry.file) continue;
    if (reportErrors(program, bag, referencePath, help)) return null;
    return loaded({ appDir, program, checker: program.getTypeChecker(), entryFile: entry.file, nest, configPath: referencePath });
  }
  missingEntry(bag, entryOf(nest, null),
    `the program of any project ${bag.relative(configPath)} references (${tried.join(', ')})`);
  return null;
}

function loaded(project) {
  readBuild(project);
  return project;
}

/** nest-cli.json as the Nest CLI reads it, for the application in `appDir` (see the top). */
function readNestCli(appDir, bag) {
  for (let dir = appDir; ; dir = path.dirname(dir)) {
    const file = ['nest-cli.json', '.nest-cli.json'].map((name) => path.join(dir, name)).find((f) => fs.existsSync(f));
    if (file) {
      let config;
      try {
        config = JSON.parse(fs.readFileSync(file, 'utf8'));
      } catch (error) {
        bag.inFile(file, Code.PROJECT, `cannot parse ${path.basename(file)}: ${error.message}`);
        return null;
      }
      if (dir === appDir) return nestCli(dir, config, undefined, file);
      const projects = config.projects ?? {};
      const name = Object.keys(projects)
        .find((key) => typeof projects[key]?.root === 'string' && path.resolve(dir, projects[key].root) === appDir);
      if (name !== undefined) return nestCli(dir, config, name, file);
      break;
    }
    if (dir === path.dirname(dir)) break;
  }
  return nestCli(appDir, {}, undefined);
}

/**
 * `cwd`: the Nest CLI's working directory; `file`: the nest-cli.json read (if any); `get`:
 * `getValueOrDefault` for `project`.
 */
function nestCli(cwd, config, project, file = undefined) {
  const at = (object, keys) => keys.reduce((value, key) => (value == null ? undefined : value[key]), object);
  return {
    cwd,
    file,
    /** The project's own value, not an inherited one. */
    own: (...keys) => (project !== undefined ? at(config.projects?.[project], keys) : undefined),
    get(...keys) {
      const own = project !== undefined ? at(config.projects?.[project], keys) : undefined;
      return own !== undefined ? own : at(config, keys);
    },
  };
}

/** The tsconfig `nest build` compiles with (`getTscConfigPath`). */
function tsconfigOf(nest, bag) {
  const named = nest.get('compilerOptions', 'tsConfigPath');
  const builder = nest.get('compilerOptions', 'builder');
  const configPath = named ?? (builder?.type === 'tsc' ? builder.options?.configPath : undefined);
  if (configPath !== undefined) {
    const file = path.resolve(nest.cwd, configPath);
    if (fs.existsSync(file)) return file;
    bag.inFile(file, Code.PROJECT, `${bag.relative(file)}, the tsconfig nest-cli.json names, does not exist`);
    return null;
  }
  const file = ['tsconfig.build.json', 'tsconfig.json'].map((name) => path.join(nest.cwd, name)).find((f) => fs.existsSync(f));
  if (file) return file;
  bag.inFile(path.join(nest.cwd, 'tsconfig.json'), Code.PROJECT, 'no tsconfig.json in the application root');
  return null;
}

function parseConfig(configPath, bag, help) {
  const read = ts.readConfigFile(configPath, ts.sys.readFile);
  if (read.error) {
    reportTypeScript([read.error], bag, configPath, help);
    return null;
  }
  const parsed = ts.parseJsonConfigFileContent(read.config, ts.sys, path.dirname(configPath), undefined, configPath);
  if (parsed.errors.length > 0) {
    reportTypeScript(parsed.errors, bag, configPath, help);
    return null;
  }
  return parsed;
}

/** A solution-style tsconfig: no files of its own, only projects it references. */
function isSolution(parsed) {
  return parsed.fileNames.length === 0 && (parsed.projectReferences?.length ?? 0) > 0;
}

/** The tsconfigs a solution references, in order, depth first through nested solutions. */
function* referencedConfigs(parsed, seen) {
  for (const reference of parsed.projectReferences ?? []) {
    const file = ts.resolveProjectReferencePath(reference);
    if (seen.has(file)) continue;
    seen.add(file);
    yield file;
    const read = ts.readConfigFile(file, ts.sys.readFile);
    if (read.error) continue; // reported by the caller's parseConfig
    const nested = ts.parseJsonConfigFileContent(read.config, ts.sys, path.dirname(file), undefined, file);
    if (isSolution(nested)) yield* referencedConfigs(nested, seen);
  }
}

function createProgram(parsed, rules) {
  // Emitting is allowed (in memory only, see loadorder.mjs): which imports survive in
  // the JavaScript decides the order Node loads the files in.
  const options = forInMemoryEmit(rules ? rules.options(parsed.options) : parsed.options);
  const program = ts.createProgram({ rootNames: parsed.fileNames, options });
  const rootDir = rules?.rootDir(program, parsed.options);
  return rootDir
    ? ts.createProgram({ rootNames: parsed.fileNames, options: { ...options, rootDir }, oldProgram: program })
    : program;
}

/** Reports the program's TypeScript errors; true when there are any. */
function reportErrors(program, bag, configPath, help) {
  const errors = ts.getPreEmitDiagnostics(program).filter((d) => d.category === ts.DiagnosticCategory.Error);
  reportTypeScript(errors, bag, configPath, help);
  return errors.length > 0;
}

/**
 * The entry file `nest start` would run, as a source file of `program` (see the top).
 * @returns {{ file: ts.SourceFile | undefined, source: string, outputs: string[] | null }}
 *   `source`: `<sourceRoot>/<entryFile>.ts`; `outputs`: the JavaScript files `nest start`
 *   looks for (tsc builder only)
 */
function entryOf(nest, program) {
  const sourceRoot = nest.get('sourceRoot') ?? 'src';
  const entryFile = nest.get('entryFile') ?? 'main';
  const source = path.resolve(nest.cwd, sourceRoot, `${entryFile}.ts`);
  if (!program || nestBuilder({ nest }) !== 'tsc') {
    return { file: program?.getSourceFile(source), source, outputs: null };
  }
  const options = program.getCompilerOptions();
  const outDir = options.outDir ?? path.join(nest.cwd, 'dist');
  const outputs = [path.resolve(outDir, sourceRoot, entryFile), path.resolve(outDir, entryFile)].map((file) => `${file}.js`);
  // TypeScript's own output paths. The options hold the rootDir, or (unset) the tsconfig path
  // whose directory TypeScript 6 takes instead, so no other file decides the layout.
  const byOutput = new Map();
  for (const file of program.getSourceFiles()) {
    if (file.isDeclarationFile || !ts.sourceFileMayBeEmitted(file, program)) continue;
    const commandLine = { options, fileNames: [file.fileName], errors: [] };
    const js = ts.getOutputFileNames(commandLine, file.fileName, !ts.sys.useCaseSensitiveFileNames)
      .find((name) => name.endsWith('.js'));
    if (js) byOutput.set(path.resolve(js), file);
  }
  const output = outputs.find((name) => byOutput.has(name));
  // Neither output: `nest start` cannot start this layout (the application is started
  // otherwise, e.g. an Nx webpack build of src/main.ts), so the entry is the source path.
  return { file: output ? byOutput.get(output) : program.getSourceFile(source), source, outputs };
}

function missingEntry(bag, entry, where) {
  const outputs = entry.outputs
    ? `; \`nest start\` runs ${entry.outputs.map((file) => bag.relative(file)).join(', else ')}, and no source file compiles to either`
    : '';
  bag.inFile(entry.source, Code.PROJECT, `entry file ${bag.relative(entry.source)} is not part of ${where}`, {
    help: `check \`sourceRoot\`/\`entryFile\` in nest-cli.json and \`include\` in tsconfig${outputs}`,
  });
}

/**
 * The emit settings the frontend needs, and what they take away. `composite` is turned off
 * (it wants a .tsbuildinfo and every file listed), but it also implied `declaration` and,
 * with no `rootDir`, a rootDir at the tsconfig's directory; without those TypeScript would
 * report what the application's own `tsc` does not: TS5069 for `declarationMap` (or
 * `declarationDir`, `isolatedDeclarations`) without `declaration`, TS5011 for the common
 * source directory. So a composite project keeps both, explicitly.
 */
function forInMemoryEmit(options) {
  return {
    ...options,
    ...(options.composite
      ? {
          declaration: options.declaration ?? true,
          rootDir: options.rootDir ?? path.dirname(options.configFilePath),
        }
      : {}),
    noEmit: false,
    emitDeclarationOnly: false,
    incremental: false,
    composite: false,
    tsBuildInfoFile: undefined,
  };
}

/**
 * The TypeScript the application installs: `node_modules/typescript/package.json` in the
 * application's directory or above it, the way Node resolves `typescript` from there.
 * @returns {{ version: string, major: number } | null} null when none is installed
 */
function installedTypeScript(appDir) {
  for (let dir = path.resolve(appDir); ; dir = path.dirname(dir)) {
    const manifest = path.join(dir, 'node_modules', 'typescript', 'package.json');
    if (fs.existsSync(manifest)) {
      const { version } = JSON.parse(fs.readFileSync(manifest, 'utf8'));
      return { version, major: Number.parseInt(version, 10) };
    }
    if (dir === path.dirname(dir)) return null;
  }
}

/**
 * How an application on TypeScript 5 reads its tsconfig, on TypeScript 6. Every entry is
 * a difference between the two majors (TypeScript 6.0's `computedOptions` against 5.9's,
 * and its deprecations), applied only to options the tsconfig and its `extends` chain
 * leave unset, so the program is the one the application's own `tsc` builds:
 *
 *   target          TS 5: from `module` (node16/node18 ES2022, node20 ES2023, nodenext
 *                   ESNext), else ES5.           TS 6: the latest standard (ES2025).
 *   module          TS 5: ES2015 from target ES2015 up, else CommonJS.
 *                   TS 6: ES2015/ES2020/ES2022/ESNext by target.
 *   moduleResolution TS 5: node10 for CommonJS, node16 for node16-node20, nodenext,
 *                   bundler for preserve, else classic.
 *                   TS 6: bundler, except node16/nodenext and classic for AMD/UMD/System.
 *                   (bundler honours package.json `exports`, node10 does not: TS2307)
 *   esModuleInterop TS 5: true only for module node16-nodenext/preserve. TS 6: true (an
 *                   `import * as x` of an `export =` function is no longer callable)
 *   allowSyntheticDefaultImports TS 5: esModuleInterop, module System or bundler
 *                   resolution.                  TS 6: true
 *   strict          TS 5: false.                 TS 6: true (the strict family follows it)
 *   alwaysStrict    TS 5: follows `strict`.      TS 6: true (scripts in strict mode: TS1212)
 *   types           TS 5: every node_modules/@types package (`["*"]` in TS 6).
 *                   TS 6: none.
 *   noUncheckedSideEffectImports TS 5: false.    TS 6: true (TS2882)
 *   libReplacement  TS 5: true (@typescript/lib-* packages replace the lib files).
 *                   TS 6: false
 *   ignoreDeprecations "6.0": TypeScript 5 reports none of 6.0's deprecations (baseUrl,
 *                   moduleResolution node10/classic, target ES5, esModuleInterop or
 *                   allowSyntheticDefaultImports false, alwaysStrict false, outFile,
 *                   module AMD/UMD/System/None, downlevelIteration: TS5101/TS5107), and
 *                   several of the defaults above are among them. Options TypeScript 5.5
 *                   already removed stay errors, as they are in TypeScript 5.5+.
 *   rootDir         TS 5: the common directory of the emitted source files, when the
 *                   project is not composite. TS 6: the tsconfig's directory, and TS5011
 *                   where they differ and an outDir is set. Computed from the program
 *                   (the same computation TypeScript 6 does for TS5011), so it takes a
 *                   second program, built from the first.
 *
 * What no option turns off (a library type or checker change between the majors) stays a
 * TypeScript error; its help names the application's TypeScript (`typeScriptHelp`).
 *
 * TypeScript 4 applications are read with TypeScript 6's rules, not these (decided
 * 2026-12-15). No real application in corpus/real installs TypeScript 4 (24 install 5,
 * 17 install 6, 1 installs 7), so there is none to measure a gain on, and no TypeScript 4
 * compiler in the corpus cache to prove a table against. Nor would this table be
 * TypeScript 4's: its default target was ES3, which TypeScript 5.5 removed (no option
 * brings it back), and options it accepted (`suppressImplicitAnyIndexErrors`,
 * `importsNotUsedAsValues`, `keyofStringsOnly`, ...) are errors since 5.5 whatever is read.
 * A TypeScript 4 table needs its own diff (4.9's typescript.js against 6.0's) and an
 * application to check it on.
 */
const TYPESCRIPT_5 = {
  options(own) {
    const { ModuleKind: M, ScriptTarget: T, ModuleResolutionKind: R } = ts;
    const options = { ...own };
    const unset = (name) => options[name] === undefined;
    if (unset('target')) {
      options.target = { [M.Node16]: T.ES2022, [M.Node18]: T.ES2022, [M.Node20]: T.ES2023, [M.NodeNext]: T.ESNext }[own.module] ?? T.ES5;
    }
    if (unset('module')) options.module = options.target >= T.ES2015 ? M.ES2015 : M.CommonJS;
    const nodeModule = M.Node16 <= options.module && options.module <= M.NodeNext;
    if (unset('moduleResolution')) {
      options.moduleResolution = options.module === M.CommonJS ? R.Node10
        : options.module === M.NodeNext ? R.NodeNext
        : nodeModule ? R.Node16
        : options.module === M.Preserve ? R.Bundler
        : R.Classic;
    }
    if (unset('esModuleInterop')) options.esModuleInterop = nodeModule || options.module === M.Preserve;
    if (unset('allowSyntheticDefaultImports')) {
      options.allowSyntheticDefaultImports = options.esModuleInterop || options.module === M.System || options.moduleResolution === R.Bundler;
    }
    if (unset('strict')) options.strict = false;
    if (unset('alwaysStrict')) options.alwaysStrict = options.strict;
    if (unset('types')) options.types = ['*'];
    if (unset('noUncheckedSideEffectImports')) options.noUncheckedSideEffectImports = false;
    if (unset('libReplacement')) options.libReplacement = true;
    options.ignoreDeprecations = '6.0';
    return options;
  },

  /** The rootDir TypeScript 5 inferred, where TypeScript 6 would use another one. */
  rootDir(program, own) {
    if (own.rootDir !== undefined || own.composite) return undefined;
    const getCanonicalFileName = ts.createGetCanonicalFileName(ts.sys.useCaseSensitiveFileNames);
    const emitted = program.getSourceFiles()
      .filter((file) => !file.isDeclarationFile && ts.sourceFileMayBeEmitted(file, program))
      .map((file) => file.fileName);
    const inferred = ts.computeCommonSourceDirectoryOfFilenames(emitted, program.getCurrentDirectory(), getCanonicalFileName);
    if (!inferred) return undefined;
    // TypeScript 6's rootDir when unset: the tsconfig's directory.
    const tsconfigDir = path.dirname(own.configFilePath);
    const same = (a, b) => getCanonicalFileName(a.replace(/\/$/, '')) === getCanonicalFileName(b.replace(/\/$/, ''));
    return same(inferred, tsconfigDir) ? undefined : inferred;
  },
};

/** What a TypeScript error's help says about the TypeScript that read the tsconfig. */
function typeScriptHelp(installed, rules) {
  if (!installed) {
    return `no \`typescript\` is installed for the application: nest-ultrafast type-checks with its own TypeScript ${ts.version} and its defaults`;
  }
  if (rules) {
    return `the application installs TypeScript ${installed.version}: nest-ultrafast type-checks with TypeScript ${ts.version}, ` +
      'reading the tsconfig with TypeScript 5\'s defaults and rules; if the application\'s own `tsc` does not report ' +
      'this error, it comes from a TypeScript 5 -> 6 difference no compiler option turns off';
  }
  return undefined;
}

/** A program `nest build` would reject is reported as is and not translated. */
function reportTypeScript(diagnostics, bag, configPath, help) {
  for (const diagnostic of diagnostics) {
    const message = `TS${diagnostic.code}: ${ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n')}`;
    if (diagnostic.file && diagnostic.start !== undefined) {
      const { line, character } = diagnostic.file.getLineAndCharacterOfPosition(diagnostic.start);
      bag.inFile(diagnostic.file.fileName, Code.TYPESCRIPT, message, { line: line + 1, column: character + 1, help });
    } else {
      bag.inFile(configPath, Code.TYPESCRIPT, message, { help });
    }
  }
}
