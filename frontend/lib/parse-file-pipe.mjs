// `ParseFilePipe` of @nestjs/common: `new ParseFilePipe({ validators, fileIsRequired,
// errorHttpStatusCode })`, the class by itself, and `new ParseFilePipeBuilder()
// .addMaxSizeValidator(...).addFileTypeValidator(...).build({ ... })`, with
// `new MaxFileSizeValidator({ maxSize, message, errorMessage })` and
// `new FileTypeValidator({ fileType, skipMagicNumbersValidation, fallbackToMimetype,
// overrideMimeType, errorMessage })` (crates/nest-ultrafast-runtime/src/packages/multer/
// parse_file.rs; without `skipMagicNumbersValidation` it detects the type from the
// file's bytes with the runtime's port of file-type, packages/file_type). The options
// are read as literals.
//
// Below @nestjs/common 12.5.0 (versions.mjs `FIXED_IN.parseFilePipe`) every form is
// refused, naming both releases: the pipe changed in 12.0.2 and 12.5.0 (12.5.0 validates
// a list of files one at a time, up to the first that fails), `FileTypeValidator` in
// 12.1.3, 12.2.0 and 12.3.0, and the file-type release it detects types with is 22.3.0
// only from 12.3.3 on (`FIXED_IN.fileTypeDetection`, which this refusal includes).

import ts from 'typescript';

import { constantStatus } from './handler.mjs';
import { packageExport } from './symbols.mjs';
import { FILE_TYPE_VALIDATOR, FIXED_IN, checkVersions, installedBefore, packageDirOf } from './versions.mjs';
import { resolveSymbol } from './symbols.mjs';
import { Problem, followConst, literal, objectEntries, unwrap } from './packages/values.mjs';

/** The statuses of Nest's `HttpErrorByCode`. */
const HTTP_ERROR_BY_CODE = new Set([400, 401, 403, 404, 405, 406, 408, 409, 410, 412, 413, 415, 418, 421, 422, 500, 501, 502, 503, 504, 505]);

export const PARSE_FILE_HELP =
  'nest-ultrafast reads `new ParseFilePipe({ validators, fileIsRequired, errorHttpStatusCode })`, `ParseFilePipe` by itself and `new ParseFilePipeBuilder().addMaxSizeValidator({ ... }).addFileTypeValidator({ ... }).build({ ... })`, with `MaxFileSizeValidator({ maxSize, message, errorMessage })` and `FileTypeValidator({ fileType, skipMagicNumbersValidation, fallbackToMimetype, overrideMimeType, errorMessage })` as literals';

const RELEASE_HELP = `nest-ultrafast reproduces \`ParseFilePipe\`, \`ParseFilePipeBuilder\` and their validators as ${FIXED_IN.parseFilePipe.specifier} ${FIXED_IN.parseFilePipe.version} and later run them`;

function common(checker, node) {
  return packageExport(checker, node, ['@nestjs/common']);
}

/** The installed @nestjs/common that declares `node`, or null. */
function commonDir(checker, node) {
  const declaration = resolveSymbol(checker, node)?.declarations?.[0];
  return declaration ? packageDirOf(declaration.getSourceFile().fileName, '@nestjs/common') : null;
}

/** Whether the @nestjs/common that declares `node` is 12.7.0 or later. */
function from1270(checker, node) {
  return !installedBefore(commonDir(checker, node), '12.7.0');
}

/**
 * Null after refusing `what` at `node` when the @nestjs/common that declares `reference`
 * is a release before `FIXED_IN.parseFilePipe`, else undefined.
 */
function refusedRelease(checker, reference, node, what, failPackage) {
  const fixed = FIXED_IN.parseFilePipe;
  const older = installedBefore(commonDir(checker, reference), fixed.version);
  if (!older) return undefined;
  return failPackage(node, `\`${what}\` of ${fixed.specifier} ${older}, before ${fixed.version}, validates uploaded files with other code (its file pipe and validators changed up to ${fixed.version}, and it detects types with another file-type release before 12.3.3), which nest-ultrafast does not reproduce: update ${fixed.specifier} to ${fixed.version} or later`, RELEASE_HELP);
}

