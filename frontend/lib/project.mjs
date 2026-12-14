// Loads the application like `nest build` does: tsconfig.build.json (else tsconfig.json),
// nest-cli.json's sourceRoot/entryFile, and a full type check.
//
// The type check uses nest-ultrafast's own TypeScript (the frontend's dependency, 6.x), never
// the application's: the frontend needs the compiler API, which TypeScript 7 no longer has.
// What differs between TypeScript majors is how a tsconfig is read (defaults, deprecations,
// the inferred rootDir), so the tsconfig is read with the rules of the TypeScript major the
// application installs: see `TYPESCRIPT_5` below.

import fs from 'node:fs';
import path from 'node:path';

import ts from 'typescript';

import { Code } from './diagnostics.mjs';

/**
 * @returns {{ appDir: string, program: ts.Program, checker: ts.TypeChecker,
 *             entryFile: ts.SourceFile } | null}
 */
export function loadProject(appDir, bag) {
  const configPath = ['tsconfig.build.json', 'tsconfig.json']
    .map((name) => path.join(appDir, name))
    .find((candidate) => fs.existsSync(candidate));
  if (!configPath) {
    bag.inFile(path.join(appDir, 'tsconfig.json'), Code.PROJECT, 'no tsconfig.json in the application root');
    return null;
  }

  const installed = installedTypeScript(appDir);
  const rules = installed?.major === 5 ? TYPESCRIPT_5 : null;
  const report = (diagnostics) => reportTypeScript(diagnostics, bag, configPath, typeScriptHelp(installed, rules));

  const read = ts.readConfigFile(configPath, ts.sys.readFile);
  if (read.error) {
    report([read.error]);
    return null;
  }
  const parsed = ts.parseJsonConfigFileContent(read.config, ts.sys, path.dirname(configPath), undefined, configPath);
  if (parsed.errors.length > 0) {
    report(parsed.errors);
    return null;
  }

  // Emitting is allowed (in memory only, see loadorder.mjs): which imports survive in
  // the JavaScript decides the order Node loads the files in.
  const options = forInMemoryEmit(rules ? rules.options(parsed.options) : parsed.options);
  let program = ts.createProgram({ rootNames: parsed.fileNames, options });
  const rootDir = rules?.rootDir(program, parsed.options);
  if (rootDir) {
    program = ts.createProgram({ rootNames: parsed.fileNames, options: { ...options, rootDir }, oldProgram: program });
  }
  const errors = ts.getPreEmitDiagnostics(program).filter((d) => d.category === ts.DiagnosticCategory.Error);
  if (errors.length > 0) {
    report(errors);
    return null;
  }

  const { sourceRoot, entryFile } = readNestCli(appDir);
  const entryPath = path.join(appDir, sourceRoot, `${entryFile}.ts`);
  const entry = program.getSourceFile(entryPath);
  if (!entry) {
    bag.inFile(entryPath, Code.PROJECT, `entry file ${bag.relative(entryPath)} is not part of the TypeScript program`, {
      help: 'check `sourceRoot`/`entryFile` in nest-cli.json and `include` in tsconfig',
    });
    return null;
  }
  return { appDir, program, checker: program.getTypeChecker(), entryFile: entry };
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

function readNestCli(appDir) {
  const file = path.join(appDir, 'nest-cli.json');
  const config = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : {};
  return { sourceRoot: config.sourceRoot ?? 'src', entryFile: config.entryFile ?? 'main' };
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
