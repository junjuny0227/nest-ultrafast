// The rows of ./wire.mjs, per app: a name and the steps a client takes, each a string it
// sends (`ROW` stands for the row's number) or `FIN`, where it closes its side.

const JSON_TYPE = 'application/json';
const FORM = 'application/x-www-form-urlencoded';

/** A request head: `headers` as written, `Host` first. */
function head(method, target, ...headers) {
  return [`${method} ${target}?row=ROW HTTP/1.1`, 'Host: localhost', ...headers, '', ''].join('\r\n');
}

const post = (target, type, ...headers) => head('POST', target, ...(type ? [`Content-Type: ${type}`] : []), ...headers);
const length = (n) => `Content-Length: ${n}`;
const CHUNKED = 'Transfer-Encoding: chunked';
const chunk = (text) => `${text.length.toString(16)}\r\n${text}\r\n`;
/** A request after the one under test: whether the connection still serves. */
const NEXT = 'GET /?row=ROW HTTP/1.1\r\nHost: localhost\r\n\r\n';

/** A body of each kind, for the parsers of both adapters and for none. */
const TYPES = [['json', JSON_TYPE, '{"a":1}'], ['form', FORM, 'a=1&b=2'], ['text', 'text/plain', 'hello'], ['unread type', 'a/b', 'hello'], ['no type', '', 'hello']];

/** Bodies that end early or are not well formed. */
function broken(target) {
  return TYPES.flatMap(([kind, type, body]) => [
    { name: `${target}, ${kind}: a declared body that breaks off`, steps: [post(target, type, length(30)) + body, 'FIN'] },
    { name: `${target}, ${kind}: a declared body of which nothing comes`, steps: [post(target, type, length(30)), 'FIN'] },
    { name: `${target}, ${kind}: a chunked body that breaks off`, steps: [post(target, type, CHUNKED) + chunk(body), 'FIN'] },
    { name: `${target}, ${kind}: a chunk size that is no number`, steps: [`${post(target, type, CHUNKED)}zz\r\n`, NEXT] },
    { name: `${target}, ${kind}: a malformed second chunk`, steps: [post(target, type, CHUNKED) + chunk(body), 'zz\r\n', NEXT] },
    { name: `${target}, ${kind}: a chunk longer than its size`, steps: [`${post(target, type, CHUNKED)}2\r\n${body}\r\n0\r\n\r\n`, NEXT] },
  ]);
}

/** A whole body in one piece, in two, and after its head. */
function whole(target) {
  return TYPES.flatMap(([kind, type, body]) => [
    { name: `${target}, ${kind}: whole`, steps: [post(target, type, length(body.length)) + body, NEXT] },
    { name: `${target}, ${kind}: head, then half, then the rest`, steps: [post(target, type, length(body.length)), body.slice(0, 3), body.slice(3), NEXT] },
    { name: `${target}, ${kind}: chunked, head first`, steps: [post(target, type, CHUNKED), chunk(body.slice(0, 3)), chunk(body.slice(3)), '0\r\n\r\n', NEXT] },
    { name: `${target}, ${kind}: Expect: 100-continue`, steps: [post(target, type, length(body.length), 'Expect: 100-continue'), body, NEXT] },
    { name: `${target}, ${kind}: empty`, steps: [post(target, type, length(0)), NEXT] },
    { name: `${target}, ${kind}: chunked and empty`, steps: [`${post(target, type, CHUNKED)}0\r\n\r\n`, NEXT] },
    { name: `${target}, ${kind}: with a pipelined request`, steps: [post(target, type, length(body.length)) + body + NEXT] },
  ]);
}

/** Bodies over `limit`, declared and counted. */
function over(target, type, limit) {
  const big = 'x'.repeat(limit + 1);
  return [
    { name: `${target}, ${type}: declared over ${limit}, not sent`, steps: [post(target, type, length(limit + 1)), 'x', 'FIN'] },
    { name: `${target}, ${type}: declared over ${limit}, sent`, steps: [post(target, type, length(limit + 1)), big, NEXT] },
    { name: `${target}, ${type}: declared over ${limit}, Expect`, steps: [post(target, type, length(limit + 1), 'Expect: 100-continue'), big, NEXT] },
    { name: `${target}, ${type}: chunked over ${limit}, not ended`, steps: [post(target, type, CHUNKED) + chunk(big), chunk('x'), '0\r\n\r\n', NEXT] },
    { name: `${target}, ${type}: chunked over ${limit}, then broken off`, steps: [post(target, type, CHUNKED) + chunk(big), 'FIN'] },
    { name: `${target}, ${type}: exactly ${limit}`, steps: [post(target, type, length(limit)), big.slice(1), NEXT] },
  ];
}

/** Bodies nobody reads. */
function unread(name, start, more = []) {
  return [
    { name: `${name}: declared, not sent`, steps: [start(length(5)), 'hel', 'lo', NEXT] },
    { name: `${name}: declared, broken off after the answer`, steps: [start(length(5)), 'hel', 'FIN'] },
    { name: `${name}: chunked, not ended`, steps: [start(CHUNKED), chunk('hello'), '0\r\n\r\n', NEXT] },
    { name: `${name}: chunked, malformed after the answer`, steps: [start(CHUNKED), 'zz\r\n', NEXT] },
    { name: `${name}: Connection: close`, steps: [start(length(5), 'Connection: close'), 'hello'] },
    { name: `${name}: Expect: 100-continue`, steps: [start(length(5), 'Expect: 100-continue'), 'hello', NEXT] },
    ...more,
  ];
}

