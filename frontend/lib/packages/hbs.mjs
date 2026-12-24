// hbs 4 on handlebars 4.7 (M22): the view engine of `app.setViewEngine('hbs')`.
//
// The binary renders the application's templates with its own port of a closed subset of
// Handlebars (crates/nest-ultrafast-runtime/src/packages/hbs/): text, comments,
// `{{path}}`, `{{{path}}}`, `{{&path}}`, `{{#if}}`, `{{#unless}}` and `{{#each}}` of one
// path with `{{else}}`, and `~`. Views are files read while the application runs, so the
// build reads the ones its routes name (`checkViews`) and refuses, at the line in the
// `.hbs` file, everything the port would refuse: `templateProblem` walks Handlebars' own
// syntax tree, from the installed handlebars. Both sides are compared on generated
// templates by crates/nest-ultrafast-runtime/tests/hbs.rs.
//
// Calls of hbs itself (`hbs.registerPartials()`, `hbs.registerHelper()`) are refused like
// those of any package without a reader: hbs has no types of its own (@types/hbs has).

import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';

import { Code } from '../diagnostics.mjs';
import { checkVersions, loadedPackageDir } from '../versions.mjs';

const SPECIFIER = 'hbs';
// 4.1.0 renders without `allowProtoMethodsByDefault` and `allowProtoPropertiesByDefault`.
const VERSIONS = ['>=4.1.1 <5.0.0'];

export const VIEW_HELP =
  "nest-ultrafast renders views with `app.setBaseViewsDir(path)`, `app.setViewEngine('hbs')` and `@Render('name')`: `.hbs` templates of text, comments, `{{path}}`, `{{{path}}}`, `{{#if path}}`, `{{#unless path}}`, `{{#each path}}`, `{{else}}` and `~`, without partials, custom helpers or arguments";

/** Names every object inherits: Handlebars finds them on its table of helpers. */
const OBJECT_NAMES = new Set(Object.getOwnPropertyNames(Object.prototype));
/** Handlebars' built-in helpers, which `{{name}}` calls before it looks at the data. */
const HELPERS = new Set(['blockHelperMissing', 'each', 'helperMissing', 'if', 'log', 'lookup', 'unless', 'with']);
const BLOCKS = new Set(['if', 'unless', 'each']);
const DATA = new Set(['index', 'key', 'first', 'last']);

/** What a template has that the port refuses, thrown out of the walk. */
class Refusal {
  constructor(loc, what) {
    this.loc = loc;
    this.what = what;
  }
}

/**
 * The first thing in `source` that the port does not render: `{ line, column, what }`
 * (1-based; with `syntax`, `what` is Handlebars' own message), or null. `handlebars` is the application's.
 */
export function templateProblem(handlebars, source) {
  let tree;
  try {
    if (source.includes('\0')) {
      const before = source.slice(0, source.indexOf('\0')).split(/\r\n?|\n/);
      return { line: before.length, column: before.at(-1).length + 1, what: 'a NUL character' };
    }
    tree = handlebars.parseWithoutProcessing(source);
  } catch (error) {
    const lines = String(error?.message ?? error).split('\n');
    const line = Number(/ on line (\d+)/.exec(lines[0])?.[1] ?? error?.lineNumber ?? 1);
    return { line, column: 1, syntax: true, what: lines.length > 1 ? lines.at(-1) : lines[0] };
  }
  const lines = source.split(/\r\n?|\n/);
  const written = ({ start }) => lines[start.line - 1]?.slice(start.column) ?? '';
  try {
    program(tree, written);
    return null;
  } catch (refusal) {
    if (!(refusal instanceof Refusal)) throw refusal;
    return { line: refusal.loc.start.line, column: refusal.loc.start.column + 1, what: refusal.what };
  }
}

function program(node, written, owner = null) {
  if (node.blockParams?.length > 0) throw new Refusal(owner.loc, 'block parameters (`as |name|`)');
  for (const statement of node.body) {
    switch (statement.type) {
      case 'ContentStatement':
      case 'CommentStatement':
        break;
      case 'MustacheStatement':
        mustache(statement);
        break;
      case 'BlockStatement':
        block(statement, written);
        break;
      case 'PartialStatement':
        throw new Refusal(statement.loc, `a partial (\`{{> ${statement.name.original ?? 'name'}}}\`)`);
      case 'PartialBlockStatement':
        throw new Refusal(statement.loc, `a partial block (\`{{#> ${statement.name.original ?? 'name'}}}\`)`);
      default:
        throw new Refusal(statement.loc, `a decorator (\`${statement.type === 'DecoratorBlock' ? '{{#*' : '{{*'} ${statement.path?.original ?? 'name'}}}\`)`);
    }
  }
}

function mustache(node) {
  const simple = pathOf(node.path);
  if (node.params.length > 0 || node.hash) throw new Refusal(node.loc, `a call of the helper \`${node.path.original}\` with arguments`);
  if (simple && HELPERS.has(node.path.original)) throw new Refusal(node.loc, `a call of the helper \`${node.path.original}\``);
}

