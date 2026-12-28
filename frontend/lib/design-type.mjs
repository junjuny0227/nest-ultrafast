// The type a compiler writes for a parameter (`design:paramtypes`): what Nest hands a pipe as
// `metadata.metatype`, and what `ValidationPipe` goes by. It follows the type as it is
// written, not the type it is: `Dto['age']` and `keyof Dto` are `Object`. Which compiler runs,
// builder.mjs says:
//
//   tsc       `serializeTypeNode` (typescript.js, `createRuntimeTypeSerializer`). An alias, an
//             enum and an `import type` are what they stand for (`Function` for a class);
//             `string | null` is `Object` under `strictNullChecks`.
//   isolated  the same on one file alone (ts-loader's `transpileOnly`): what comes from
//             another file is `typeof X === "function" ? X : Object` when the program runs.
//   swc       crates/swc_ecma_transforms_proposal/src/decorators/legacy/metadata.rs, 1.13.21
//             to 1.16: it knows no types, only the enums of the same file. Every other name
//             is `typeof X === "undefined" ? Object : X`.

import ts from 'typescript';

import { compiled } from './builder.mjs';
import { classDeclarationOf, resolveSymbol } from './symbols.mjs';

const Kind = ts.SyntaxKind;

/** TypeScript's internal `TypeReferenceSerializationKind`, but for the classes (1). */
const REFERENCES = {
  0: 'Object', 2: 'undefined', 3: 'Number', 4: 'BigInt', 5: 'String', 6: 'Boolean', 7: 'Array', 8: 'Symbol', 9: 'Promise', 10: 'Function', 11: 'Object',
};

/**
 * What `console.log` prints for a class of the application, or null when that depends on
 * more than its declaration (static fields, which it prints too, or a decorator or a base
 * that is computed).
 */
export function classText(checker, declaration) {
  if (!declaration.name) return null;
  const isStatic = (member) => ts.canHaveModifiers(member) && ts.getModifiers(member)?.some((m) => m.kind === Kind.StaticKeyword);
  if (declaration.members.some((m) => ts.isClassStaticBlockDeclaration(m) || (ts.isPropertyDeclaration(m) && isStatic(m)))) return null;
  if (ts.getDecorators(declaration)?.length) return null;
  const base = declaration.heritageClauses?.find((c) => c.token === Kind.ExtendsKeyword)?.types[0].expression;
  if (!base) return `[class ${declaration.name.text}]`;
  const name = ts.isIdentifier(base) ? classDeclarationOf(checker, base)?.name?.text : null;
  return name ? `[class ${declaration.name.text} extends ${name}]` : null;
}

/** A type that is a value of the application, but no class: an enum, a schema. */
export const ownsValue = (type) => typeof type === 'object' && type.owns !== undefined;

/**
 * The name of a global (`'String'`), `'undefined'` (`void 0`), the symbol of the class (or
 * other constructor) the type names, or `{ owns }`: the symbol of another value, which swc
 * writes as it is.
 * @param host the class the parameter is in
 */
export function designType(project, typeNode, host) {
  const { metadata, serializer } = compiled(project.program);
  if (!metadata) return 'undefined';
  if (serializer === 'swc') return swcType(project, typeNode, host);
  return typeScriptType(project, typeNode, serializer === 'isolated' ? isolatedKind(project) : null);
}

/**
 * What a name in a type is when the program runs: a constructor's symbol, `{ owns }`, the
 * name of one of Node's globals, or null when there is nothing of that name.
 */
function runtimeValue(checker, name) {
  const first = ts.isIdentifier(name) ? name : ts.getFirstIdentifier(name);
  const local = checker.getSymbolAtLocation(first);
  const typeOnly = local?.declarations?.some(ts.isTypeOnlyImportOrExportDeclaration);
  // `export type { X }` on the way: the binding has nothing behind it.
  if (!typeOnly && local && checker.getTypeOnlyAliasDeclaration(local)) return null;
  const symbol = resolveSymbol(checker, ts.isQualifiedName(name) ? name.right : name);
  const declared = (s) => s?.declarations?.some((d) => !d.getSourceFile().isDeclarationFile || local.flags & ts.SymbolFlags.Alias);
  if (!typeOnly && declared(symbol) && symbol.flags & ts.SymbolFlags.Value) {
    const type = checker.getTypeOfSymbol(symbol);
    const called = type.getConstructSignatures().length > 0 || type.getCallSignatures().length > 0;
    return called ? symbol : { owns: symbol };
  }
  // An imported name is a binding even when nothing is behind it; one that the compiler
  // removed (a type, `import type`) leaves the global of that name.
  if (!typeOnly && local && local.flags & ts.SymbolFlags.Alias) return null;
  const path = name.getText().split('.');
  const value = path.reduce((object, key) => object?.[key], globalThis);
  return typeof value === 'function' ? path.at(-1) : null;
}