/**
 * `node` as `ParseFilePipe`: the IR enhancer, null after `fail(node, message)` (or
 * `failPackage(node, message, help?)` for what the installed packages do not allow), or
 * undefined when it is none of its forms.
 */
export function readParseFilePipe(project, node, fail, failPackage) {
  const { checker } = project;
  node = unwrap(node);
  // `ParseFilePipe`: created by Nest with options `{}`.
  if (ts.isIdentifier(node) && common(checker, node)?.name === 'ParseFilePipe') {
    if (refusedRelease(checker, node, node, 'ParseFilePipe', failPackage) === null) return null;
    return { kind: 'parseFilePipe', options: { validators: [], from1270: from1270(checker, node) } };
  }
  if (ts.isNewExpression(node) && common(checker, node.expression)?.name === 'ParseFilePipe') {
    if (refusedRelease(checker, node.expression, node.expression, 'ParseFilePipe', failPackage) === null) return null;
    const [arg, ...rest] = node.arguments ?? [];
    if (rest.length > 0) return fail(rest[0], '`new ParseFilePipe()` takes one options object');
    const options = readOptions(project, arg, fail, true, failPackage);
    return options && { kind: 'parseFilePipe', options: { ...options, from1270: from1270(checker, node.expression) } };
  }
  // `new ParseFilePipeBuilder().add...().build(options)`
  if (ts.isCallExpression(node)) {
    const chain = [];
    let at = node;
    while (ts.isCallExpression(at) && ts.isPropertyAccessExpression(unwrap(at.expression))) {
      const callee = unwrap(at.expression);
      chain.unshift({ method: callee.name.text, call: at });
      at = unwrap(callee.expression);
    }
    if (!ts.isNewExpression(at) || common(checker, at.expression)?.name !== 'ParseFilePipeBuilder') return undefined;
    if (refusedRelease(checker, at.expression, at.expression, 'ParseFilePipeBuilder', failPackage) === null) return null;
    if ((at.arguments ?? []).length > 0) return fail(at.arguments[0], '`new ParseFilePipeBuilder()` takes no arguments');
    const last = chain.pop();
    if (!last || last.method !== 'build') return fail(node, '`ParseFilePipeBuilder` makes a pipe with `.build()` here');
    const validators = [];
    for (const { method, call } of chain) {
      const [arg, ...rest] = call.arguments;
      if (rest.length > 0) return fail(rest[0], `\`${method}()\` takes one options object`);
      let validator;
      if (method === 'addMaxSizeValidator') validator = readValidator(project, 'MaxFileSizeValidator', arg ?? call, fail, failPackage, unwrap(call.expression).name, at.expression);
      else if (method === 'addFileTypeValidator') validator = readValidator(project, 'FileTypeValidator', arg ?? call, fail, failPackage, unwrap(call.expression).name, at.expression);
      else if (method === 'addValidator') validator = readValidatorInstance(project, arg ?? call, fail, failPackage);
      else return fail(call, `\`${method}()\` of \`ParseFilePipeBuilder\` is not supported`);
      if (!validator) return null;
      validators.push(validator);
    }
    const [arg, ...rest] = last.call.arguments;
    if (rest.length > 0) return fail(rest[0], '`build()` takes one options object');
    const options = readOptions(project, arg, fail, false);
    return options && { kind: 'parseFilePipe', options: { ...options, validators, from1270: from1270(checker, at.expression) } };
  }
  return undefined;
}

