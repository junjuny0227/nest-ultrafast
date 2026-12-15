// The JavaScript standard library calls that translated code may make (M12): one
// registry, keyed by where TypeScript declares the called function, so that every
// built-in compiles to one IR node (`{ kind: 'builtin', id, this?, args, callee,
// prototypes }`), one LIR op (`Op::Builtin`) and one runtime entry
// (`nest_ultrafast_runtime::js::builtins::call`), the same in both backends.
//
// Ids name the function as JavaScript does: `String.prototype.trim` (a method of the
// `String` interface of lib.*.d.ts), `Math.max` (of the `Math` object), `Number.isFinite`
// (of `NumberConstructor`), `Boolean` (a call signature of `BooleanConstructor`),
// `encodeURIComponent` (a global function declaration). A call resolves to an id from
// its signature's declaration, never from the callee's text, so a method of the
// application named `trim` is not this `trim`.
//
// Extending it (later slices): add the id to SUPPORTED (and to the runtime's
// `builtins::IDS` and the LIR's `BUILTINS`; a Rust test keeps those two equal), widen
// RECEIVER_KINDS when a method takes another kind of receiver (Date, Map, arrays), and
// give REFUSED a precise message for a form that stays a diagnostic. Objects such as
// Date or Map are runtime values with an internal slot; their constructors resolve to
// `new Date` the same way (a construct signature of `DateConstructor`), which
// handler.mjs `newExpression()` consults (M12 slice 2: `Date`). An object prototype's
// methods take receivers of that lib interface (RECEIVER_OBJECTS).

import ts from 'typescript';

/** The built-ins the runtime implements, by id. */
export const SUPPORTED = new Set([
  'String.prototype.at',
  'String.prototype.charAt',
  'String.prototype.charCodeAt',
  'String.prototype.codePointAt',
  'String.prototype.concat',
  'String.prototype.endsWith',
  'String.prototype.includes',
  'String.prototype.indexOf',
  'String.prototype.lastIndexOf',
  'String.prototype.padEnd',
  'String.prototype.padStart',
  'String.prototype.repeat',
  'String.prototype.replace',
  'String.prototype.replaceAll',
  'String.prototype.slice',
  'String.prototype.split',
  'String.prototype.startsWith',
  'String.prototype.substr',
  'String.prototype.substring',
  'String.prototype.toLowerCase',
  'String.prototype.toString',
  'String.prototype.toUpperCase',
  'String.prototype.trim',
  'String.prototype.trimEnd',
  'String.prototype.trimStart',
  'String.prototype.valueOf',
  'Number.prototype.toFixed',
  'Number.prototype.toPrecision',
  'Number.prototype.toString',
  'Number.prototype.valueOf',
  'Boolean.prototype.toString',
  'Boolean.prototype.valueOf',
  'Number.isFinite',
  'Number.isInteger',
  'Number.isNaN',
  'Number.isSafeInteger',
  'Number.parseFloat',
  'Math.abs',
  'Math.ceil',
  'Math.floor',
  'Math.max',
  'Math.min',
  'Math.random',
  'Math.round',
  'Math.sign',
  'Math.sqrt',
  'Math.trunc',
  'Array.isArray',
  'new Date',
  'Date.UTC',
  'Date.parse',
  'Date.prototype.getDate',
  'Date.prototype.getDay',
  'Date.prototype.getFullYear',
  'Date.prototype.getHours',
  'Date.prototype.getMilliseconds',
  'Date.prototype.getMinutes',
  'Date.prototype.getMonth',
  'Date.prototype.getSeconds',
  'Date.prototype.getTime',
  'Date.prototype.getTimezoneOffset',
  'Date.prototype.getUTCDate',
  'Date.prototype.getUTCDay',
  'Date.prototype.getUTCFullYear',
  'Date.prototype.getUTCHours',
  'Date.prototype.getUTCMilliseconds',
  'Date.prototype.getUTCMinutes',
  'Date.prototype.getUTCMonth',
  'Date.prototype.getUTCSeconds',
  'Date.prototype.setDate',
  'Date.prototype.setFullYear',
  'Date.prototype.setHours',
  'Date.prototype.setMilliseconds',
  'Date.prototype.setMinutes',
  'Date.prototype.setMonth',
  'Date.prototype.setSeconds',
  'Date.prototype.setTime',
  'Date.prototype.setUTCDate',
  'Date.prototype.setUTCFullYear',
  'Date.prototype.setUTCHours',
  'Date.prototype.setUTCMilliseconds',
  'Date.prototype.setUTCMinutes',
  'Date.prototype.setUTCMonth',
  'Date.prototype.setUTCSeconds',
  'Date.prototype.toDateString',
  'Date.prototype.toISOString',
  'Date.prototype.toJSON',
  'Date.prototype.toString',
  'Date.prototype.toTimeString',
  'Date.prototype.toUTCString',
  'Date.prototype.valueOf',
  'Boolean',
  'decodeURIComponent',
  'encodeURIComponent',
  'isFinite',
  'parseFloat',
]);