/** `serialize_type` of swc. */
function swcType({ checker }, typeNode, host) {
  if (!typeNode) return 'undefined';
  // What stands in the code as one name (`String`) can be in a union twice; the test of a
  // reference (`complex`) cannot.
  const complex = (type) => ({ complex: type });
  const skipped = (node) => (ts.isParenthesizedTypeNode(node) ? node.type : node);
  const isNull = (node) => ts.isLiteralTypeNode(node) && node.literal.kind === Kind.NullKeyword;
  const isString = (node) =>
    node.kind === Kind.StringKeyword ||
    node.kind === Kind.TemplateLiteralType ||
    (ts.isLiteralTypeNode(node) && (ts.isStringLiteral(node.literal) || ts.isNoSubstitutionTemplateLiteral(node.literal))) ||
    (ts.isUnionTypeNode(node) && node.types.every(isString));
  const several = (types) => {
    let found;
    for (const type of types) {
      const node = skipped(type);
      if (node.kind === Kind.NeverKeyword) continue;
      if (node.kind === Kind.UndefinedKeyword || isNull(node)) return 'Object';
      const one = serialize(node);
      if (one === 'Object') return one;
      if (found !== undefined && (typeof found !== 'string' || found !== one)) return 'Object';
      found = one;
    }
    return found ?? 'Object';
  };
  const reference = (name) => {
    if (ts.isIdentifier(name) && name.text === host?.name?.text) return 'Object';
    return complex(runtimeValue(checker, name) ?? 'Object');
  };
  const serialize = (node) => {
    if (isNull(node)) return complex('undefined');
    if (isString(node)) return 'String';
    switch (node.kind) {
      case Kind.VoidKeyword:
      case Kind.UndefinedKeyword:
      case Kind.NeverKeyword:
        return complex('undefined');
      case Kind.ParenthesizedType:
        return serialize(node.type);
      case Kind.FunctionType:
      case Kind.ConstructorType:
        return 'Function';
      case Kind.ArrayType:
      case Kind.TupleType:
        return 'Array';
      case Kind.TypePredicate:
      case Kind.BooleanKeyword:
        return 'Boolean';
      case Kind.NumberKeyword:
        return 'Number';
      case Kind.BigIntKeyword:
        return complex('BigInt');
      case Kind.SymbolKeyword:
        return 'Symbol';
      case Kind.LiteralType: {
        const literal = ts.isPrefixUnaryExpression(node.literal) ? node.literal.operand : node.literal;
        if (literal.kind === Kind.BigIntLiteral) return complex('BigInt');
        return literal.kind === Kind.NumericLiteral ? 'Number' : 'Boolean';
      }
      case Kind.UnionType:
      case Kind.IntersectionType:
        return several(node.types);
      case Kind.ConditionalType:
        return several([node.trueType, node.falseType]);
      case Kind.TypeReference:
        return reference(node.typeName);
      default:
        return 'Object';
    }
  };
  const type = (ts.isTypeReferenceNode(typeNode) && ts.isIdentifier(typeNode.typeName) && enumType(typeNode)) || serialize(typeNode);
  return type.complex ?? type;
}

/** `EnumMap`: an enum of the same file, by its name alone, or null. */
function enumType(reference) {
  let found = null;
  const kindOf = ({ initializer }) => {
    if (!initializer || (ts.isPrefixUnaryExpression(initializer) && initializer.operator === Kind.MinusToken)) return 'Number';
    if (ts.isNumericLiteral(initializer)) return 'Number';
    return ts.isStringLiteral(initializer) ? 'String' : 'Object';
  };
  const visit = (node) => {
    if (ts.isEnumDeclaration(node) && node.name.text === reference.typeName.text && node.members.length > 0) {
      const kinds = new Set(node.members.map(kindOf));
      found = kinds.size === 1 ? [...kinds][0] : 'Object';
    }
    ts.forEachChild(node, visit);
  };
  visit(reference.getSourceFile());
  return found;
}

/**
 * `getTypeReferenceSerializationKind` on a file by itself, as `transpileModule` has it: for
 * each name of a type, the kind.
 */
