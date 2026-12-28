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
// handler.mjs `newExpression()` consults (M12 slice 2: `Date`; slice 3: `Map`, `Set`).
// An object prototype's methods take receivers of that lib interface (RECEIVER_OBJECTS).
// A built-in that takes functions lists where in CALLBACKS: the frontend compiles them
// as arrow functions (IR `callbacks`; a top-level function of the application becomes an
// arrow that passes every argument on), the runtime calls them synchronously (slice 3:
// Map/Set `forEach`, `Array.from`; slice 4: array methods, `sort`, `JSON.stringify`).

import ts from 'typescript';

/**
 * The built-ins the runtime implements, by id. Node's (M12 slice 5) are declared in
 * @types/node: functions of `node:crypto` and `node:path` by module (`crypto.createHash`,
 * `path.join`), classes by name (`Hash.prototype.update`, `new URL`), `Buffer` and
 * `process` by their global (`Buffer.from`, `process.cwd`). `module.path` is the path of
 * a compiled module (`__dirname`, `fileURLToPath(import.meta.url)`, M20): no declaration
 * resolves to it, handler.mjs `modulePath` writes it.
 */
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
  'Array.from',
  'Array.prototype.at',
  'Array.prototype.concat',
  'Array.prototype.every',
  'Array.prototype.fill',
  'Array.prototype.findLast',
  'Array.prototype.findLastIndex',
  'Array.prototype.flat',
  'Array.prototype.flatMap',
  'Array.prototype.forEach',
  'Array.prototype.includes',
  'Array.prototype.indexOf',
  'Array.prototype.join',
  'Array.prototype.lastIndexOf',
  'Array.prototype.pop',
  'Array.prototype.reduce',
  'Array.prototype.reduceRight',
  'Array.prototype.reverse',
  'Array.prototype.shift',
  'Array.prototype.slice',
  'Array.prototype.sort',
  'Array.prototype.splice',
  'Array.prototype.toReversed',
  'Array.prototype.toSorted',
  'Array.prototype.unshift',
  'Object.entries',
  'Object.fromEntries',
  'Object.hasOwn',
  'Object.keys',
  'Object.values',
  'JSON.parse',
  'JSON.stringify',
  'new Map',
  'new Set',
  'Map.prototype.clear',
  'Map.prototype.delete',
  'Map.prototype.entries',
  'Map.prototype.forEach',
  'Map.prototype.get',
  'Map.prototype.has',
  'Map.prototype.keys',
  'Map.prototype.set',
  'Map.prototype.values',
  'Set.prototype.add',
  'Set.prototype.clear',
  'Set.prototype.delete',
  'Set.prototype.entries',
  'Set.prototype.forEach',
  'Set.prototype.has',
  'Set.prototype.keys',
  'Set.prototype.values',
  'Iterator.prototype.next',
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
  'class',
  'decodeURIComponent',
  'encodeURIComponent',
  'isFinite',
  'parseFloat',
  'crypto.createHash',
  'crypto.createHmac',
  'crypto.randomBytes',
  'crypto.timingSafeEqual',
  'Hash.prototype.update',
  'Hash.prototype.digest',
  'Hmac.prototype.update',
  'Hmac.prototype.digest',
  'Buffer.from',
  'Buffer.alloc',
  'Buffer.concat',
  'Buffer.byteLength',
  'Buffer.isBuffer',
  'Buffer.prototype.toString',
  'Buffer.prototype.toJSON',
  'Buffer.prototype.equals',
  'Buffer.prototype.subarray',
  'Buffer.prototype.slice',
  'Buffer.prototype.readUInt8',
  'Buffer.prototype.readUInt16LE',
  'Buffer.prototype.readUInt16BE',
  'Buffer.prototype.readUInt32LE',
  'Buffer.prototype.readUInt32BE',
  'Buffer.prototype.readUint8',
  'Buffer.prototype.readUint16LE',
  'Buffer.prototype.readUint16BE',
  'Buffer.prototype.readUint32LE',
  'Buffer.prototype.readUint32BE',
  'Buffer.prototype.readInt8',
  'Buffer.prototype.readInt16LE',
  'Buffer.prototype.readInt16BE',
  'Buffer.prototype.readInt32LE',
  'Buffer.prototype.readInt32BE',
  'fs.readFileSync',
  'module.path',
  'path.basename',
  'path.dirname',
  'path.extname',
  'path.isAbsolute',
  'path.join',
  'path.normalize',
  'path.relative',
  'path.resolve',
  'process.cwd',
  'new URL',
  'URL.canParse',
  'URL.prototype.toString',
  'URL.prototype.toJSON',
  'new URLSearchParams',
  'URLSearchParams.prototype.append',
  'URLSearchParams.prototype.delete',
  'URLSearchParams.prototype.get',
  'URLSearchParams.prototype.getAll',
  'URLSearchParams.prototype.has',
  'URLSearchParams.prototype.set',
  'URLSearchParams.prototype.toString',
  'Promise.allSettled',
  'Promise.race',
  'setTimeout',
  'setInterval',
  'clearTimeout',
  'clearInterval',
  'Timeout.prototype.close',
  'Timeout.prototype.hasRef',
  'Timeout.prototype.ref',
  'Timeout.prototype.refresh',
  'Timeout.prototype.unref',
]);