function block(node, written) {
  const start = written(node.loc);
  if (start.startsWith('{{{{')) throw new Refusal(node.loc, `a raw block (\`{{{{${node.path.original}}}}}\`)`);
  if (/^\{\{~?\^/.test(start)) throw new Refusal(node.loc, `an inverse block (\`{{^${node.path.original}}}\`)`);
  if (node.path.type !== 'PathExpression' || !BLOCKS.has(node.path.original) || !pathOf(node.path)) {
    throw new Refusal(node.loc, `a block of \`${node.path.original}\` (only \`if\`, \`unless\` and \`each\` are supported)`);
  }
  if (node.params.length !== 1 || node.hash) throw new Refusal(node.loc, `\`{{#${node.path.original}}}\` with ${node.params.length === 0 ? 'no argument' : 'more than one argument'}`);
  pathOf(node.params[0]);
  program(node.program, written, node);
  if (node.inverse) program(node.inverse, written, node);
}

/** Checks a path; whether it is one name of the data itself (Handlebars' `simpleId`). */
function pathOf(node) {
  if (node.type === 'SubExpression') throw new Refusal(node.loc, 'a subexpression (`(helper ...)`)');
  if (node.type !== 'PathExpression') throw new Refusal(node.loc, `the literal \`${node.type === 'StringLiteral' ? `"${node.value}"` : node.original ?? node.type}\``);
  const { parts, depth, original } = node;
  for (const part of parts) {
    if (OBJECT_NAMES.has(part)) throw new Refusal(node.loc, `\`${part}\`, which every object inherits`);
    if (/[\\\]\n\r\u2028\u2029]/.test(part)) throw new Refusal(node.loc, 'a path segment with an escape or a line break');
  }
  if (node.data) {
    if (parts.length !== 1 || depth > 0 || !DATA.has(original.slice(1))) throw new Refusal(node.loc, `\`${original}\` (only \`@index\`, \`@key\`, \`@first\` and \`@last\` are supported)`);
    return false;
  }
  return parts.length === 1 && depth === 0 && !/^\.|this\b/.test(original);
}

/** The directory of the hbs Express loads (`require('hbs')` in express/lib/view.js), or null. */
export function hbsDir(project) {
  const platform = loadedPackageDir(path.dirname(project.entryFile.fileName), '@nestjs/platform-express');
  const express = platform && loadedPackageDir(platform, 'express');
  return express && loadedPackageDir(express, SPECIFIER);
}

/** Why the hbs Express loads cannot be used: a message, or null. */
export function hbsProblem(project) {
  const dir = hbsDir(project);
  if (!dir) return "the package `hbs` is not installed where Express loads view engines from, and nest-ultrafast renders views only as that package does";
  return checkVersions(hbs, dir);
}

/**
 * The views the routes name, looked up as Express does and parsed: what the port would
 * refuse is reported in the template. A view that is not there is no error of the build:
 * Nest answers its route with a 500, and so does the binary.
 *
 * `views` is what the bootstrap sets (`{ dirs: [[directory, ...], ...], engine }`),
 * `renders` the `@Render()` decorators read (`{ node, name }`).
 */
export function checkViews(project, views, renders, bag) {
  if (renders.length === 0) return;
  if (!views?.engine) {
    // Something else refused in the bootstrap may be the call itself.
    if (bag.hasErrors()) return;
    // Express loads the engine a view's own extension names (`page.hbs`), without a default.
    const problem = hbsProblem(project);
    for (const { node, name } of renders) {
      if (path.extname(name) === '') {
        bag.at(node, Code.DECORATOR, `\`@Render('${name}')\` without \`app.setViewEngine('hbs')\` in the bootstrap is not supported: the view has no extension, and Express no default engine to take one from (Node answers its route with a 500)`, { help: VIEW_HELP });
      } else if (problem) {
        bag.at(node, Code.PACKAGE, problem, { help: VIEW_HELP });
      }
    }
    if (bag.hasErrors()) return;
    views = views ?? { dirs: [] };
  }
  const dir = hbsDir(project);
  const handlebarsDir = dir && loadedPackageDir(dir, 'handlebars');
  if (!handlebarsDir) return; // `app.setViewEngine()` was refused
  const handlebars = createRequire(path.join(handlebarsDir, 'package.json'))(handlebarsDir);
  const isFile = (file) => fs.statSync(file, { throwIfNoEntry: false })?.isFile() ?? false;
  const files = new Set();
  const lists = views.dirs.length > 0 ? views.dirs : [[path.join(project.appDir, 'views')]];
  for (const dirs of lists) {
    const layout = dirs.map((root) => path.join(root, 'layout.hbs')).find(isFile);
    if (layout) files.add(layout);
    for (const { name } of renders) {
      const file = path.extname(name) ? name : `${name}.hbs`;
      const found = dirs
        .map((root) => path.resolve(root, file))
        .flatMap((full) => [full, path.join(path.dirname(full), path.basename(full, '.hbs'), 'index.hbs')])
        .find(isFile);
      if (found) files.add(found);
    }
  }
  for (const file of files) {
    const problem = templateProblem(handlebars, fs.readFileSync(file, 'utf8'));
    if (problem) bag.inFile(file, Code.PACKAGE, problem.syntax ? `Handlebars cannot parse this view: ${problem.what}` : `not supported in a view yet: ${problem.what}`, { line: problem.line, column: problem.column, help: VIEW_HELP });
  }
}

const hbs = {
  specifier: SPECIFIER,
  versions: VERSIONS,
  help: VIEW_HELP,
  runtime: [['handlebars', '>=4.7.6 <5.0.0']],
};

export default hbs;