function isolatedKind({ program }) {
  const resolvers = new Map();
  return (name) => {
    const file = name.getSourceFile();
    if (!resolvers.has(file)) {
      const options = { ...program.getCompilerOptions(), isolatedModules: true, noLib: true, noResolve: true, lib: undefined, types: undefined, paths: undefined };
      const alone = ts.createSourceFile(file.fileName, file.text, file.languageVersion, true, ts.ScriptKind.TS);
      const host = {
        getSourceFile: (fileName) => (fileName === file.fileName ? alone : undefined),
        writeFile: () => {},
        getDefaultLibFileName: () => 'lib.d.ts',
        useCaseSensitiveFileNames: () => true,
        getCanonicalFileName: (fileName) => fileName,
        getCurrentDirectory: () => '',
        getNewLine: () => '\n',
        fileExists: (fileName) => fileName === file.fileName,
        readFile: () => '',
      };
      const checker = ts.createProgram([file.fileName], options, host).getTypeChecker();
      resolvers.set(file, { alone, resolver: checker.getEmitResolver(undefined, undefined, true) });
    }
    const { alone, resolver } = resolvers.get(file);
    const find = (node) => (node.kind === name.kind && node.getStart(alone) === name.getStart() && node.end === name.end ? node : ts.forEachChild(node, (child) => (child.pos <= name.pos && child.end >= name.end ? find(child) : undefined)));
    return resolver.getTypeReferenceSerializationKind(find(alone));
  };
}

/** `serializeTypeNode` of TypeScript; `kindOf`: the kind of a name, unless the whole program is known. */
function typeScriptType({ program, checker }, typeNode, kindOf) {
  const strictNullChecks = ts.getStrictOptionValue(program.getCompilerOptions(), 'strictNullChecks');
  const literal = (node) => {
    switch (node.kind) {
      case Kind.PrefixUnaryExpression:
        return literal(node.operand);
      case Kind.NumericLiteral:
        return 'Number';
      case Kind.BigIntLiteral:
        return 'BigInt';
      case Kind.TrueKeyword:
      case Kind.FalseKeyword:
        return 'Boolean';
      case Kind.NullKeyword:
        return 'undefined';
      default:
        return 'String';
    }
  };
  const several = (types, intersection) => {
    let found;
    for (const type of types) {
      const node = ts.skipTypeParentheses(type);
      if (node.kind === Kind.NeverKeyword) {
        if (intersection) return 'undefined';
        continue;
      }
      if (node.kind === Kind.UnknownKeyword) {
        if (!intersection) return 'Object';
        continue;
      }
      if (!strictNullChecks && (node.kind === Kind.UndefinedKeyword || (ts.isLiteralTypeNode(node) && node.literal.kind === Kind.NullKeyword))) continue;
      const one = serialize(node);
      if (one === 'Object' || (found !== undefined && found !== one)) return 'Object';
      found = one;
    }
    return found ?? 'undefined';
  };
  const serialize = (type) => {
    if (!type) return 'Object';
    const node = ts.skipTypeParentheses(type);
    switch (node.kind) {
      case Kind.VoidKeyword:
      case Kind.UndefinedKeyword:
      case Kind.NeverKeyword:
        return 'undefined';
      case Kind.FunctionType:
      case Kind.ConstructorType:
        return 'Function';
      case Kind.ArrayType:
      case Kind.TupleType:
        return 'Array';
      case Kind.TypePredicate:
        return node.assertsModifier ? 'undefined' : 'Boolean';
      case Kind.BooleanKeyword:
        return 'Boolean';
      case Kind.TemplateLiteralType:
      case Kind.StringKeyword:
        return 'String';
      case Kind.NumberKeyword:
        return 'Number';
      case Kind.BigIntKeyword:
        return 'BigInt';
      case Kind.SymbolKeyword:
        return 'Symbol';
      case Kind.LiteralType:
        return literal(node.literal);
      case Kind.IntersectionType:
        return several(node.types, true);
      case Kind.UnionType:
        return several(node.types, false);
      case Kind.ConditionalType:
        return several([node.trueType, node.falseType], false);
      case Kind.TypeOperator:
        return node.operator === Kind.ReadonlyKeyword ? serialize(node.type) : 'Object';
      case Kind.TypeReference: {
        const kind = kindOf ? kindOf(node.typeName) : checker.getEmitResolver(undefined, undefined, true).getTypeReferenceSerializationKind(node.typeName);
        if (kind === 0 && kindOf) {
          if (ts.findAncestor(node, ({ parent }) => parent && ts.isConditionalTypeNode(parent))) return 'Object';
          const value = runtimeValue(checker, node.typeName);
          return value === null || ownsValue(value) ? 'Object' : value;
        }
        return kind === 1 ? resolveSymbol(checker, node.typeName) : REFERENCES[kind];
      }
      default:
        return 'Object';
    }
  };
  return serialize(typeNode);
}
