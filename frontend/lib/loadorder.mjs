// The order in which Node evaluates the application's files, and what a class reference
// in a decorator evaluates to at that moment.
//
// Decorators run while their file is evaluated: `@Module({ imports: [CatsModule] })` and
// a constructor's `design:paramtypes` read the classes they name right then. With a
// circular import between files, one of those files is still loading when the other
// one's decorators run, and the class it would export is not there yet: `undefined` in
// CommonJS (Nest then reports an undefined module or dependency), a `ReferenceError` in
// an ES module or for a class declared further down the same file. Nest's own errors for
// circular wiring come from exactly this, so the frontend reproduces it: it emits the
// program in memory (TypeScript decides which imports survive as `require`s or
// `import`s), walks them depth first from the entry file the way Node does, and records
// when each file's body runs.

import ts from 'typescript';

const CJS_REQUIRE = /\brequire\("((?:[^"\\]|\\.)*)"\)/g;
const ESM_IMPORT = /^\s*(?:import|export)\b[^'"]*?(?:\bfrom\s*)?["']([^"']+)["']/gm;

export class LoadOrder {
  constructor({ program, checker, entryFile }) {
    this.program = program;
    this.checker = checker;
    this.emitted = emitInMemory(program);
    this.bodyStart = new Map();
    this.done = new Map();
    let clock = 0;
    const visit = (file) => {
      this.bodyStart.set(file, null);
      for (const dependency of this.dependencies(file)) {
        if (!this.bodyStart.has(dependency)) visit(dependency);
      }
      this.bodyStart.set(file, clock++);
      this.done.set(file, clock++);
    };
    visit(entryFile);
  }

  /** The application files `file` loads, in the order of its emitted imports. */
  dependencies(file) {
    const text = this.emitted.get(file.fileName);
    if (text === undefined) return [];
    const pattern = this.isEsm(file) ? ESM_IMPORT : CJS_REQUIRE;
    const specifiers = [...text.matchAll(pattern)].map((match) => match[1]);
    const declarations = file.statements.filter(
      (s) => (ts.isImportDeclaration(s) || ts.isExportDeclaration(s)) && s.moduleSpecifier && ts.isStringLiteral(s.moduleSpecifier),
    );
    const files = [];
    for (const specifier of specifiers) {
      const declaration = declarations.find((d) => d.moduleSpecifier.text === specifier);
      const target = declaration && this.checker.getSymbolAtLocation(declaration.moduleSpecifier)?.valueDeclaration;
      if (target && ts.isSourceFile(target) && !target.isDeclarationFile && !files.includes(target)) files.push(target);
    }
    return files;
  }

  /**
   * What a reference to `target` (a class declaration) evaluates to when the
   * decorators of `host` (the class whose decorator or constructor metadata names it)
   * run: `'class'`, `'undefined'` (CommonJS, the file is still loading) or
   * `'ReferenceError'` (not initialized yet).
   */
  valueAt(host, target) {
    const hostFile = host.getSourceFile();
    const targetFile = target.getSourceFile();
    if (hostFile === targetFile) {
      // Classes are defined in source order; each one's decorators run right after it.
      return target.pos <= host.pos ? 'class' : 'ReferenceError';
    }
    const start = this.bodyStart.get(hostFile);
    const done = this.done.get(targetFile);
    if (start === undefined || start === null || done === undefined || done < start) return 'class';
    // A CommonJS file gets the other file's `exports` as far as it got: nothing yet. An
    // ES module reads a binding that is not initialized yet.
    return this.isEsm(hostFile) ? 'ReferenceError' : 'undefined';
  }

  /** Whether TypeScript emits `file` as an ES module (else CommonJS). */
  isEsm(file) {
    return isEsmFile(this.program, file);
  }
}

/** Whether TypeScript emits `file` as an ES module (else CommonJS). */
export function isEsmFile(program, file) {
  const { module, target } = program.getCompilerOptions();
  const kind = ts.ModuleKind;
  if (module >= kind.Node16 && module <= kind.NodeNext) return file.impliedNodeFormat === kind.ESNext;
  if (module === undefined) return (target ?? ts.ScriptTarget.ES5) >= ts.ScriptTarget.ES2015;
  return module >= kind.ES2015 && module <= kind.ESNext;
}

/** The JavaScript TypeScript emits for each file, without writing anything. */
function emitInMemory(program) {
  const emitted = new Map();
  for (const file of program.getSourceFiles()) {
    if (file.isDeclarationFile || program.isSourceFileFromExternalLibrary(file)) continue;
    program.emit(file, (name, text) => {
      if (/\.[cm]?js$/.test(name)) emitted.set(file.fileName, text);
    });
  }
  return emitted;
}
