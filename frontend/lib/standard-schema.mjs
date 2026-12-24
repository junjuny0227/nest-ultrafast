// Nest's Standard Schema support (M21): the schemas that `@Body({ schema })` (and
// `@Query`, `@Param`), `@SerializeOptions({ schema })` and
// `new StandardSchemaSerializerInterceptor(reflector, { schema })` name, read at build
// time from the top-level `const` each names (packages/zod.mjs, packages/valibot.mjs),
// as the IR's `schemas` (crates/nest-ultrafast-translate/src/ir.rs `SchemaDef`).
//
// A schema is the value its `const` holds when the decorator runs; the binary validates
// with the tree read from the initializer, which is the same schema because zod's and
// valibot's builders are pure and their schemas immutable (`z.config()` and valibot's
// global settings are refused by their package modules).

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { compileSchemaTransform } from './handler.mjs';
import { PACKAGES } from './packages/index.mjs';
import { namespaceOf, schemaConst } from './packages/schemas.mjs';
import { unwrap } from './packages/values.mjs';
import { packageExport, resolveSymbol } from './symbols.mjs';
import { checkVersions, packageDirOf } from './versions.mjs';

const SCHEMA_PACKAGES = () => PACKAGES.filter((pkg) => pkg.schema);

export const SCHEMA_HELP =
  "nest-ultrafast reads a `schema` (of `@Body()`, `@Query()`, `@Param()`, `@SerializeOptions()` or `StandardSchemaSerializerInterceptor`) at build time: it must name a top-level `const` initialized with a zod or valibot schema built from the supported functions";

/** Per program: the schemas read so far (the IR list) and each `const`'s index. */
const registries = new WeakMap();

function registry(program) {
  if (!registries.has(program)) registries.set(program, { list: [], byDeclaration: new Map() });
  return registries.get(program);
}

/** The IR's `schemas` of the program, in the order they were read. */
export function schemasOf(program) {
  return registries.get(program)?.list ?? [];
}

/**
 * The package and the callee of the builder a schema expression starts with
 * (`z.object` of `z.object({...}).optional()`), or null.
 */
function rootOf(checker, node) {
  node = unwrap(node);
  while (ts.isCallExpression(node)) {
    let callee = unwrap(node.expression);
    // A method of a schema: its receiver is the schema it starts from.
    const member = ts.isPropertyAccessExpression(callee) || ts.isElementAccessExpression(callee);
    if (member && !namespaceOf(checker, callee.expression)) {
      node = unwrap(callee.expression);
      continue;
    }
    // `z['object']()` names no symbol of its own: the package's reader refuses it.
    if (ts.isElementAccessExpression(callee)) callee = unwrap(callee.expression);
    const pkg = SCHEMA_PACKAGES().find((p) => packageExport(checker, callee, [p.specifier]));
    return pkg ? { pkg, callee } : null;
  }
  return null;
}

/**
 * The index of the schema `node` names (an identifier of a schema `const`), or null
 * after reporting at `node` (`code`). `host`: the class whose decorator names it, whose
 * definition must come after the `const`'s initialization.
 */
export function readSchema(project, bag, node, { code, host = null }) {
  const { checker, program } = project;
  const fail = (at, message, c = code, help = SCHEMA_HELP) => {
    bag.at(at, c, message, { help });
    return null;
  };
  node = unwrap(node);
  if (!ts.isIdentifier(node)) return fail(node, '`schema` must name a top-level `const` holding a zod or valibot schema here');
  const found = schemaConst(checker, node);
  if (found.problem) return fail(node, found.problem);
  const { declaration } = found;
  if (host && project.loads && project.loads.valueAt(host, declaration) !== 'class') {
    return fail(node, `\`${node.text}\` is not initialized yet when this decorator runs (its file has not loaded): Node would see \`undefined\` or throw`);
  }
  const reg = registry(program);
  if (reg.byDeclaration.has(declaration)) return reg.byDeclaration.get(declaration);
  reg.byDeclaration.set(declaration, null);
  const root = rootOf(checker, declaration.initializer);
  let tree = null;
  if (!root) {
    tree = followConst(project, bag, declaration, null, new Set());
    if (!tree) return null;
  } else {
    const dir = packageDirOf(resolveSymbol(checker, root.callee).declarations[0].getSourceFile().fileName, root.pkg.specifier);
    const problem = checkVersions(root.pkg, dir);
    if (problem) return fail(node, problem, Code.PACKAGE, root.pkg.help);
    tree = followConst(project, bag, declaration, root.pkg, new Set());
    if (!tree) return null;
  }
  const index = reg.list.length;
  reg.list.push({ name: declaration.name.text, source: bag.source(declaration.name), tree });
  reg.byDeclaration.set(declaration, index);
  return index;
}

/**
 * The tree of a schema `const` (`{ package, root }`), read with `pkg`'s reader (the
 * package its initializer starts with when null), or null after reporting.
 */
function followConst(project, bag, declaration, pkg, seen) {
  // Each `const` is read (and reported) once, however many schemas name it.
  const trees = registry(project.program).trees ??= new Map();
  if (trees.has(declaration) && !seen.has(declaration)) return trees.get(declaration);
  const tree = readConst(project, bag, declaration, pkg, seen);
  trees.set(declaration, tree);
  return tree;
}

function readConst(project, bag, declaration, pkg, seen) {
  const { checker } = project;
  if (seen.has(declaration)) {
    bag.at(declaration.name, Code.PACKAGE, `\`${declaration.name.text}\` refers to itself: a recursive schema is not supported`, { help: SCHEMA_HELP });
    return null;
  }
  seen.add(declaration);
  const initializer = unwrap(declaration.initializer);
  if (!pkg) {
    if (ts.isIdentifier(initializer)) {
      const found = schemaConst(checker, initializer);
      if (found.problem) {
        bag.at(initializer, Code.PACKAGE, found.problem, { help: SCHEMA_HELP });
        return null;
      }
      return followConst(project, bag, found.declaration, null, seen);
    }
    const root = rootOf(checker, initializer);
    if (!root) {
      bag.at(initializer, Code.PACKAGE, `\`${declaration.name.text}\` is not a zod or valibot schema nest-ultrafast reads: it must be built with zod's or valibot's functions in its initializer`, { help: SCHEMA_HELP });
      return null;
    }
    pkg = root.pkg;
  }
  const context = {
    checker,
    program: project.program,
    fail(node, message) {
      bag.at(node, Code.PACKAGE, message, { help: pkg.help });
      return null;
    },
    follow(identifier, specifier) {
      const found = schemaConst(checker, identifier);
      if (found.problem) return context.fail(identifier, found.problem);
      const root = rootOf(checker, found.declaration.initializer);
      if (root && root.pkg.specifier !== specifier) return context.fail(identifier, `\`${identifier.text}\` is a ${root.pkg.specifier} schema inside a ${specifier} schema: it is not supported`);
      const tree = followConst(project, bag, found.declaration, pkg, new Set(seen));
      return tree && tree.root;
    },
    transform(fn, help) {
      return compileSchemaTransform(project, fn, bag, help);
    },
  };
  const root = pkg.schema(context, initializer);
  return root && { package: pkg.specifier, root };
}
