// What the installed socket.io-parser and engine.io-parser make of generated input, for
// tests/socketio.rs. Texts travel as arrays of UTF-16 units: some have halves of characters.
//
//   node parsers.mjs <directory whose node_modules is read>

import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';

import { packets } from './generated.mjs';

const root = createRequire(path.join(path.resolve(process.argv[2]), 'package.json'));
const ioRequire = createRequire(createRequire(root.resolve('@nestjs/platform-socket.io')).resolve('socket.io'));
const engineRequire = createRequire(ioRequire.resolve('engine.io'));
/** `version` of a package, whose `exports` may not have its package.json. */
const versionOf = (from, name) => {
  const file = from.resolve(name);
  const dir = file.slice(0, file.lastIndexOf(`node_modules/${name}/`) + `node_modules/${name}/`.length);
  return JSON.parse(readFileSync(`${dir}package.json`, 'utf8')).version;
};
const { Decoder, Encoder, PacketType } = ioRequire('socket.io-parser');
const { decodePayload, encodePayload } = engineRequire('engine.io-parser');

let seed = 24;
const random = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const below = (n) => Math.floor(random() * n);
const pick = (list) => list[below(list.length)];
const many = (max, make) => Array.from({ length: below(max + 1) }, make);
const { json, event, binary, mutated } = packets({ below, many, pick, random });
const units = (text) => Array.from({ length: text.length }, (_, i) => text.charCodeAt(i));
const wellFormed = (text) => text.toWellFormed();
const shown = (value) => wellFormed(JSON.stringify(value)).slice(0, 300);

const mapped = (packet) => {
  const { type, nsp, id, data } = packet;
  return wellFormed(JSON.stringify({ type, nsp, ...(id === undefined ? {} : { id: String(id) }), ...(data === undefined ? {} : { data }) }));
};
function decode(messages) {
  const decoder = new Decoder();
  const gives = [];
  let packet;
  decoder.on('decoded', (decoded) => { packet = decoded; });
  for (const message of messages) {
    packet = undefined;
    try { decoder.add(message); } catch (error) { gives.push(`error ${error.message}`); break; }
    gives.push(packet ? mapped(packet) : 'null');
  }
  return gives;
}

const CHARS = ['0', '1', '2', '3', '4', '5', '6', '7', '9', '/', ',', '-', '[', ']', '{', '}', '"', 'a', ' ', '\t', '\u00a0', '\ufeff', '.', 'e', 'null', '"x"', '["a"]', '["a",1]', '{"a":1}', '\ud800', '😀', '/chat', '1-', '["connect"]'];
const texts = () => pick([
  () => many(8, () => pick(CHARS)).join(''),
  () => pick('0123456') + many(6, () => pick(CHARS)).join(''),
  () => mutated().slice(1),
  () => event().slice(1),
  () => pick(['5', '6']) + pick(['1-', '2-', '1', '-', '1.0-', ' 1-', '1e0-', '10-', '11-', '0x1-', '01-']) + pick(['', '/chat,', '/a']) + pick(['', '1', ' ']) + JSON.stringify(['a', { _placeholder: pick([true, 1]), num: pick([0, 1, -1, 0.5, '0', null]) }]),
])();
const sequences = [
  ...Array.from({ length: 16000 }, () => [texts()]),
  ...Array.from({ length: 3000 }, () => {
    const [head, ...rest] = binary();
    return [head.slice(1), ...rest, ...(random() < 0.3 ? [pick([texts(), Buffer.from('x')])] : [])].slice(below(20) === 0 ? 1 : 0);
  }),
  // Deeper than 4.2.8 takes, and more than fits on V8's stack would only differ by version.
  ...[98, 99, 100, 101, 102].flatMap((depth) => [
    [`51-["a",${'['.repeat(depth)}{"_placeholder":true,"num":0}${']'.repeat(depth)}]`, Buffer.from('x')],
    [`2["a"${',1'.repeat(depth)}]`], [`31[1${',1'.repeat(depth)}]`], [`51-["a"${',1'.repeat(depth)}]`, Buffer.from('x')],
  ]),
];

const encoder = new Encoder();
const revive = (value) => {
  if (Array.isArray(value)) return value.map(revive);
  if (value === null || typeof value !== 'object') return value;
  const keys = Object.keys(value);
  if (keys.length === 1 && keys[0] === '$bytes') return Buffer.from(value.$bytes);
  if (keys.length === 1 && keys[0] === '$date') return new Date(value.$date);
  return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, revive(item)]));
};
const valued = (deep) => {
  if (random() < 0.15) return { $bytes: many(6, () => below(256)) };
  if (random() < 0.05) return { $date: pick([0, 1e12, 1.5]) };
  if (!deep || random() < 0.4) return json(1);
  return random() < 0.5 ? many(3, () => valued(deep - 1)) : Object.fromEntries(many(3, () => [pick(['a', 'b', '2', '1']), valued(deep - 1)]));
};
const hex = (data) => (typeof data === 'string' ? wellFormed(data) : data.toString('hex'));

const kinds = { open: 'Open', close: 'Close', ping: 'Ping', pong: 'Pong', message: 'Message', upgrade: 'Upgrade', noop: 'Noop', error: 'Error' };
const described = ({ type, data }) => {
  if (type === 'error' || data === undefined) return kinds[type];
  return typeof data === 'string' ? `${kinds[type]} ${wellFormed(data)}` : `${kinds[type]} bytes ${data.toString('hex')}`;
};
const BASE64 = ['A', 'Q', 'z', '9', '+', '/', '-', '_', '=', ' ', '\n', '*', 'é', 'AAAA', 'AQID'];

console.log(JSON.stringify({
  versions: { 'socket.io-parser': versionOf(ioRequire, 'socket.io-parser'), 'engine.io-parser': versionOf(engineRequire, 'engine.io-parser') },
  decode: sequences.map((messages) => ({
    given: messages.map((data) => (typeof data === 'string' ? { text: units(data) } : { bytes: [...data] })), shown: shown(messages), gives: decode(messages),
  })),
  payload: Array.from({ length: 4000 }, () => many(5, () => pick(['0', '1', '2', '3', '4', '5', '6', '7', 'b', '', 'x']) + pick([() => '', () => 'probe', () => event().slice(1), () => many(9, () => pick(BASE64)).join('')])()).join('\x1e')).map((text) => {
    const decoded = decodePayload(text);
    let back = '';
    encodePayload(decoded.filter(({ type }) => type !== 'error'), (encoded) => { back = encoded; });
    return { given: units(text), shown: shown(text), gives: [decoded.map(described), wellFormed(back)] };
  }),
  encode: Array.from({ length: 4000 }, () => {
    const data = [pick(['a', 'é']), ...many(3, () => valued(3))];
    const nsp = pick(['/', '/', '/chat', '/é']);
    const id = random() < 0.4 ? below(1e6) : null;
    const packet = { type: PacketType.EVENT, nsp, data: revive(data), ...(id === null ? {} : { id }) };
    return { given: units(JSON.stringify(data)), nsp, id, shown: shown(data), gives: encoder.encode(packet).map(hex) };
  }),
}));
