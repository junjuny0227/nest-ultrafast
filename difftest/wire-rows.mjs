// The rows of ./wire.mjs, per app and group: a name and the steps a client takes, each a
// string it sends (`ROW` stands for the row's number), `FIN`, where it closes its side,
// `RST`, where it resets the connection, or `{ send, then }`, bytes with one of the two
// right behind them. `joined` compares what came in all steps together, for bytes cut in
// the middle of a line (Node refuses a line at its first wrong byte, the binary at its
// end); `stream` leaves out how an event stream is cut into chunks; `loose` compares only
// whether the connection closed (Node's timer that sends the head races with the `FIN`).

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

/** Broken bodies behind `Expect: 100-continue`: no handler gets a part of one. */
function brokenExpected(target) {
  const expected = (type, ...headers) => post(target, type, ...headers, 'Expect: 100-continue');
  return TYPES.flatMap(([kind, type, body]) => [
    { name: `${target}, ${kind}, Expect: a chunk size that is no number`, steps: [`${expected(type, CHUNKED)}zz\r\n`, NEXT] },
    { name: `${target}, ${kind}, Expect: a malformed second chunk, in one piece`, steps: [`${expected(type, CHUNKED)}${chunk(body)}zz\r\n`, NEXT] },
    { name: `${target}, ${kind}, Expect: a chunk size that is no number, after 100`, steps: [expected(type, CHUNKED), 'zz\r\n', NEXT] },
    { name: `${target}, ${kind}, Expect: a declared body that breaks off`, steps: [expected(type, length(30)) + body, 'FIN'] },
    { name: `${target}, ${kind}, Expect: a declared body of which nothing comes`, steps: [{ send: expected(type, length(30)), then: 'FIN' }] },
  ]);
}

/** Chunk extensions and trailers, which no application sees, up to what Node takes. */
function framing(target, type, body) {
  const start = post(target, type, CHUNKED);
  const trailers = (count) => Array.from({ length: count }, (_, i) => `t${i}: x\r\n`).join('');
  const extended = (count, size) => Array.from({ length: count }, (_, i) => `1;x=${'y'.repeat(size)}\r\n${body[i % body.length]}\r\n`).join('');
  const all = (text) => `${start}${text}`;
  return [
    ...[1, 100, 101, 999, 1000, 1001].map((count) => ({ name: `${target}, ${type}: ${count} trailer lines`, steps: [all(`${chunk(body)}0\r\n${trailers(count)}\r\n`), NEXT] })),
    { name: `${target}, ${type}: 150 trailer lines in pieces`, steps: [all(`${chunk(body)}0\r\n${trailers(150).slice(0, 700)}`), `${trailers(150).slice(700)}\r\n${NEXT}`] },
    { name: `${target}, ${type}: over 16 KiB of chunk extensions in all`, steps: [all(`${chunk(body)}0\r\n\r\n`.replace('\r\n', `;x=${'y'.repeat(9000)}\r\n`).replace('\r\n0\r\n', `\r\n0;x=${'y'.repeat(9000)}\r\n`)), NEXT] },
    { name: `${target}, ${type}: 40 chunks with extensions of 1,000 bytes`, steps: [all(`${extended(40, 1000)}0\r\n\r\n`), NEXT] },
    { name: `${target}, ${type}: a chunk extension cut in two`, steps: [all(`${body.length.toString(16)};a=b`), `c;d="e;\\"f"\r\n${body}\r\n0;g\r\nT: 1\r\n\r\n`, NEXT] },
  ];
}

/** A client that closes its side right behind its bytes: whole requests are served. */
function fins(more = []) {
  const get = (target = '/') => head('GET', target);
  return [
    ...TYPES.flatMap(([kind, type, body]) => [
      { name: `FIN right behind /body, ${kind}`, steps: [{ send: post('/body', type, length(body.length)) + body, then: 'FIN' }] },
      { name: `FIN right behind /body, ${kind}, chunked`, steps: [{ send: `${post('/body', type, CHUNKED)}${chunk(body)}0\r\n\r\n`, then: 'FIN' }] },
      { name: `FIN right behind a request after /body, ${kind}`, steps: [{ send: post('/body', type, length(body.length)) + body + NEXT, then: 'FIN' }] },
      { name: `FIN right behind the head of /body, ${kind}`, steps: [post('/body', type, length(body.length)), { send: body, then: 'FIN' }] },
    ]),
    { name: 'FIN right behind GET', steps: [{ send: get(), then: 'FIN' }] },
    { name: 'FIN right behind three requests', steps: [{ send: get() + get('/nope') + get(), then: 'FIN' }] },
    { name: 'FIN right behind /slow', steps: [{ send: get('/slow'), then: 'FIN' }] },
    { name: 'FIN right behind a request after /slow', steps: [{ send: get('/slow') + get(), then: 'FIN' }] },
    { name: 'FIN right behind /slow after a request', steps: [{ send: get() + get('/slow'), then: 'FIN' }] },
    { name: 'FIN while /slow waits', steps: [get('/slow'), 'FIN'] },
    { name: 'FIN while /slow waits, a request behind it', steps: [get('/slow') + get(), 'FIN'] },
    { name: 'FIN while /slow waits, a request behind it later', steps: [get('/slow'), get(), 'FIN'] },
    { name: 'FIN right behind /slow with a body', steps: [{ send: post('/slow', JSON_TYPE, length(7)) + '{"a":1}', then: 'FIN' }] },
    ...more,
  ];
}