const upload = (target, ...headers) => post(target, 'multipart/form-data; boundary=x', ...headers);
const part = (name, file, body) => `--x\r\nContent-Disposition: form-data; name="${name}"${file ? `; filename="${file}"` : ''}\r\n\r\n${body}\r\n`;

function uploads() {
  const good = `${part('a', '', '1')}${part('file', 'f.txt', 'data')}--x--\r\n`;
  const large = `${part('file', 'f.txt', 'y'.repeat(2000))}--x--\r\n`;
  return [
    { name: 'multer: head, then the body in two', steps: [upload('/upload', length(good.length)), good.slice(0, 40), good.slice(40), NEXT] },
    { name: 'multer: chunked', steps: [upload('/upload', CHUNKED), chunk(good), '0\r\n\r\n', NEXT] },
    { name: 'multer: Expect: 100-continue', steps: [upload('/upload', length(good.length), 'Expect: 100-continue'), good, NEXT] },
    { name: 'multer: a declared body that breaks off', steps: [upload('/upload', length(good.length + 20)) + good.slice(0, 60), 'FIN'] },
    { name: 'multer: a whole form, then the declared body breaks off', steps: [upload('/upload', length(good.length + 20)) + good, 'FIN'] },
    { name: 'multer: a malformed chunk', steps: [upload('/upload', CHUNKED) + chunk(good.slice(0, 60)), 'zz\r\n', NEXT] },
    { name: 'multer: a file over its limit, whole', steps: [upload('/upload', length(large.length)) + large, NEXT] },
    { name: 'multer: a file over its limit, not ended', steps: [upload('/upload', length(large.length)), large.slice(0, 1500), large.slice(1500), NEXT] },
    { name: 'multer: no multipart body', steps: [post('/upload', 'a/b', length(5)), 'hello', NEXT] },
    { name: 'multer behind a closed guard', steps: [upload('/upload-guarded', length(good.length)), good, NEXT] },
  ];
}

const express = [
  ...broken('/body'),
  ...broken('/any'),
  ...broken('/nope'),
  ...whole('/body'),
  ...whole('/any'),
  ...unread('GET with a body', (...headers) => head('GET', '/', ...headers)),
  ...unread('an unread type', (...headers) => post('/body', 'a/b', ...headers)),
  ...unread('no route', (...headers) => post('/nope', 'a/b', ...headers)),
  ...unread('a closed guard', (...headers) => post('/guarded', 'a/b', ...headers)),
  ...unread('an exception', (...headers) => post('/conflict', 'a/b', ...headers)),
  ...uploads(),
];

const EARLY = [
  ...unread('middleware that answers', (...headers) => post('/early', JSON_TYPE, ...headers)),
  { name: 'middleware that goes on: json', steps: [post('/early', JSON_TYPE, length(7), 'X-Early: no'), '{"a":1}', NEXT] },
  { name: 'json in an unknown charset, not sent', steps: [post('/body', 'application/json; charset=latin1', length(7)), '{"a":1}', NEXT] },
  { name: 'json in an unknown encoding, not sent', steps: [post('/body', JSON_TYPE, length(7), 'Content-Encoding: x'), '{"a":1}', NEXT] },
  { name: 'json to a closed guard', steps: [post('/guarded', JSON_TYPE, length(7)), '{"a":1}', NEXT] },
  { name: 'json that does not parse', steps: [post('/body', JSON_TYPE, length(7)), '{"a":1x', NEXT] },
];

export const ROWS = {
  'wire-express': [...express, ...EARLY, ...over('/body', JSON_TYPE, 102400), ...over('/nope', FORM, 102400), ...over('/body', 'text/plain', 10)],
  'wire-mounted': [...express, ...over('/body', JSON_TYPE, 1024)],
  'wire-fastify': [
    ...broken('/body'),
    ...broken('/nope'),
    ...whole('/body'),
    ...unread('GET with a body', (...headers) => head('GET', '/', ...headers)),
    ...unread('an unread type', (...headers) => post('/body', 'a/b', ...headers)),
    ...unread('no route', (...headers) => post('/nope', 'a/b', ...headers)),
    { name: 'json to a closed guard', steps: [post('/guarded', JSON_TYPE, length(7)), '{"a":1}', NEXT] },
    { name: 'json that does not parse', steps: [post('/body', JSON_TYPE, length(7)), '{"a":1x', NEXT] },
    { name: 'a malformed URL, body not sent', steps: [`POST /%zz HTTP/1.1\r\nHost: a\r\nContent-Type: ${JSON_TYPE}\r\nContent-Length: 5\r\n\r\n`, 'hello', NEXT] },
    ...over('/body', JSON_TYPE, 1048576),
    ...over('/nope', FORM, 1048576),
    ...over('/body', 'text/plain', 1048576),
  ],
};
