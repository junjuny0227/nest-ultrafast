// The two plugins Nest's Fastify application registers itself (M23):
// `app.useStaticAssets({ root, prefix, ...options })` is @fastify/static and
// `app.setViewEngine({ engine: { handlebars }, templates })` with `@Render(name)` is
// @fastify/view. The runtime's `fastify/files.rs` and `fastify/views.rs` reproduce them;
// this file reads the options, which must be known when the application is built, and
// refuses every one that is not reproduced or with which the plugin fails the start.
//
// A view is rendered by the port of Handlebars that hbs.mjs describes, so its templates
// are checked by the same `templateProblem`, with the application's own handlebars.

import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';

import ts from 'typescript';

import { Code } from '../diagnostics.mjs';
import { FASTIFY_STATIC, FASTIFY_VIEW, HANDLEBARS, checkVersions, loadedPackageDir } from '../versions.mjs';
import { templateProblem } from './hbs.mjs';
import { FsPathValue, Problem, fsPath, literal, objectEntries, unwrap } from './values.mjs';

export const FASTIFY_STATIC_HELP =
  '`app.useStaticAssets({ root, prefix, ...options })` on Fastify takes an absolute path known when the application is built (`join`/`resolve` of `__dirname` or `process.cwd()`), a plain `prefix`, and the options `index` (`false` or an array), `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge` in milliseconds, `immutable`, `acceptRanges` and `decorateReply` of @fastify/static';
export const FASTIFY_VIEW_HELP =
  "on Fastify, nest-ultrafast renders views with `app.setViewEngine({ engine: { handlebars }, templates })`, `handlebars` being `import handlebars from 'handlebars'`, and `@Render('name')`: templates of text, comments, `{{path}}`, `{{{path}}}`, `{{#if path}}`, `{{#unless path}}`, `{{#each path}}`, `{{else}}` and `~`, without partials, custom helpers or arguments";

const BOOLEANS = ['acceptRanges', 'cacheControl', 'etag', 'immutable', 'lastModified'];
/** Options whose default may be written out. */
const DEFAULTS = { wildcard: true, redirect: false };

/** The value of an option, also of a shorthand `{ root }` that names a `const`. */
function valueOf(project, { node }) {
  if (!ts.isShorthandPropertyAssignment(node.parent)) return literal(project, node);
  const declaration = project.checker.getShorthandAssignmentValueSymbol(node.parent)?.declarations?.[0];
  const constant = declaration && ts.isVariableDeclaration(declaration) && declaration.initializer && declaration.parent.flags & ts.NodeFlags.Const;
  const value = constant ? literal(project, declaration.initializer) : null;
  return value === null || value instanceof Problem ? new Problem(node, `\`${node.text}\` is not a literal`) : value;
}

/** `loadPackage()` of the adapter: the plugin Node loads from @nestjs/platform-fastify. */
function pluginProblem(project, spec, method) {
  const platform = loadedPackageDir(path.dirname(project.entryFile.fileName), '@nestjs/platform-fastify');
  const dir = platform && loadedPackageDir(platform, spec.specifier);
  if (!dir) return `\`app.${method}()\` needs the package \`${spec.specifier}\`, which is not installed where @nestjs/platform-fastify loads it from`;
  return checkVersions(spec, dir);
}

/**
 * `app.useStaticAssets(options)`: the IR's `staticAssets` entry (`rootPath` is `root`,
 * `serveRoot` the prefix). `mounts` are the ones read before; `refuse(node, message, help,
 * code)` makes the diagnostic to throw.
 */
