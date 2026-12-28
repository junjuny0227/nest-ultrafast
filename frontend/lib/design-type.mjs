// The type TypeScript writes for a parameter (`design:paramtypes`), as its
// `serializeTypeNode` does it (typescript.js, `createRuntimeTypeSerializer`): what Nest
// hands a pipe as `metadata.metatype`, and what `ValidationPipe` goes by. It follows the
// type as it is written, not the type it is: `Dto['age']` and `keyof Dto` are `Object`,
// and so is `string | null` under `strictNullChecks`.

import ts from 'typescript';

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

/**
 * The name of a global (`'String'`), `'undefined'` (`void 0`), or the symbol of the
 * class (or other constructor) the type names.
 */
export function designType({ program, checker }, typeNode) {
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
        const kind = checker.getEmitResolver(undefined, undefined, true).getTypeReferenceSerializationKind(node.typeName);
        return kind === 1 ? resolveSymbol(checker, node.typeName) : REFERENCES[kind];
      }
      default:
        return 'Object';
    }
  };
  return serialize(typeNode);
}