/**
 * Node's timer globals that take a callback (M17b): the callback is a function value the
 * runtime's timer thread runs later (handler.mjs `timerCall`); `clearTimeout`,
 * `clearInterval` and the `Timeout` methods above are ordinary built-ins.
 */
export const TIMERS = new Set(['setTimeout', 'setInterval']);

/** Interfaces of lib.*.d.ts that describe one object, not a prototype. */
const OBJECTS = new Set(['Math', 'JSON', 'Reflect', 'Atomics', 'Console']);

/** `ReadonlyArray.prototype.x` is `Array.prototype.x` at run time (and so on). */
const PROTOTYPE_OF = new Map([
  ['ReadonlyArray', 'Array'],
  ['ReadonlyMap', 'Map'],
  ['ReadonlySet', 'Set'],
]);

/**
 * Built-ins that take arrow functions: the argument `index` is compiled as a callback
 * of at most `maxParams` parameters, which the runtime calls synchronously (M12 slice 3).
 */
export const CALLBACKS = new Map([
  ['Map.prototype.forEach', { index: 0, maxParams: 3 }],
  ['Set.prototype.forEach', { index: 0, maxParams: 3 }],
  ['Array.from', { index: 1, maxParams: 2 }],
  ...['every', 'findLast', 'findLastIndex', 'flatMap', 'forEach'].map((name) => [`Array.prototype.${name}`, { index: 0, maxParams: 3 }]),
  ['Array.prototype.reduce', { index: 0, maxParams: 4 }],
  ['Array.prototype.reduceRight', { index: 0, maxParams: 4 }],
  // Optional: `sort()` without a comparator, `JSON.stringify(v, null, 2)`, `JSON.stringify(v, ['a'])`.
  ['Array.prototype.sort', { index: 0, maxParams: 2, optional: true }],
  ['Array.prototype.toSorted', { index: 0, maxParams: 2, optional: true }],
  ['JSON.stringify', { index: 1, maxParams: 2, optional: true }],
]);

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
/**
 * Prototypes of objects with an internal slot: the receiver's type must be one of these
 * lib interfaces (or `any`).
 */
const RECEIVER_OBJECTS = new Map([
  ['Date', ['Date']],
  ['Buffer', ['Buffer']],
  ['Hash', ['Hash', 'Hmac']],
  ['Hmac', ['Hash', 'Hmac']],
  ['URL', ['URL']],
  ['URLSearchParams', ['URLSearchParams']],
  ['Map', ['Map', 'ReadonlyMap']],
  ['Set', ['Set', 'ReadonlySet']],
  ['Iterator', ['MapIterator', 'SetIterator']],
  ['Timeout', ['Timeout', 'Timer']],
]);
/**
 * Owners whose methods a receiver typed `any` does not resolve to: their names (`get`,
 * `set`, `has`, `next`) are common on other objects, so such a call stays a diagnostic.
 */
const TYPED_ONLY = new Set(['Map', 'Set', 'Iterator', 'Buffer', 'Hash', 'Hmac', 'URL', 'URLSearchParams', 'Timeout']);

/** The lib types `for...of`, spreads, array patterns and `Array.from` iterate here besides arrays and strings. */
const ITERABLE_OBJECTS = new Set(['Map', 'ReadonlyMap', 'Set', 'ReadonlySet', 'MapIterator', 'SetIterator']);

