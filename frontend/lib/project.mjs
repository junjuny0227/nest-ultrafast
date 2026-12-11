// Loads the application like `nest build` does: tsconfig.build.json (else tsconfig.json),
// nest-cli.json's sourceRoot/entryFile, and a full type check.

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

  const read = ts.readConfigFile(configPath, ts.sys.readFile);
  if (read.error) {
    reportTypeScript([read.error], bag, configPath);
    return null;
  }
  const parsed = ts.parseJsonConfigFileContent(read.config, ts.sys, path.dirname(configPath), undefined, configPath);
  if (parsed.errors.length > 0) {
    reportTypeScript(parsed.errors, bag, configPath);
    return null;
  }

  // Emitting is allowed (in memory only, see loadorder.mjs): which imports survive in
  // the JavaScript decides the order Node loads the files in.
  const program = ts.createProgram({
    rootNames: parsed.fileNames,
    options: {
      ...parsed.options,
      noEmit: false,
      emitDeclarationOnly: false,
      incremental: false,
      composite: false,
      tsBuildInfoFile: undefined,
    },
  });
  const errors = ts.getPreEmitDiagnostics(program).filter((d) => d.category === ts.DiagnosticCategory.Error);
  if (errors.length > 0) {
    reportTypeScript(errors, bag, configPath);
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

function readNestCli(appDir) {
  const file = path.join(appDir, 'nest-cli.json');
  const config = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : {};
  return { sourceRoot: config.sourceRoot ?? 'src', entryFile: config.entryFile ?? 'main' };
}

/** A program `nest build` would reject is reported as is and not translated. */
function reportTypeScript(diagnostics, bag, configPath) {
  for (const diagnostic of diagnostics) {
    const message = `TS${diagnostic.code}: ${ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n')}`;
    if (diagnostic.file && diagnostic.start !== undefined) {
      const { line, character } = diagnostic.file.getLineAndCharacterOfPosition(diagnostic.start);
      bag.inFile(diagnostic.file.fileName, Code.TYPESCRIPT, message, { line: line + 1, column: character + 1 });
    } else {
      bag.inFile(configPath, Code.TYPESCRIPT, message);
    }
  }
}