export function readFastifyStatic(project, node, mounts, refuse) {
  const no = (at, message) => refuse(at, message, FASTIFY_STATIC_HELP);
  const [optionsNode, ...more] = node.arguments;
  if (!optionsNode || more.length > 0) throw no(more[0] ?? node, '`app.useStaticAssets()` takes one options object on Fastify (`{ root, prefix }`): a path and options are the Express adapter\'s form');
  const entries = objectEntries(project, optionsNode);
  if (entries instanceof Problem) throw no(entries.node, `the options of \`app.useStaticAssets()\` on Fastify ${entries.message} (\`{ root, prefix }\`)`);
  const options = { useGlobalPrefix: false, exclude: [], dotfiles: 'allow' };
  let prefixNode = node;
  let decorates = true;
  for (const entry of entries) {
    const { key, keyNode, node: at } = entry;
    const known = ['root', 'prefix', 'index', 'extensions', 'dotfiles', 'maxAge', 'decorateReply'].includes(key) || BOOLEANS.includes(key) || key in DEFAULTS;
    if (!known) throw no(keyNode, `the option \`${key}\` of \`app.useStaticAssets()\` is not supported on Fastify yet`);
    const value = valueOf(project, entry);
    if (value instanceof Problem) throw no(value.node, `the option \`${key}\` of \`app.useStaticAssets()\`: ${value.message} (it must be known when the application is built)`);
    if (value === undefined && key !== 'root') continue;
    const must = (ok, what) => {
      if (!ok) throw no(at, `the option \`${key}\` of \`app.useStaticAssets()\` must be ${what} on Fastify here`);
    };
    if (key === 'root') {
      must(value instanceof FsPathValue || (typeof value === 'string' && path.posix.isAbsolute(value)), 'an absolute path, without which @fastify/static fails the start,');
      options.rootPath = fsPath(project, value);
    } else if (key === 'prefix') {
      const plain = typeof value === 'string' && (value === '' || (value.startsWith('/') && /^[A-Za-z0-9._~/-]+$/.test(value) && !/\/\/|\/\.\.?(?:\/|$)/.test(value)));
      must(plain, "a plain path that starts with a slash, such as '/public/',");
      if (value) options.serveRoot = value;
      prefixNode = at;
    } else if (key === 'index') {
      must(typeof value !== 'string', `\`false\` or an array of names (with a string, @fastify/static finds the index of \`/dir/\` but not of \`/dir\`)`);
      must(value === false || (Array.isArray(value) && value.every((name) => typeof name === 'string')), '`false` or an array of names');
      options.index = value || [];
    } else if (key === 'extensions') {
      must(Array.isArray(value) && value.every((name) => typeof name === 'string'), 'an array of strings');
      options.extensions = value;
    } else if (key === 'dotfiles') {
      must(['allow', 'deny', 'ignore'].includes(value), "'allow', 'deny' or 'ignore'");
      options.dotfiles = value;
    } else if (key === 'maxAge') {
      must(typeof value === 'number' && Number.isFinite(value), "a number of milliseconds (strings such as '1d' are not supported yet)");
      options.maxAge = value;
    } else if (key in DEFAULTS) {
      if (value !== DEFAULTS[key]) throw no(keyNode, `the option \`${key}: ${value}\` of \`app.useStaticAssets()\` is not supported on Fastify yet`);
    } else {
      must(typeof value === 'boolean', '`true` or `false`');
      if (key === 'decorateReply') decorates = value;
      else options[key] = value;
    }
  }
  if (!options.rootPath) throw no(optionsNode, '`app.useStaticAssets()` on Fastify needs a `root`: @fastify/static fails the start without one');
  const prefix = (options.serveRoot ?? '').replace(/\/$/, '');
  if (mounts.some((mount) => mount.prefix === prefix)) throw no(prefixNode, `a second \`app.useStaticAssets()\` with the prefix \`${prefix}/\` is not supported: Fastify's router takes one route \`${prefix}/*\``);
  if (decorates && mounts.some((mount) => mount.decorates)) {
    throw no(node, "a second `app.useStaticAssets()` without `decorateReply: false` is not supported on Fastify: @fastify/static decorates the reply once (`The decorator 'sendFile' has already been added!`)");
  }
  const problem = pluginProblem(project, FASTIFY_STATIC, 'useStaticAssets');
  if (problem) throw refuse(node, problem, FASTIFY_STATIC_HELP, Code.PACKAGE);
  mounts.push({ prefix, decorates });
  return options;
}

/** Whether `node` is the default import of handlebars (`import handlebars from 'handlebars'`). */
function isHandlebars(checker, node) {
  const symbol = ts.isShorthandPropertyAssignment(node.parent) ? checker.getShorthandAssignmentValueSymbol(node.parent) : checker.getSymbolAtLocation(node);
  const clause = symbol?.declarations?.[0];
  return Boolean(clause && ts.isImportClause(clause) && ts.isStringLiteral(clause.parent.moduleSpecifier) && clause.parent.moduleSpecifier.text === HANDLEBARS.specifier);
}

/**
 * `app.setViewEngine(options)`: `{ templates, dir, handlebarsDir }`, the IR's directory,
 * where the build finds it, and the application's handlebars.
 */
