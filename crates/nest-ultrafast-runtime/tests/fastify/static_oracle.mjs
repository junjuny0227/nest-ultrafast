// The oracle of tests/fastify_static.rs: generated `Range` headers through @fastify/send's
// `parseBytesRange()`, and the type its `mime` gives every extension that it or Express's
// mime-types knows. Prints one JSON object.
//
//   node static_oracle.mjs <directory whose node_modules is read>

import { createRequire } from 'node:module';
import path from 'node:path';

const root = createRequire(path.join(path.resolve(process.argv[2]), 'package.json'));
const staticRequire = createRequire(root.resolve('@fastify/static'));
const send = createRequire(staticRequire.resolve('@fastify/send'));
const { parseBytesRange } = send('./lib/parseBytesRange.js');
const { mime, isUtf8MimeType } = send('@fastify/send');
// It sets `mime.default_type`.
root('@fastify/static');
const express = createRequire(root.resolve('send'))('mime-types');

// mulberry32: the same inputs in every run.
let seed = 20261227;
const random = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const below = (n) => Math.floor(random() * n);
const pick = (list) => list[below(list.length)];
const PIECES = ['-', '-', '-', ',', ',', '0', '1', '2', '5', '9', '10', '11', '40', ' ', '+', 'x', '.', '=', '\t', '\u00a0', '99999999999999999999'];
const range = () => `${pick(['', '', '', ' '])}${below(12)}-${pick(['', below(14), below(14), below(14)])}`;
const ranges = Array.from({ length: 20000 }, () => {
  const size = pick([0, 1, 10, 10, 10, 30, 5000000000]);
  const header = 'bytes=' + (random() < 0.5
    ? Array.from({ length: 1 + below(5) }, range).join(',')
    : Array.from({ length: below(9) }, () => pick(PIECES)).join(''));
  return [size, header, parseBytesRange(size, header).map(({ start, end }) => [start, end])];
});

const extensions = [...new Set([...Object.keys(mime._types), ...Object.keys(express.types)])].sort();
const type = (name) => {
  const found = mime.getType(name) || mime.default_type;
  return isUtf8MimeType(found) ? `${found}; charset=utf-8` : found;
};
const FORMS = [(e) => `/d/a.${e}`, (e) => `/d.${e}/A.B.${e.toUpperCase()}`, (e) => `/d/.${e}`, (e) => `/d/${e}`, (e) => `/d/a.${e}.`, (e) => `/d/a.x${e}`, (e) => `/d/a.b\\c.${e}`, (e) => `/d/a\nb.${e}`];
const types = extensions.flatMap((e) => FORMS.map((form) => [form(e), type(form(e))]));

process.stdout.write(JSON.stringify({ ranges, types }));