/** Whether `type` is one of the lib's `Map`, `Set` or their iterators. */
export function isCollectionType(program, type) {
  return Boolean(ITERABLE_OBJECTS.has(type.symbol?.getName()) && type.symbol.declarations?.some((d) => isDefaultLibrary(program, d)));
}

/** Whether `type` has a `[Symbol.iterator]` method (an iterable of some kind). */
export function hasIterator(checker, type) {
  return checker.getPropertiesOfType(checker.getApparentType(type)).some((p) => String(p.escapedName).startsWith('__@iterator'));
}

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

/** Whether `declaration` is in Node's type declarations (`@types/node`). */
function isNodeTypes(declaration) {
  return Boolean(declaration && declaration.getSourceFile().fileName.split('\\').join('/').includes('/node_modules/@types/node/'));
}

/** The Node modules whose functions are ids of their own (`crypto.createHash`). */
const NODE_MODULES = new Set(['crypto', 'fs', 'url']);

/** Whether `declaration` is declared directly in a `declare module "name" { ... }`. */
function isModuleMember(declaration) {
  const block = declaration.parent;
  return Boolean(block && ts.isModuleBlock(block) && ts.isModuleDeclaration(block.parent) && ts.isStringLiteral(block.parent.name));
}

/** Whether `block` is the body of @types/node's `namespace path { ... }`. */
function isPathNamespace(block) {
  return Boolean(block && ts.isModuleBlock(block) && ts.isModuleDeclaration(block.parent) && ts.isIdentifier(block.parent.name) && block.parent.name.text === 'path');
}

/**
 * Whether `declaration` is one of Node's timer globals (`setTimeout`, `clearInterval`,
 * `setImmediate`, ...), which the global name calls. @types/node declares them in a
 * `global` block of the `timers` module up to 24.x (`declare module "timers" { global {
 * function setTimeout(...) } }`), and since 25.x in the top-level `declare global { ... }`
 * of `web-globals/timers.d.ts` (a module file, so not inside any `declare module`).
 */
function isTimersGlobal(declaration, moduleName) {
  const block = declaration.parent;
  if (!ts.isModuleBlock(block) || !ts.isModuleDeclaration(block.parent) || block.parent.name.text !== 'global') return false;
  if (moduleName === 'timers') return true;
  return moduleName === null && ts.isSourceFile(block.parent.parent) && block.parent.parent.fileName.split('\\').join('/').endsWith('/node_modules/@types/node/web-globals/timers.d.ts');
}

/**
 * The id of a built-in of Node that `declaration` (in @types/node) declares: a function of
 * a module (`crypto.createHash`), a member of a class (`new URL`, `URL.canParse`,
 * `Hash.prototype.digest`), of `PlatformPath` (`path.join`), of `NodeJS.Process`
 * (`process.cwd`), of `BufferConstructor` (`Buffer.from`) or of `Buffer`.
 */
function nodeIdOf(declaration) {
  if (!isNodeTypes(declaration)) return null;
  let moduleName = null;
  for (let node = declaration.parent; node; node = node.parent) {
    if (ts.isModuleDeclaration(node) && ts.isStringLiteral(node.name)) {
      moduleName = node.name.text.replace(/^node:/, '');
      break;
    }
  }
  const name = declaration.name && ts.isIdentifier(declaration.name) ? declaration.name.text : null;
  if (ts.isFunctionDeclaration(declaration) && name && isTimersGlobal(declaration, moduleName)) return { id: name, method: false };
  // @types/node 25+ declares `node:path`'s functions in `namespace path` (`export = path`),
  // where earlier releases had the `PlatformPath` interface.
  if (ts.isFunctionDeclaration(declaration) && name && moduleName === 'path' && isPathNamespace(declaration.parent)) return { id: `path.${name}`, method: false, path: true };
  // Only a function of the module itself: `namespace readFile { function __promisify__ }`
  // (what a `promisify(fs.readFile)` call resolves to) is no function of `fs`.
  if (ts.isFunctionDeclaration(declaration)) return name && NODE_MODULES.has(moduleName) && isModuleMember(declaration) ? { id: `${moduleName}.${name}`, method: false } : null;
  const owner = declaration.parent;
  if (owner && ts.isClassDeclaration(owner) && owner.name) {
    const cls = owner.name.text;
    if (ts.isConstructorDeclaration(declaration)) return { id: `new ${cls}`, method: false };
    if (!name) return null;
    if (declaration.modifiers?.some((m) => m.kind === ts.SyntaxKind.StaticKeyword)) return { id: `${cls}.${name}`, method: false };
    return { id: `${cls}.prototype.${name}`, method: true, owner: cls };
  }
  if (owner && ts.isInterfaceDeclaration(owner)) {
    const iface = owner.name.text;
    if (iface === 'BufferConstructor' && ts.isConstructSignatureDeclaration(declaration)) return { id: 'new Buffer', method: false };
    if (!name) return null;
    if (iface === 'PlatformPath') return { id: `path.${name}`, method: false, path: true };
    if (iface === 'Process') return { id: `process.${name}`, method: false };
    if (iface === 'BufferConstructor') return { id: `Buffer.${name}`, method: false };
    if (iface === 'Buffer') return { id: `Buffer.prototype.${name}`, method: true, owner: 'Buffer' };
    // `NodeJS.Timeout` (and the deprecated `NodeJS.Timer` it extends).
    if (iface === 'Timeout' || iface === 'Timer') return { id: `Timeout.prototype.${name}`, method: true, owner: 'Timeout' };
  }
  return null;
}