/** A client that resets the connection, in each phase of a request. */
function resets(more = []) {
  const get = (target = '/') => head('GET', target);
  return [
    ...TYPES.flatMap(([kind, type, body]) => [
      { name: `RST before a body, ${kind}`, steps: [post('/body', type, length(30)), 'RST'] },
      { name: `RST within a body, ${kind}`, steps: [post('/body', type, length(30)) + body, 'RST'] },
      { name: `RST within a chunk, ${kind}`, steps: [`${post('/body', type, CHUNKED)}ff\r\n${body}`, 'RST'] },
      { name: `RST within a body after 100, ${kind}`, steps: [post('/body', type, length(30), 'Expect: 100-continue'), body, 'RST'] },
      { name: `RST after the answer, ${kind}`, steps: [post('/body', type, length(body.length)) + body, 'RST'] },
      { name: `RST within a body to no route, ${kind}`, steps: [post('/nope', type, length(30)) + body, 'RST'] },
    ]),
    { name: 'RST before anything', steps: ['RST'] },
    { name: 'RST within a head', steps: ['GET /?row=ROW HTTP/1.1\r\nHo', 'RST'] },
    { name: 'RST while /slow waits', steps: [get('/slow'), 'RST'] },
    { name: 'RST while /slow waits, a request behind it', steps: [get('/slow') + get(), 'RST'] },
    { name: 'RST while /slow waits, 150 headers behind it', steps: [get('/slow') + head('GET', '/', ...MANY), 'RST'] },
    ...more,
  ];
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

const MANY = Array.from({ length: 150 }, (_, i) => `x${i}: y`);

/** Request heads: what Node's HTTP parser refuses, and what it lets through. */
function heads() {
  const raw = (name, ...steps) => ({ name: `head: ${name}`, steps: [...steps, NEXT] });
  const get = (...headers) => head('GET', '/', ...headers);
  const line = (requestLine) => `${requestLine}\r\nHost: a\r\n\r\n`;
  const body = (...headers) => `${post('/body', 'text/plain', ...headers)}`;
  // `/?row=ROW` counts as well, whose length depends on the row: rows near a limit use `/`.
  // Known differences (docs/diagnostics.md, "Heads hyper refuses"): the binary answers 400 or 431.
  const known = (row) => ({ ...row, known: true });
  const sized = (size) => `GET / HTTP/1.1\r\nHost: a\r\nX: ${'x'.repeat(size - 7)}\r\n\r\n`;
  return [
    raw('no Host', 'GET /?row=ROW HTTP/1.1\r\n\r\n'),
    raw('no Host, a body', `POST /body?row=ROW HTTP/1.1\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\nhi`),
    raw('an empty Host', 'GET /?row=ROW HTTP/1.1\r\nHost:\r\n\r\n'),
    raw('two Hosts', get('Host: b')),
    raw('Content-Length, then Transfer-Encoding', `${body(length(2), CHUNKED)}2\r\nhi\r\n0\r\n\r\n`),
    raw('Transfer-Encoding, then Content-Length', `${body(CHUNKED, length(2))}2\r\nhi\r\n0\r\n\r\n`),
    raw('Content-Length twice', `${body(length(2), length(2))}hi`),
    raw('two values of Content-Length', `${body(length(2), length(3))}hi`),
    ...['2, 2', '+2', '-2', '0x2', '2 2', '', 'a', '2a', '99999999999999999999', '18446744073709551613', '18446744073709551616', '02', '\t2 '].map((value) => raw(`Content-Length: ${JSON.stringify(value)}`, `${body(`Content-Length: ${value}`)}hi`)),
    // Lengths no body reaches: Node waits for it.
    ...['18446744073709551614', '18446744073709551615'].map((value) => known(raw(`Content-Length: "${value}"`, `${body(`Content-Length: ${value}`)}hi`))),
    ...['gzip', 'gzip, chunked', 'chunked, gzip', 'Chunked', 'chunked, chunked', 'chunked,', 'xchunked', ''].map((value) => raw(`Transfer-Encoding: ${JSON.stringify(value)}`, `${body(`Transfer-Encoding: ${value}`)}2\r\nhi\r\n0\r\n\r\n`)),
    raw('Transfer-Encoding: chunked twice', `${body(CHUNKED, CHUNKED)}2\r\nhi\r\n0\r\n\r\n`),
    known(raw('Transfer-Encoding in HTTP/1.0', 'POST /body?row=ROW HTTP/1.0\r\nContent-Type: text/plain\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhi\r\n0\r\n\r\n')),
    ...['FOO', 'get', 'GETT', 'GE', 'G-T', 'CONNECT', 'PRI', 'SOURCE', 'DESCRIBE', 'FLUSH'].map((method) => raw(`${method} /`, line(`${method} /nope HTTP/1.1`))),
    ...['ACL', 'BIND', 'CHECKOUT', 'COPY', 'LINK', 'LOCK', 'M-SEARCH', 'MERGE', 'MKACTIVITY', 'MKCALENDAR', 'MKCOL', 'MOVE', 'NOTIFY', 'PROPFIND', 'PROPPATCH', 'PURGE', 'QUERY', 'REBIND', 'REPORT', 'SEARCH', 'SUBSCRIBE', 'TRACE', 'UNBIND', 'UNLINK', 'UNLOCK', 'UNSUBSCRIBE'].map((method) => raw(`${method} /`, line(`${method} /nope HTTP/1.1`))),
    raw('bare line feeds', 'GET /?row=ROW HTTP/1.1\nHost: a\n\n'),
    raw('a bare line feed after a header', 'GET /?row=ROW HTTP/1.1\r\nHost: a\nX: y\r\n\r\n'),
    raw('a bare line feed at the end', 'GET /?row=ROW HTTP/1.1\r\nHost: a\r\n\n'),
    raw('a bare carriage return in a value', get('X: a\rb')),
    raw('empty lines before', `\r\n\r\n${get()}`),
    raw('a space before', ` ${get()}`),
    ...['GET  / HTTP/1.1', 'GET /  HTTP/1.1', 'GET /', 'GET / HTTP/2.0', 'GET / HTTP/0.9'].map((text) => known(raw(`request line ${JSON.stringify(text)}`, line(text)))),
    ...['GET / HTTP/1.1 ', 'GET', 'GET / HTTP/1.2', 'GET / http/1.1', 'GET / HTTP/11', 'GET / HTTPS/1.1', 'GET\t/ HTTP/1.1', 'GET nope HTTP/1.1', 'GET * HTTP/1.1', 'OPTIONS * HTTP/1.1', 'GET /\x01 HTTP/1.1', 'GET /\t HTTP/1.1', 'GET /\x7f HTTP/1.1', 'GET /caf\xc3\xa9 HTTP/1.1', 'GET /nope?\xe9 HTTP/1.1'].map((text) => raw(`request line ${JSON.stringify(text)}`, line(text))),
    ...['a b: c', 'a : c', ': c', 'no colon', 'a\xe9: c', 'a(: c', 'a\x01: c', 'a: \x01', 'a: \x7f', 'a: \xe9', 'a:', 'a: b\r\n c', 'a: b\r\n\tc', 'a: \0'].map((text) => raw(`header ${JSON.stringify(text)}`, get(text))),
    raw('a folded first header', 'GET /?row=ROW HTTP/1.1\r\n a: b\r\nHost: a\r\n\r\n'),
    raw('a value of 16,000 bytes', get(`X: ${'x'.repeat(16000)}`)),
    raw('a value of 17,000 bytes', get(`X: ${'x'.repeat(17000)}`)),
    ...[16382, 16383, 16384, 16385].map((size) => raw(`${size} bytes of target, names and values`, sized(size))),
    raw('a target of 17,000 bytes', line(`GET /${'x'.repeat(17000)} HTTP/1.1`)),
    raw('a name of 17,000 bytes', get(`${'x'.repeat(17000)}: x`)),
    raw('a head over the limit that does not end', `GET / HTTP/1.1\r\nX: ${'x'.repeat(20000)}`),
    ...[98, 99, 100, 150, 998, 999, 1990].map((count) => raw(`${count} headers`, get(...Array.from({ length: count }, (_, i) => `x${i}:`)))),
    raw('150 headers behind a request, in one piece', get() + get(...MANY)),
    raw('150 headers and a body, in pieces', `${body(length(2), ...MANY.slice(0, 120))}`.slice(0, -2), `${MANY.slice(120).join('\r\n')}\r\n\r\nh`, 'i'),
    raw('150 headers, then a refused one', get(...MANY, 'a b: c')),
    ...[0, 1, 2, 3, 4].map((cut) => {
      const text = get(...Array.from({ length: 150 }, (_, i) => `x${i}: ${i}`));
      const at = text.indexOf('x99:') + cut;
      return raw(`150 headers, cut ${cut} bytes into the 101st`, text.slice(0, at), text.slice(at));
    }),
    raw('150 headers, then half of another', get(...MANY).slice(0, -30), get(...MANY).slice(-30) + get(...MANY).slice(0, 700), get(...MANY).slice(700)),
    ...['a b: c', 'a\x01: c', 'no colon', 'a: \x01b'].flatMap((text) => [1, 2, 3, text.length].map((cut) => ({
      ...raw(`header ${JSON.stringify(text)} cut after ${cut} bytes`, get(text).slice(0, -4 - text.length + cut), get(text).slice(-4 - text.length + cut)),
      joined: true,
    }))),
    raw('Expect: tea', get('Expect: tea')),
    raw('Expect: tea, a body', `${body(length(2), 'Expect: tea')}hi`),
    raw('Expect: tea, a body not sent', body(length(2), 'Expect: tea'), 'hi'),
    raw('Expect: 100-Continue', `${body(length(2), 'Expect: 100-Continue')}hi`),
    raw('Expect without a value', get('Expect:')),
    raw('Expect: 100-continue, tea', get('Expect: 100-continue, tea')),
    raw('Expect: x100-continuex', get('Expect: x100-continuex')),
    raw('Expect in HTTP/1.0', 'POST /body?row=ROW HTTP/1.0\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nExpect: 100-continue\r\n\r\nhi'),
    raw('Connection: close', get('Connection: close')),
    raw('a refused head behind a request, in one piece', `${get()}BAD\r\n\r\n`),
    raw('a refused head behind a request without a route, in one piece', `${line('GET /nope HTTP/1.1')}BAD\r\n\r\n`),
    raw('a refused head behind a body, in one piece', `${body(length(2))}hiBAD\r\n\r\n`),
    raw('a refused head behind an answer', get(), 'BAD\r\n\r\n'),
    raw('a refused method that does not end', 'FOO'),
    raw('a refused request line that does not end', 'FOO / HTTP/1.1\r\n'),
    raw('a head in pieces', 'GET /?row=ROW HT', 'TP/1.1\r', '\nHost: a\r\n', '\r\n'),
    { name: 'head: breaks off', steps: ['GET /?row=ROW HTTP/1.1\r\nHost', 'FIN'] },
    { name: 'head: nothing sent', steps: ['FIN'] },
    { name: 'head: nothing sent after an answer', steps: [get(), 'FIN'] },
  ];
}

/** Statuses whose reason phrase Node writes. */
const reasons = [203, 218, 299, 413, 418, 425, 499, 509].map((status) => ({ name: `the reason phrase of ${status}`, steps: [head('GET', `/reason/${status}`), NEXT] }));

const STREAM = head('GET', '/stream');
const FORM_DATA = `${part('a', '', '1')}${part('file', 'f.txt', 'data')}--x--\r\n`;

const HEADS = { 'request heads': [...heads(), ...reasons] };

/** What both Express applications answer. */
const EXPRESS = {
  'broken bodies': [...broken('/body'), ...broken('/any'), ...broken('/nope')],
  'whole bodies': [...whole('/body'), ...whole('/any'), ...framing('/body', JSON_TYPE, '{"a":1}'), ...framing('/any', 'a/b', 'hello')],
  'unread bodies': [
    ...unread('GET with a body', (...headers) => head('GET', '/', ...headers)),
    ...unread('an unread type', (...headers) => post('/body', 'a/b', ...headers)),
    ...unread('no route', (...headers) => post('/nope', 'a/b', ...headers)),
    ...unread('a closed guard', (...headers) => post('/guarded', 'a/b', ...headers)),
    ...unread('an exception', (...headers) => post('/conflict', 'a/b', ...headers)),
  ],
  uploads: uploads(),
};

export const ROWS = {
  'wire-express': {
    ...EXPRESS,
    'broken bodies, Expect': [...brokenExpected('/body'), ...brokenExpected('/any')],
    ...HEADS,
    middleware: [
      ...unread('middleware that answers', (...headers) => post('/early', JSON_TYPE, ...headers)),
      { name: 'middleware that goes on: json', steps: [post('/early', JSON_TYPE, length(7), 'X-Early: no'), '{"a":1}', NEXT] },
      { name: 'json in an unknown charset, not sent', steps: [post('/body', 'application/json; charset=latin1', length(7)), '{"a":1}', NEXT] },
      { name: 'json in an unknown encoding, not sent', steps: [post('/body', JSON_TYPE, length(7), 'Content-Encoding: x'), '{"a":1}', NEXT] },
      { name: 'json to a closed guard', steps: [post('/guarded', JSON_TYPE, length(7)), '{"a":1}', NEXT] },
      { name: 'json that does not parse', steps: [post('/body', JSON_TYPE, length(7)), '{"a":1x', NEXT] },
    ],
    'large bodies': [...over('/body', JSON_TYPE, 102400), ...over('/nope', FORM, 102400), ...over('/body', 'text/plain', 10)],
    FIN: fins([
      { name: 'FIN right behind /stream', loose: true, steps: [{ send: STREAM, then: 'FIN' }] },
      { name: 'FIN right behind a request after /stream', loose: true, steps: [{ send: STREAM + NEXT, then: 'FIN' }] },
      { name: 'FIN while /stream streams', stream: true, steps: [STREAM, 'FIN'] },
      { name: 'FIN while /stream streams, a request behind it', stream: true, steps: [STREAM + NEXT, 'FIN'] },
      { name: 'FIN while /slow-any waits', steps: [post('/slow-any', 'a/b', length(5)) + 'hello', 'FIN'] },
      { name: 'FIN right behind an upload', steps: [{ send: upload('/upload', length(FORM_DATA.length)) + FORM_DATA, then: 'FIN' }] },
    ]),
    RST: resets([
      { name: 'RST while /stream streams', stream: true, steps: [STREAM, 'RST'] },
      { name: 'RST while /stream streams, a request behind it', stream: true, steps: [STREAM + NEXT, 'RST'] },
      { name: 'RST within an upload', steps: [upload('/upload', length(500)) + FORM_DATA.slice(0, 60), 'RST'] },
      { name: 'RST while /slow-any waits', steps: [`${post('/slow-any', 'a/b', length(5))}hel`, 'RST'] },
    ]),
    'an answer on its way': [
      { name: '/slow-any: its body breaks off', steps: [`${post('/slow-any', 'a/b', length(5))}hel`, 'FIN'] },
      { name: '/slow-any: its body breaks off at once', steps: [{ send: `${post('/slow-any', 'a/b', length(5))}hel`, then: 'FIN' }] },
      { name: '/slow-any: its body turns malformed', steps: [post('/slow-any', 'a/b', CHUNKED) + chunk('hello'), 'zz\r\n'] },
      { name: '/slow: refused bytes behind it', steps: [head('GET', '/slow'), 'BAD\r\n\r\n'] },
      { name: '/stream: refused bytes behind it', stream: true, steps: [STREAM, 'BAD\r\n\r\n'] },
    ],
  },
  'wire-mounted': { ...EXPRESS, 'large bodies': over('/body', JSON_TYPE, 1024) },
  'wire-fastify': {
    ...HEADS,
    'broken bodies': [...broken('/body'), ...broken('/nope')],
    'broken bodies, Expect': [...brokenExpected('/body'), ...brokenExpected('/nope')],
    'whole bodies': [...whole('/body'), ...framing('/body', JSON_TYPE, '{"a":1}'), ...framing('/nope', 'a/b', 'hello')],
    'unread bodies': [
      ...unread('GET with a body', (...headers) => head('GET', '/', ...headers)),
      ...unread('an unread type', (...headers) => post('/body', 'a/b', ...headers)),
      ...unread('no route', (...headers) => post('/nope', 'a/b', ...headers)),
      { name: 'json to a closed guard', steps: [post('/guarded', JSON_TYPE, length(7)), '{"a":1}', NEXT] },
      { name: 'json that does not parse', steps: [post('/body', JSON_TYPE, length(7)), '{"a":1x', NEXT] },
      { name: 'a malformed URL, body not sent', steps: [`POST /%zz HTTP/1.1\r\nHost: a\r\nContent-Type: ${JSON_TYPE}\r\nContent-Length: 5\r\n\r\n`, 'hello', NEXT] },
    ],
    'large bodies': [...over('/body', JSON_TYPE, 1048576), ...over('/nope', FORM, 1048576), ...over('/body', 'text/plain', 1048576)],
    FIN: fins(),
    RST: resets(),
    'an answer on its way': [{ name: '/slow: refused bytes behind it', steps: [head('GET', '/slow'), 'BAD\r\n\r\n'] }],
  },
};