/** Interfaces of lib.*.d.ts that describe one object, not a prototype. */
const OBJECTS = new Set(['Math', 'JSON', 'Reflect', 'Atomics', 'Console']);

/** `ReadonlyArray.prototype.x` is `Array.prototype.x` at run time. */
const PROTOTYPE_OF = new Map([['ReadonlyArray', 'Array']]);

const ICU = 'its result depends on ICU locale data (collation, CLDR), which nest-ultrafast does not reproduce';
const REGEXP = "it takes a regular expression, and nest-ultrafast has no engine with V8's `RegExp` semantics yet";
const FDLIBM = "V8 computes it with its own port of fdlibm, which nest-ultrafast has not ported (the platform's math library can differ in the last bit)";

/** Built-ins that stay a diagnostic, with why. */
export const REFUSED = new Map([
  ['String.prototype.localeCompare', ICU],
  ['String.prototype.toLocaleLowerCase', ICU],
  ['String.prototype.toLocaleUpperCase', ICU],
  ['String.prototype.toLocaleString', ICU],
  ['Number.prototype.toLocaleString', ICU],
  ['Date.prototype.toLocaleString', ICU],
  ['Date.prototype.toLocaleDateString', ICU],
  ['Date.prototype.toLocaleTimeString', ICU],
  ['String.prototype.normalize', "it needs the Unicode normalization data of Node's ICU, which nest-ultrafast does not have yet"],
  ['String.prototype.match', REGEXP],
  ['String.prototype.matchAll', REGEXP],
  ['String.prototype.search', REGEXP],
  ...['acos', 'acosh', 'asin', 'asinh', 'atan', 'atan2', 'atanh', 'cbrt', 'cos', 'cosh', 'exp', 'expm1', 'hypot', 'log', 'log10', 'log1p', 'log2', 'pow', 'sin', 'sinh', 'tan', 'tanh'].map(
    (name) => [`Math.${name}`, FDLIBM],
  ),
]);

/** Constants read as values (`Math.PI`), compiled to their number. */
const CONSTANTS = new Map(
  [
    ...['E', 'LN10', 'LN2', 'LOG10E', 'LOG2E', 'PI', 'SQRT1_2', 'SQRT2'].map((name) => [`Math.${name}`, Math[name]]),
    ...['EPSILON', 'MAX_SAFE_INTEGER', 'MAX_VALUE', 'MIN_SAFE_INTEGER', 'MIN_VALUE', 'NaN', 'NEGATIVE_INFINITY', 'POSITIVE_INFINITY'].map((name) => [
      `Number.${name}`,
      Number[name],
    ]),
  ],
);

/**
 * The kinds of receiver each prototype accepts at build time: the receiver's type must
 * be made of these (or `any`). The runtime still dispatches on the value, since a field
 * typed `string` can hold anything a JSON body sends.
 */
const RECEIVER_KINDS = new Map([
  ['String', ts.TypeFlags.StringLike],
  ['Number', ts.TypeFlags.NumberLike],
  ['Boolean', ts.TypeFlags.BooleanLike],
]);
const PRIMITIVE = ts.TypeFlags.StringLike | ts.TypeFlags.NumberLike | ts.TypeFlags.BooleanLike;
/** Prototypes of objects with an internal slot: the receiver's type must be that lib interface (or `any`). */
const RECEIVER_OBJECTS = new Set(['Date']);

/** The built-in prototypes (`ir::Prototype`) that have a property `name`. */
const PROTOTYPES = [
  ['string', String.prototype],
  ['array', Array.prototype],
  ['number', Number.prototype],
  ['boolean', Boolean.prototype],
  ['promise', Promise.prototype],
  ['object', Object.prototype],
];

