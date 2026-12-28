// Diagnostics: why an application cannot be translated. Codes are documented in
// docs/diagnostics.md; never reuse a code for a different meaning.

import path from 'node:path';

export const Code = Object.freeze({
  TYPESCRIPT: 'NU0000',
  DECORATOR: 'NU0001',
  ROUTE_PATH: 'NU0002',
  HANDLER_PARAMETERS: 'NU0003',
  HANDLER_BODY: 'NU0004',
  MODULE_METADATA: 'NU0005',
  BOOTSTRAP: 'NU0006',
  CLASS_MEMBER: 'NU0007',
  PROJECT: 'NU0008',
  WIRING: 'NU0009',
  PACKAGE: 'NU0010',
});

export class DiagnosticBag {
  constructor(appDir) {
    this.appDir = appDir;
    this.items = [];
  }

  hasErrors() {
    return this.items.length > 0;
  }

  /** A diagnostic at a TypeScript node. */
  at(node, code, message, { help } = {}) {
    const sourceFile = node.getSourceFile();
    const { line, character } = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile));
    this.push(code, message, this.relative(sourceFile.fileName), line + 1, character + 1, help);
  }

  /** A diagnostic at a file position (1-based), or at the start of a file. */
  inFile(file, code, message, { line = 1, column = 1, help } = {}) {
    this.push(code, message, this.relative(file), line, column, help);
  }

  /** Where a node is, for the IR's `source` fields. */
  source(node) {
    const sourceFile = node.getSourceFile();
    const { line, character } = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile));
    return { file: this.relative(sourceFile.fileName), line: line + 1, column: character + 1 };
  }

  relative(file) {
    return path.relative(this.appDir, file).split(path.sep).join('/');
  }

  /** Once per place: a base class is read again for each class that extends it. */
  push(code, message, file, line, column, help) {
    if (this.items.some((item) => item.line === line && item.column === column && item.file === file && item.code === code && item.message === message)) return;
    this.items.push(help ? { code, message, file, line, column, help } : { code, message, file, line, column });
  }
}