/** `ParseFileOptions` (with `validators` when `withValidators`): the IR's, or null. */
function readOptions(project, node, fail, withValidators, failPackage) {
  const out = { validators: [] };
  if (!node || isNullish(project, node)) return out;
  const entries = objectEntries(project, node);
  if (entries instanceof Problem) return fail(entries.node, `the options of \`ParseFilePipe\` ${entries.message}`);
  for (const { key, keyNode, node: value } of entries) {
    if (key === 'fileIsRequired') {
      const v = literal(project, value);
      if (v === undefined || v === null) continue;
      if (typeof v !== 'boolean') return fail(value, '`fileIsRequired` must be `true` or `false` here');
      out.fileIsRequired = v;
    } else if (key === 'errorHttpStatusCode') {
      if (isNullish(project, value)) continue;
      const v = constantStatus(project.checker, unwrap(value));
      if (!HTTP_ERROR_BY_CODE.has(v)) return fail(value, '`errorHttpStatusCode` must be a status of Nest\'s `HttpErrorByCode` here (a number or an `HttpStatus` member)');
      out.errorHttpStatusCode = v;
    } else if (key === 'validators' && withValidators) {
      const list = unwrap(value);
      if (!ts.isArrayLiteralExpression(list)) return fail(value, '`validators` must be an array literal here');
      for (const element of list.elements) {
        const validator = readValidatorInstance(project, element, fail, failPackage);
        if (!validator) return null;
        out.validators.push(validator);
      }
    } else if (key === 'exceptionFactory') {
      return fail(keyNode, '`exceptionFactory` of `ParseFilePipe` is not supported yet');
    } else {
      return fail(keyNode, `\`${key}\` is not an option of \`ParseFilePipe\` that nest-ultrafast supports`);
    }
  }
  return out;
}

/** `new MaxFileSizeValidator({ ... })` or `new FileTypeValidator({ ... })`. */
function readValidatorInstance(project, node, fail, failPackage) {
  const inner = unwrap(node);
  const name = ts.isNewExpression(inner) ? common(project.checker, inner.expression)?.name : null;
  if (name !== 'MaxFileSizeValidator' && name !== 'FileTypeValidator') {
    return fail(node, 'a validator of `ParseFilePipe` must be `new MaxFileSizeValidator({ ... })` or `new FileTypeValidator({ ... })` here (a validator class of the application is not supported yet)');
  }
  const [arg, ...rest] = inner.arguments ?? [];
  if (rest.length > 0) return fail(rest[0], `\`new ${name}()\` takes one options object`);
  return readValidator(project, name, arg ?? inner, fail, failPackage, inner, inner.expression);
}

function isNullish(project, node) {
  const value = literal(project, node);
  return value === undefined || value === null;
}

/** A string option: the string, undefined when absent, or Problem after `fail`. */
function stringOption(project, node, key, fail) {
  const v = literal(project, node);
  if (v === undefined || v === null) return undefined;
  if (typeof v !== 'string') {
    fail(node, `\`${key}\` must be a string literal here (a function is not supported yet)`);
    return Problem;
  }
  return v;
}

/**
 * A `fileType` that is a regular expression: a literal without flags, made of what a
 * string `fileType` may hold plus `\/`, `\.` and `^`/`$` at the ends of an
 * alternative (`/^image\//`). Null, or a message.
 */
function regExpFileType(node) {
  const text = node.text;
  const end = text.lastIndexOf('/');
  if (end !== text.length - 1) return `\`fileType\` must be a regular expression without flags here (\`${text.slice(end + 1)}\`)`;
  const source = text.slice(1, end);
  if (!source.split('|').every((branch) => /^\^?(?:[A-Za-z0-9_\-. ]|\\\/|\\\.)*\$?$/.test(branch))) {
    return '`fileType` is a regular expression that nest-ultrafast reads only with letters, digits, `-`, `_`, ` `, `.`, `\\/`, `\\.` and `|` in it, and `^` or `$` at the ends of an alternative';
  }
  return null;
}