export function readFastifyViews(project, node, refuse) {
  const { checker } = project;
  const no = (at, message) => refuse(at, message, FASTIFY_VIEW_HELP);
  const [optionsNode, ...more] = node.arguments;
  if (!optionsNode || more.length > 0) throw no(more[0] ?? node, '`app.setViewEngine()` takes one options object on Fastify (`{ engine: { handlebars }, templates }`)');
  if (checker.getTypeAtLocation(optionsNode).flags & ts.TypeFlags.StringLike) {
    throw no(optionsNode, "`app.setViewEngine()` takes no string on Fastify (`{ engine: { handlebars }, templates }`): Nest ends the process there (`setViewEngine() doesn't support a string argument.`)");
  }
  const entries = objectEntries(project, optionsNode);
  if (entries instanceof Problem) throw no(entries.node, `the options of \`app.setViewEngine()\` on Fastify ${entries.message} (\`{ engine: { handlebars }, templates }\`)`);
  let templates = { base: 'cwd', path: '' };
  let engine = null;
  for (const entry of entries) {
    const { key, keyNode, node: at } = entry;
    if (key === 'engine') {
      const engines = objectEntries(project, at);
      if (engines instanceof Problem) throw no(engines.node, `the \`engine\` of \`app.setViewEngine()\` ${engines.message} (\`{ handlebars }\`)`);
      const other = engines.find((e) => e.key !== 'handlebars');
      if (other) throw no(other.keyNode, `the view engine \`${other.key}\` is not supported on Fastify: only \`handlebars\` is`);
      if (engines.length === 0) throw no(at, 'the `engine` of `app.setViewEngine()` is empty: `{ handlebars }` is supported');
      engine = unwrap(engines[0].node);
      if (!ts.isIdentifier(engine) || !isHandlebars(checker, engine)) throw no(engines[0].node, "the engine `handlebars` must be the package's default import here (`import handlebars from 'handlebars'`)");
    } else if (key === 'templates') {
      const value = valueOf(project, entry);
      if (value instanceof Problem) throw no(value.node, `the \`templates\` of \`app.setViewEngine()\`: ${value.message} (it must be known when the application is built)`);
      if (value === undefined || value === '') continue;
      if (typeof value !== 'string' && !(value instanceof FsPathValue)) throw no(at, 'the `templates` of `app.setViewEngine()` must be one path here');
      templates = typeof value === 'string' ? { base: 'given', path: value } : fsPath(project, value);
    } else {
      throw no(keyNode, `the option \`${key}\` of \`app.setViewEngine()\` is not supported on Fastify yet`);
    }
  }
  if (!engine) throw no(optionsNode, '`app.setViewEngine()` on Fastify needs an `engine` (`{ handlebars }`)');
  const handlebarsDir = loadedPackageDir(path.dirname(engine.getSourceFile().fileName), HANDLEBARS.specifier);
  const problem = pluginProblem(project, FASTIFY_VIEW, 'setViewEngine') ?? checkVersions(HANDLEBARS, handlebarsDir);
  if (problem) throw refuse(node, problem, FASTIFY_VIEW_HELP, Code.PACKAGE);
  // Paths relative to `process.cwd()` are looked up in the application's directory, where
  // it is started.
  return { templates, dir: path.resolve(project.appDir, templates.path), handlebarsDir };
}

/**
 * The views the routes name, where @fastify/view finds them, parsed: what the port would
 * refuse is reported in the template. A view that is not there is no error of the build
 * (Nest answers its route with a 500, and so does the binary). `views` is what
 * `readFastifyViews` read, or null; `renders` the `@Render()` decorators.
 */
export function checkFastifyViews(project, views, renders, bag) {
  if (renders.length === 0) return;
  if (!views) {
    // Something else refused in the bootstrap may be the call itself.
    if (bag.hasErrors()) return;
    for (const { node, name } of renders) {
      bag.at(node, Code.DECORATOR, `\`@Render('${name}')\` without \`app.setViewEngine()\` in the bootstrap is not supported on Fastify: Node answers its route with a 500 (Fastify's reply has no \`view()\` then)`, { help: FASTIFY_VIEW_HELP });
    }
    return;
  }
  const handlebars = createRequire(path.join(views.handlebarsDir, 'package.json'))(views.handlebarsDir);
  const files = new Set();
  for (const { name } of renders) {
    const extension = path.extname(name);
    const file = path.join(views.dir, path.dirname(name), path.basename(name, extension) + (extension || '.hbs'));
    if (fs.statSync(file, { throwIfNoEntry: false })?.isFile()) files.add(file);
  }
  for (const file of files) {
    const problem = templateProblem(handlebars, fs.readFileSync(file, 'utf8'));
    if (problem) bag.inFile(file, Code.PACKAGE, problem.syntax ? `Handlebars cannot parse this view: ${problem.what}` : `not supported in a view yet: ${problem.what}`, { line: problem.line, column: problem.column, help: FASTIFY_VIEW_HELP });
  }
}