export function prototypesWith(name) {
  return PROTOTYPES.filter(([, prototype]) => Object.hasOwn(prototype, name)).map(([kind]) => kind);
}

function isDefaultLibrary(program, declaration) {
  return Boolean(declaration && program.isSourceFileDefaultLibrary(declaration.getSourceFile()));
}

/**
 * The id of the built-in `declaration` declares (a member of a lib.*.d.ts interface or
 * a global function), with whether it is a prototype method; null for anything else.
 */
function idOf(program, declaration) {
  if (!isDefaultLibrary(program, declaration)) return null;
  if (ts.isFunctionDeclaration(declaration) && declaration.name) return { id: declaration.name.text, method: false };
  const owner = declaration.parent;
  if (!owner || !ts.isInterfaceDeclaration(owner)) return null;
  const interfaceName = owner.name.text;
  const constructor = interfaceName.endsWith('Constructor') ? interfaceName.slice(0, -'Constructor'.length) : null;
  if (ts.isCallSignatureDeclaration(declaration)) return constructor ? { id: constructor, method: false } : null;
  if (ts.isConstructSignatureDeclaration(declaration)) return constructor ? { id: `new ${constructor}`, method: false } : null;
  const name = declaration.name && ts.isIdentifier(declaration.name) ? declaration.name.text : null;
  if (!name) return null;
  if (constructor) return { id: `${constructor}.${name}`, method: false };
  if (OBJECTS.has(interfaceName)) return { id: `${interfaceName}.${name}`, method: false };
  return { id: `${PROTOTYPE_OF.get(interfaceName) ?? interfaceName}.prototype.${name}`, method: true, owner: PROTOTYPE_OF.get(interfaceName) ?? interfaceName };
}

/**
 * The built-in a call expression calls: `{ id, method, owner, dynamic }`, or null when
 * the callee is not one. A method called on a receiver typed `any` has no declaration:
 * it resolves by name to a supported prototype method (`dynamic`), dispatched on the
 * value at run time.
 */
export function builtinOf(checker, program, node, receiverIsAny) {
  const declaration = checker.getResolvedSignature(node)?.getDeclaration();
  const found = declaration ? idOf(program, declaration) : null;
  if (found) return found;
  const callee = node.expression;
  if (!declaration && receiverIsAny && ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.name)) {
    const id = [...SUPPORTED].find((candidate) => candidate.includes('.prototype.') && candidate.endsWith(`.prototype.${callee.name.text}`));
    if (id) return { id, method: true, owner: id.split('.')[0], dynamic: true };
  }
  return null;
}

/**
 * Why `found` cannot be called on `receiverType` (the receiver's type without `null` and
 * `undefined`): null when every part of it is a kind the method's prototype takes.
 */
export function receiverProblem(found, receiverType, program) {
  if (RECEIVER_OBJECTS.has(found.owner)) {
    const parts = receiverType.isUnion() ? receiverType.types : [receiverType];
    const isOwner = (part) =>
      part.flags & ts.TypeFlags.Any || (part.symbol?.getName() === found.owner && part.symbol.declarations?.some((d) => isDefaultLibrary(program, d)));
    if (parts.every(isOwner)) return null;
    return `\`${found.id}()\` is supported on a \`${found.owner}\` only here; this receiver may be another value`;
  }
  const kinds = RECEIVER_KINDS.get(found.owner);
  if (!kinds) return `\`${found.id}()\` is not supported yet`;
  const parts = receiverType.isUnion() ? receiverType.types : [receiverType];
  if (parts.every((part) => part.flags & (PRIMITIVE | ts.TypeFlags.Any))) return null;
  return `\`${found.id}()\` is supported on strings, numbers and booleans only yet; this receiver may be an object`;
}

/** The number a constant such as `Math.PI` reads, or undefined. */
export function constantOf(checker, program, node) {
  const declaration = checker.getSymbolAtLocation(ts.isPropertyAccessExpression(node) ? node.name : node)?.declarations?.[0];
  if (!isDefaultLibrary(program, declaration) || !ts.isPropertySignature(declaration)) return undefined;
  const owner = declaration.parent;
  if (!ts.isInterfaceDeclaration(owner)) return undefined;
  const object = owner.name.text === 'NumberConstructor' ? 'Number' : owner.name.text;
  return CONSTANTS.get(`${object}.${declaration.name.getText()}`);
}