/** A boolean option: true, false, undefined when absent, or Problem after `fail`. */
function booleanOption(project, node, key, fail) {
  const v = literal(project, node);
  if (v === undefined || v === null) return undefined;
  if (typeof v !== 'boolean') {
    fail(node, `\`${key}\` must be \`true\` or \`false\` here`);
    return Problem;
  }
  return v;
}

/**
 * A validator's options object (`node`) of `new X()` or `builder.addX()` (`at`: that
 * expression or `addX`; `reference` is the `@nestjs/common` export it comes from): the IR
 * validator, or null.
 */
function readValidator(project, name, node, fail, failPackage, at, reference) {
  if (ts.isCallExpression(node) || ts.isNewExpression(node) || isNullish(project, node)) {
    return fail(node, `\`${name}\` needs its options object here`);
  }
  const entries = objectEntries(project, node);
  if (entries instanceof Problem) return fail(entries.node, `the options of \`${name}\` ${entries.message}`);
  if (name === 'MaxFileSizeValidator') {
    const out = { kind: 'maxSize', maxSize: null, message: null, errorMessage: null };
    for (const { key, keyNode, node: value } of entries) {
      if (key === 'maxSize') {
        const v = literal(project, value);
        if (typeof v !== 'number' || !Number.isFinite(v)) return fail(value, '`maxSize` must be a finite number literal here');
        out.maxSize = v;
      } else if (key === 'message' || key === 'errorMessage') {
        const v = stringOption(project, value, key, fail);
        if (v === Problem) return null;
        if (v !== undefined) out[key] = v;
      } else {
        return fail(keyNode, `\`${key}\` is not an option of \`MaxFileSizeValidator\` that nest-ultrafast supports`);
      }
    }
    if (out.maxSize === null) return fail(node, '`MaxFileSizeValidator` needs `maxSize` here');
    return out;
  }
  const out = {
    kind: 'fileType',
    fileType: null,
    regexp: false,
    errorMessage: null,
    skipMagicNumbersValidation: false,
    fallbackToMimetype: false,
    overrideMimeType: false,
  };
  for (const { key, keyNode, node: value } of entries) {
    if (key === 'fileType') {
      const regexp = followConst(project.checker, unwrap(value));
      if (ts.isRegularExpressionLiteral(regexp)) {
        const problem = regExpFileType(regexp);
        if (problem) return fail(value, problem);
        // `${fileType}` in the messages: `RegExp.prototype.toString`, `/source/flags`.
        out.fileType = regexp.text;
        out.regexp = true;
        continue;
      }
      const v = literal(project, value);
      if (v instanceof Problem || typeof v !== 'string') {
        return fail(value, '`fileType` must be a string or a regular expression literal here');
      }
      if (!/^[A-Za-z0-9/_\-. |]*$/.test(v)) {
        return fail(value, '`fileType` is a regular expression for `String.prototype.match`: nest-ultrafast reads letters, digits, `/`, `-`, `_`, ` `, `.` and `|` in it');
      }
      out.fileType = v;
    } else if (key === 'skipMagicNumbersValidation' || key === 'fallbackToMimetype' || key === 'overrideMimeType') {
      const v = booleanOption(project, value, key, fail);
      if (v === Problem) return null;
      if (v !== undefined) out[key] = v;
    } else if (key === 'errorMessage') {
      const v = stringOption(project, value, key, fail);
      if (v === Problem) return null;
      if (v !== undefined) out.errorMessage = v;
    } else {
      return fail(keyNode, `\`${key}\` is not an option of \`FileTypeValidator\` that nest-ultrafast supports`);
    }
  }
  if (out.fileType === null) return fail(node, '`FileTypeValidator` needs a `fileType` string here');
  if (!out.skipMagicNumbersValidation) {
    // `await import('file-type')` from @nestjs/common, which the runtime reproduces at
    // the versions it was tested against.
    const problem = checkVersions(FILE_TYPE_VALIDATOR, commonDir(project.checker, reference));
    if (problem) return failPackage(at, problem);
  }
  return out;
}