/**
 * Whether `receiver` (of `receiver.join(...)`, `receiver.sep`) is `path.win32`: its
 * functions are typed like the POSIX ones but differ, and are not reproduced.
 */
export function isWin32Path(checker, receiver) {
  if (!receiver) return false;
  if (ts.isPropertyAccessExpression(receiver) && receiver.name.text === 'win32') return true;
  let symbol = checker.getSymbolAtLocation(receiver);
  // @types/node 25+ exports `win32` as an alias of the POSIX namespace (`path as win32`):
  // the name is only seen on the way through the aliases.
  for (let depth = 0; symbol && symbol.flags & ts.SymbolFlags.Alias && depth < 16; depth++) {
    if (symbol.getName() === 'win32' && symbol.declarations?.some((d) => isNodeTypes(d))) return true;
    symbol = checker.getImmediateAliasedSymbol(symbol);
  }
  return symbol?.getName() === 'win32' && isNodeTypes(symbol.declarations?.[0]);
}

/**
 * The id of the built-in `declaration` declares (a member of a lib.*.d.ts interface or
 * a global function), with whether it is a prototype method; null for anything else.
 */
function idOf(program, declaration) {
  if (!isDefaultLibrary(program, declaration)) return nodeIdOf(declaration);
  if (ts.isFunctionDeclaration(declaration) && declaration.name) return { id: declaration.name.text, method: false };
  const owner = declaration.parent;
  // `declare var URL: { new (...): URL; canParse(...): boolean }` (lib.dom.d.ts).
  if (owner && ts.isTypeLiteralNode(owner) && ts.isVariableDeclaration(owner.parent) && ts.isIdentifier(owner.parent.name)) {
    const variable = owner.parent.name.text;
    if (ts.isConstructSignatureDeclaration(declaration)) return { id: `new ${variable}`, method: false };
    const member = declaration.name && ts.isIdentifier(declaration.name) ? declaration.name.text : null;
    return member ? { id: `${variable}.${member}`, method: false } : null;
  }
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

const isRawData = ({ aliasSymbol: alias }) => alias?.name === 'RawData' && Boolean(alias.declarations?.some((d) => /\/node_modules\/(@types\/)?ws\//.test(d.getSourceFile().fileName)));

/**
 * The built-in a call expression calls: `{ id, method, owner, dynamic }`, or null when
 * the callee is not one. A method called on a receiver typed `any` has no declaration:
 * it resolves by name to a supported prototype method (`dynamic`), dispatched on the
 * value at run time.
 */
export function builtinOf(checker, program, node, receiverIsAny) {
  const declaration = checker.getResolvedSignature(node)?.getDeclaration();
  const callee = node.expression;
  // ws types the data of a message as one of three; it is a `Buffer` unless `binaryType` is
  // set, which is refused.
  if (ts.isPropertyAccessExpression(callee) && callee.name.text === 'toString' && isRawData(checker.getTypeAtLocation(callee.expression))) {
    return { id: 'Buffer.prototype.toString', method: true, owner: 'Buffer', dynamic: true };
  }
  const found = declaration ? idOf(program, declaration) : null;
  if (found) return found;
  if (!declaration && receiverIsAny && ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.name)) {
    const id = [...SUPPORTED].find(
      (candidate) => candidate.includes('.prototype.') && candidate.endsWith(`.prototype.${callee.name.text}`) && !TYPED_ONLY.has(candidate.split('.')[0]),
    );
    if (id) return { id, method: true, owner: id.split('.')[0], dynamic: true };
  }
  return null;
}

/**
 * The built-in a call, `new` or tagged template of module-level code calls, for the rule of
 * what Node runs when a file loads (handler.mjs `moduleEffect`): `{ id }` with the id of
 * [`idOf`] (`Array.prototype.push`, `Object.assign`, `path.join`), or a name of Node's types
 * for one it has none of (`fs.writeFileSync`, `EventEmitter.prototype.setMaxListeners`);
 * null when the callee is not declared by lib.*.d.ts or @types/node.
 */
export function loadTimeBuiltin(checker, program, node) {
  return loadTimeBuiltinOf(program, checker.getResolvedSignature(node)?.getDeclaration());
}

/** Whether `declaration` is the language's (lib.*.d.ts) or Node's (`@types/node`). */
export function isBuiltinDeclaration(program, declaration) {
  return Boolean(declaration) && (isDefaultLibrary(program, declaration) || isNodeTypes(declaration));
}

/**
 * [`loadTimeBuiltin`] of the declaration of a function (a signature, or the `declare var`
 * of a constructor such as `Boolean`, passed as a value): `{ id }`, or null.
 */
export function loadTimeBuiltinOf(program, declaration) {
  if (!declaration || !(isDefaultLibrary(program, declaration) || isNodeTypes(declaration))) return null;
  // `declare var Boolean: BooleanConstructor`: the constructor itself (`list.filter(Boolean)`).
  if (ts.isVariableDeclaration(declaration) && ts.isIdentifier(declaration.name)) return { id: declaration.name.text };
  const found = idOf(program, declaration);
  if (found) return { id: found.id };
  // A call through a function type of the lib (`PropertyDecorator`, a callback's type) calls
  // whatever function the value is, not a built-in.
  if (isDefaultLibrary(program, declaration)) return null;
  if (!(ts.isFunctionDeclaration(declaration) || ts.isMethodDeclaration(declaration) || ts.isMethodSignature(declaration) || ts.isConstructorDeclaration(declaration) || ts.isConstructSignatureDeclaration(declaration))) return null;
  // @types/node's other declarations: a function of a module, a member of a class or interface.
  const name = declaration.name && ts.isIdentifier(declaration.name) ? declaration.name.text : null;
  let moduleName = null;
  for (let at = declaration.parent; at; at = at.parent) {
    if (ts.isModuleDeclaration(at) && ts.isStringLiteral(at.name)) {
      moduleName = at.name.text.replace(/^node:/, '');
      break;
    }
  }
  const owner = declaration.parent;
  if ((ts.isClassDeclaration(owner) || ts.isInterfaceDeclaration(owner)) && owner.name) {
    if (ts.isConstructorDeclaration(declaration) || ts.isConstructSignatureDeclaration(declaration)) return { id: `new ${owner.name.text}` };
    const isStatic = declaration.modifiers?.some((m) => m.kind === ts.SyntaxKind.StaticKeyword);
    return { id: `${owner.name.text}${isStatic ? '' : '.prototype'}.${name}` };
  }
  return { id: moduleName && name ? `${moduleName}.${name}` : (name ?? '(built-in)') };
}

/**
 * The built-ins a module-level value may call without an effect Node would show (the
 * load-time rule of handler.mjs `moduleEffect`): each changes nothing outside the value
 * it returns, given its receiver or first argument as [`LOAD_TIME_MUTATES`] says. Any other
 * built-in (`Object.assign(defaults, ..)`, `list.push()`, `Reflect.set()`, `map.set()`,
 * `promise.then()`, `fs.writeFileSync()`, `setTimeout()`) counts as an effect.
 *
 * Audited entry by entry (0.15.0, repair 3); handler.mjs `LoadTime.builtin` checks what an
 * entry alone does not say:
 * - a function argument: an entry of [`LOAD_TIME_CALLS`] calls it before it returns, so its
 *   code is load-time code; any other entry with a parameter typed as a function may call it
 *   later (`crypto.randomBytes(n, cb)`, `crypto.randomInt(max, cb)`), so passing one is an
 *   effect, a value typed `any` or `unknown` included; `util.promisify(fn)` only keeps it;
 * - options that write: `fs.readFileSync()` only with no options, an encoding, or the flag
 *   `'r'`, `'rs'` or `'sr'` (`'w+'` truncates, `'a+'` creates), and not of a file
 *   descriptor (it moves its position); `structuredClone()` without `transfer` (it detaches
 *   the buffers; Node's types name it `worker_threads.structuredClone`, which is not listed);
 *   the other `fs` reads (`readdirSync({ recursive })` too) and `os`, `path`, `url` only read;
 * - arguments changed: `String.prototype.replace()`/`replaceAll()`/`match()` move the
 *   `lastIndex` of a sticky expression they are given (a literal without `y` keeps it);
 * - arguments iterated or converted, which may call the application's code (an iterator of
 *   `new Map(iterable)`, `Array.from()` or `Object.fromEntries()`, `toString()`/`valueOf()`
 *   of a conversion, a getter, `toJSON()` through `JSON.stringify()`, `[util.inspect.custom]`
 *   through `util.inspect()`/`util.format()`, `Symbol.replace` and its relatives through the
 *   `String` methods, a thenable through `Promise.resolve()`): Known differences, not checked.
 */
export const LOAD_TIME_PURE = new Set([
  // Values and conversions.
  'String', 'Number', 'Boolean', 'Symbol', 'BigInt', 'Array', 'Object', 'Date', 'RegExp', 'Error',
  'Symbol.for', 'Symbol.keyFor', 'String.fromCharCode', 'String.fromCodePoint', 'String.raw',
  'parseInt', 'parseFloat', 'isNaN', 'isFinite', 'encodeURI', 'encodeURIComponent', 'decodeURI', 'decodeURIComponent', 'escape', 'unescape', 'atob', 'btoa', 'structuredClone',
  'JSON.parse', 'JSON.stringify', 'Date.now', 'Date.parse', 'Date.UTC', 'Promise.resolve',
  ...['new Map', 'new Set', 'new WeakMap', 'new WeakSet', 'new WeakRef', 'new Date', 'new RegExp', 'new URL', 'new URLSearchParams', 'new TextEncoder', 'new TextDecoder', 'new ArrayBuffer', 'new Array', 'new Object'],
  ...['Error', 'TypeError', 'RangeError', 'SyntaxError', 'ReferenceError', 'EvalError', 'URIError', 'AggregateError'].map((name) => `new ${name}`),
  ...['Int8Array', 'Uint8Array', 'Uint8ClampedArray', 'Int16Array', 'Uint16Array', 'Int32Array', 'Uint32Array', 'Float32Array', 'Float64Array', 'BigInt64Array', 'BigUint64Array'].map((name) => `new ${name}`),
  // Reads of objects.
  ...['keys', 'values', 'entries', 'fromEntries', 'getOwnPropertyNames', 'getOwnPropertySymbols', 'getOwnPropertyDescriptor', 'getOwnPropertyDescriptors', 'getPrototypeOf', 'is', 'hasOwn', 'isFrozen', 'isSealed', 'isExtensible', 'groupBy', 'create'].map((name) => `Object.${name}`),
  ...['hasOwnProperty', 'isPrototypeOf', 'propertyIsEnumerable', 'toString', 'toLocaleString', 'valueOf'].map((name) => `Object.prototype.${name}`),
  'Array.from', 'Array.of', 'Array.isArray', 'Map.groupBy',
  ...['at', 'concat', 'entries', 'every', 'filter', 'find', 'findIndex', 'findLast', 'findLastIndex', 'flat', 'flatMap', 'forEach', 'includes', 'indexOf', 'join', 'keys', 'lastIndexOf', 'map', 'reduce', 'reduceRight', 'slice', 'some', 'toString', 'toReversed', 'toSorted', 'toSpliced', 'values', 'with'].map((name) => `Array.prototype.${name}`),
  ...['get', 'has', 'keys', 'values', 'entries', 'forEach'].flatMap((name) => [`Map.prototype.${name}`, `Set.prototype.${name}`]),
  'WeakMap.prototype.get', 'WeakMap.prototype.has', 'WeakSet.prototype.has', 'WeakRef.prototype.deref',
  ...['get', 'getAll', 'has', 'toString', 'keys', 'values', 'entries', 'forEach'].map((name) => `URLSearchParams.prototype.${name}`),
  'URL.canParse', 'URL.parse', 'URL.prototype.toString', 'URL.prototype.toJSON', 'TextEncoder.prototype.encode', 'TextDecoder.prototype.decode',
  // Node: paths, URLs of files, formatting, buffers, hashes, the machine.
  ...['basename', 'dirname', 'extname', 'format', 'isAbsolute', 'join', 'matchesGlob', 'normalize', 'parse', 'relative', 'resolve', 'toNamespacedPath'].map((name) => `path.${name}`),
  'url.fileURLToPath', 'url.pathToFileURL', 'url.format', 'util.format', 'util.inspect', 'util.promisify', 'util.isDeepStrictEqual',
  // Reads of files (a missing one throws: a Known difference like every `throw` at load time).
  ...['existsSync', 'readFileSync', 'statSync', 'lstatSync', 'readdirSync', 'realpathSync', 'accessSync'].map((name) => `fs.${name}`),
  ...['from', 'alloc', 'allocUnsafe', 'byteLength', 'compare', 'concat', 'isBuffer', 'isEncoding'].map((name) => `Buffer.${name}`),
  ...['toString', 'toJSON', 'equals', 'subarray', 'slice', 'includes', 'indexOf'].map((name) => `Buffer.prototype.${name}`),
  'crypto.createHash', 'crypto.createHmac', 'crypto.randomUUID', 'crypto.randomBytes', 'crypto.randomInt', 'crypto.timingSafeEqual',
  ...['arch', 'availableParallelism', 'cpus', 'endianness', 'freemem', 'homedir', 'hostname', 'loadavg', 'machine', 'networkInterfaces', 'platform', 'release', 'tmpdir', 'totalmem', 'type', 'uptime', 'userInfo', 'version'].map((name) => `os.${name}`),
]);

/**
 * Built-ins that change their receiver (`receiver`) or first argument (`argument`): an
 * effect only when that value is not one the same computation just made (`[3, 1].sort()`,
 * `Object.assign({}, defaults)`, `new Map().set(..)` change nothing else).
 */
export const LOAD_TIME_MUTATES = new Map([
  ...['push', 'pop', 'shift', 'unshift', 'splice', 'sort', 'reverse', 'fill', 'copyWithin'].map((name) => [`Array.prototype.${name}`, 'receiver']),
  ...['set', 'delete', 'clear'].map((name) => [`Map.prototype.${name}`, 'receiver']),
  ...['add', 'delete', 'clear'].map((name) => [`Set.prototype.${name}`, 'receiver']),
  ['WeakMap.prototype.set', 'receiver'], ['WeakMap.prototype.delete', 'receiver'], ['WeakSet.prototype.add', 'receiver'], ['WeakSet.prototype.delete', 'receiver'],
  ...['append', 'delete', 'set', 'sort'].map((name) => [`URLSearchParams.prototype.${name}`, 'receiver']),
  // `lastIndex` of a global or sticky expression.
  ['RegExp.prototype.exec', 'receiver'], ['RegExp.prototype.test', 'receiver'],
  ['Hash.prototype.update', 'receiver'], ['Hash.prototype.digest', 'receiver'], ['Hmac.prototype.update', 'receiver'], ['Hmac.prototype.digest', 'receiver'],
  ...['assign', 'freeze', 'seal', 'preventExtensions', 'defineProperty', 'defineProperties', 'setPrototypeOf'].map((name) => [`Object.${name}`, 'argument']),
]);

/**
 * Built-ins whose result is a value they just made (a receiver [`LOAD_TIME_MUTATES`] may
 * change). handler.mjs `LoadTime.fresh` narrows two: `Object(x)` (and `new Object(x)`) returns
 * `x` itself when it is an object, and `Buffer.from()` (like a typed array) of an
 * `ArrayBuffer` shares its memory.
 */
export const LOAD_TIME_FRESH = new Set([
  'Array', 'Object', 'Array.from', 'Array.of', 'JSON.parse', 'structuredClone', 'Object.entries', 'Object.keys', 'Object.values', 'Object.fromEntries', 'Object.create', 'Object.getOwnPropertyNames', 'Object.groupBy', 'Map.groupBy',
  ...['concat', 'filter', 'flat', 'flatMap', 'map', 'slice', 'toReversed', 'toSorted', 'toSpliced', 'with'].map((name) => `Array.prototype.${name}`),
  'String.prototype.split', 'String.prototype.match', 'RegExp.prototype.exec', 'crypto.createHash', 'crypto.createHmac', 'Buffer.from', 'Buffer.alloc', 'Buffer.concat',
]);

/**
 * Built-ins that call the functions passed to them before they return: such a function's
 * body is load-time code (an arrow's effects are the call's), as is a function of the
 * application passed by name.
 */
export const LOAD_TIME_CALLS = new Set([
  ...['every', 'filter', 'find', 'findIndex', 'findLast', 'findLastIndex', 'flatMap', 'forEach', 'map', 'reduce', 'reduceRight', 'some', 'sort', 'toSorted'].map((name) => `Array.prototype.${name}`),
  'Map.prototype.forEach', 'Set.prototype.forEach', 'URLSearchParams.prototype.forEach', 'Array.from', 'Object.groupBy', 'Map.groupBy', 'JSON.parse', 'JSON.stringify',
  'String.prototype.replace', 'String.prototype.replaceAll',
]);

/** Whether `id` is pure at load time: listed, or a method of strings, numbers, booleans, `Math` or reads of dates. */
export function isLoadTimePure(id) {
  if (LOAD_TIME_PURE.has(id)) return true;
  if (/^(String|Number|Boolean|BigInt|Symbol)\.prototype\./.test(id) || /^(Math|Number|BigInt)\.[A-Za-z]+$/.test(id)) return true;
  return /^Date\.prototype\.(get|to|valueOf)/.test(id);
}

/**
 * Why `found` cannot be called on `receiverType` (the receiver's type without `null` and
 * `undefined`): null when every part of it is a kind the method's prototype takes.
 */
export function receiverProblem(found, receiverType, program) {
  if (RECEIVER_OBJECTS.has(found.owner)) {
    const names = RECEIVER_OBJECTS.get(found.owner);
    const parts = receiverType.isUnion() ? receiverType.types : [receiverType];
    const isOwner = (part) =>
      part.flags & ts.TypeFlags.Any ||
      (names.includes(part.symbol?.getName()) && part.symbol.declarations?.some((d) => isDefaultLibrary(program, d) || isNodeTypes(d)));
    if (parts.every(isOwner)) return null;
    const what = found.owner === 'Iterator' ? 'an iterator of a `Map` or a `Set`' : `a \`${found.owner}\``;
    return `\`${found.id}()\` is supported on ${what} only here; this receiver may be another value`;
  }
  if (found.owner === 'Array') {
    const checker = program.getTypeChecker();
    const parts = receiverType.isUnion() ? receiverType.types : [receiverType];
    if (parts.every((part) => part.flags & ts.TypeFlags.Any || checker.isArrayType(part) || checker.isTupleType(part))) return null;
    return `\`${found.id}()\` is supported on arrays only here; this receiver may be another value`;
  }
  const kinds = RECEIVER_KINDS.get(found.owner);
  if (!kinds) return `\`${found.id}()\` is not supported yet`;
  const parts = receiverType.isUnion() ? receiverType.types : [receiverType];
  if (parts.every((part) => part.flags & (PRIMITIVE | ts.TypeFlags.Any))) return null;
  return `\`${found.id}()\` is supported on strings, numbers and booleans only yet; this receiver may be an object`;
}

/** The number (or string: `path.sep`) a constant such as `Math.PI` reads, or undefined. */
export function constantOf(checker, program, node) {
  const declaration = checker.getSymbolAtLocation(ts.isPropertyAccessExpression(node) ? node.name : node)?.declarations?.[0];
  // `PlatformPath`'s properties up to @types/node 24, `namespace path`'s `const`s from 25.
  const pathConstant =
    isNodeTypes(declaration) &&
    ((ts.isPropertySignature(declaration) && ts.isInterfaceDeclaration(declaration.parent) && declaration.parent.name.text === 'PlatformPath') ||
      (ts.isVariableDeclaration(declaration) && isPathNamespace(declaration.parent.parent?.parent)));
  if (pathConstant) {
    if (ts.isPropertyAccessExpression(node) && isWin32Path(checker, node.expression)) return undefined;
    return { sep: '/', delimiter: ':' }[declaration.name.getText()];
  }
  if (!isDefaultLibrary(program, declaration) || !ts.isPropertySignature(declaration)) return undefined;
  const owner = declaration.parent;
  if (!ts.isInterfaceDeclaration(owner)) return undefined;
  const object = owner.name.text === 'NumberConstructor' ? 'Number' : owner.name.text;
  return CONSTANTS.get(`${object}.${declaration.name.getText()}`);
}
