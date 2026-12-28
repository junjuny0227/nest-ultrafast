// The rows of ws.mjs: what is sent to the gateways of each app, step by step. A row is
// `{ name, steps }` and may have
//   on     the port its first client connects to: 'app' (the application's, the default) or
//          the number a gateway has of its own
//   wait   the longest timer of the application that a step starts, in ms
//   node   the first Node.js major whose answer the row is about (a known difference before)
//   fresh  a server of its own: the row begins before it starts and may end it
//   slow   takes seconds: started first
//   env    of the server of a fresh row
// and a step is
//   bytes                      sent by client `a`, all in one write
//   FIN, RST                   client `a` closes its side, or resets the connection
//   { from: 'b', on, send, end }  the same of any client: bytes, then 'FIN' or 'RST'; with
//                              `hasty` the next step does not wait for the answer
//   { stop: 'a' }, { read: 'a' }  the client stops reading, and reads again
//   { leave: 'a' }             the client closes the connection, as all do after the last step
//   { wait: 500 }              nothing is sent for that long
//   { line: 'text' }           until the application printed it (fresh rows)
//   { listening: true }        until the application listens (fresh rows)
//   { signal: 'SIGTERM' }      sent to the server (fresh rows)
//   { exit: true, within }     until the server has ended, or that many ms went by (fresh rows)
//   { websocket: [...] }       Node's own WebSocket sends these texts and closes

export const FIN = { end: 'FIN' };
export const RST = { end: 'RST' };
/** RFC 6455's own example, so that the accept value is known. */
const KEY = 'dGhlIHNhbXBsZSBub25jZQ==';

/** A client's frame. `len` announces another length than the payload has, `form` is 7, 16 or 64. */
export function frame(opcode, payload = '', { fin = true, mask = true, rsv = 0, len, form } = {}) {
  const data = Buffer.isBuffer(payload) ? payload : Buffer.from(payload);
  const length = len ?? data.length;
  const bits = form ?? (length < 126 ? 7 : length < 65536 ? 16 : 64);
  const head = Buffer.alloc({ 7: 2, 16: 4, 64: 10 }[bits]);
  head[0] = (fin ? 0x80 : 0) | rsv | opcode;
  head[1] = (mask ? 0x80 : 0) | (bits === 7 ? length : bits === 16 ? 126 : 127);
  if (bits === 16) head.writeUInt16BE(length, 2);
  if (bits === 64) head.writeBigUInt64BE(BigInt(length), 2);
  if (!mask) return Buffer.concat([head, data]);
  const key = Buffer.from([1, 2, 3, 4]);
  return Buffer.concat([head, key, Buffer.from(data.map((byte, i) => byte ^ key[i & 3]))]);
}

const text = (value) => frame(1, value);
const ask = (event, data) => text(JSON.stringify({ event, data }));
const ping = (payload) => frame(9, payload);
const together = (...parts) => Buffer.concat(parts.map((part) => Buffer.from(part)));
const close = (code, reason = '') => {
  const payload = Buffer.alloc(2);
  payload.writeUInt16BE(code);
  return frame(8, Buffer.concat([payload, Buffer.from(reason)]));
};

/** An upgrade request; `headers` replaces or adds, a value of null leaves the header out. */
export function upgrade(path, headers = {}, { method = 'GET', version = '1.1' } = {}) {
  const all = { Host: 'h', Upgrade: 'websocket', Connection: 'Upgrade', 'Sec-WebSocket-Key': KEY, 'Sec-WebSocket-Version': '13', ...headers };
  const lines = Object.entries(all).filter(([, value]) => value !== null).map(([name, value]) => `${name}: ${value}\r\n`);
  return `${method} ${path} HTTP/${version}\r\n${lines.join('')}\r\n`;
}
const get = (path) => `GET ${path} HTTP/1.1\r\nHost: h\r\n\r\n`;

const WS = upgrade('/ws');
const ENHANCED = upgrade('/enhanced');
const FLOW = upgrade('/flow');
const MIB = 1024 * 1024;

/** One message on a connection of its own. */
const one = (open, event, data, more = {}) => ({ name: `${JSON.stringify(event)} ${data?.length > 100 ? `(${data.length} characters)` : JSON.stringify(data) ?? ''}`.trim(), steps: [open, ask(event, data)], ...more });

const HANDSHAKES = [
  { name: 'a handshake', steps: [WS] },
  { name: 'a query', steps: [upgrade('/ws?room=1&x=%20')] },
  { name: 'a slash behind the path', steps: [upgrade('/ws/')] },
  { name: 'a path of no gateway', steps: [upgrade('/nope')] },
  { name: 'the path in capitals', steps: [upgrade('/WS')] },
  { name: 'the path percent-encoded', steps: [upgrade('/%77s')] },
  { name: 'a path the URL parser shortens', steps: [upgrade('/x/../ws')] },
  { name: 'a path with a backslash', steps: [upgrade('\\ws')] },
  { name: 'two slashes: a host for the URL parser', steps: [upgrade('//ws')] },
  { name: 'an absolute target', steps: [upgrade('http://other/ws')] },
  { name: 'the request in two pieces', steps: [WS.slice(0, 40), WS.slice(40)] },
  { name: 'no Upgrade header: an ordinary request', steps: [upgrade('/ws', { Upgrade: null })] },
  { name: 'no Connection header: an ordinary request', steps: [upgrade('/ws', { Connection: null })] },
  { name: 'Connection: keep-alive, Upgrade', steps: [upgrade('/ws', { Connection: 'keep-alive, Upgrade' })] },
  { name: 'Upgrade: WebSocket', steps: [upgrade('/ws', { Upgrade: 'WebSocket' })] },
  { name: 'Upgrade: foo', steps: [upgrade('/ws', { Upgrade: 'foo' })] },
  { name: 'Upgrade: foo on a path of no gateway', steps: [upgrade('/nope', { Upgrade: 'foo' })] },
  { name: 'Upgrade: websocket, foo', steps: [upgrade('/ws', { Upgrade: 'websocket, foo' })] },
  { name: 'POST', steps: [upgrade('/ws', {}, { method: 'POST' })] },
  { name: 'HTTP/1.0', steps: [upgrade('/ws', {}, { version: '1.0' })] },
  { name: 'no key', steps: [upgrade('/ws', { 'Sec-WebSocket-Key': null })] },
  { name: 'a key that is too short', steps: [upgrade('/ws', { 'Sec-WebSocket-Key': 'abc' })] },
  { name: 'no version', steps: [upgrade('/ws', { 'Sec-WebSocket-Version': null })] },
  { name: 'version 8', steps: [upgrade('/ws', { 'Sec-WebSocket-Version': '8' })] },
  { name: 'version 12', steps: [upgrade('/ws', { 'Sec-WebSocket-Version': '12' })] },
  { name: 'version 13.0', steps: [upgrade('/ws', { 'Sec-WebSocket-Version': '13.0' })] },
  { name: 'subprotocols a, b', steps: [upgrade('/ws', { 'Sec-WebSocket-Protocol': 'a, b' })] },
  { name: 'subprotocols a,,b', steps: [upgrade('/ws', { 'Sec-WebSocket-Protocol': 'a,,b' })] },
  { name: 'the subprotocol a twice', steps: [upgrade('/ws', { 'Sec-WebSocket-Protocol': 'a, a' })] },
  { name: 'permessage-deflate offered', steps: [upgrade('/ws', { 'Sec-WebSocket-Extensions': 'permessage-deflate; client_max_window_bits' }), ask('text')] },
  { name: 'an Origin', steps: [upgrade('/ws', { Origin: 'http://elsewhere' })] },
  { name: 'no Host', steps: [upgrade('/ws', { Host: null })] },
  { name: 'a Host no URL can have', steps: [upgrade('/ws', { Host: 'a b' })] },
  { name: 'a body', node: 26, steps: [`${upgrade('/ws', { 'Content-Length': '3' })}abc`, ask('text')] },
  { name: 'a message right behind the request', steps: [together(WS, ask('text'))] },
  { name: 'half a message right behind the request', steps: [together(WS, ask('text').subarray(0, 9)), ask('text').subarray(9)] },
  { name: 'FIN right behind the request', steps: [{ send: WS, end: 'FIN' }] },
  { name: 'an answered request, then the upgrade', steps: [get('/nope'), WS, ask('text')] },
];

const MESSAGES = [
  ...[
    ['events'], ['text'], ['empty'], ['echo', { a: [1, null], b: '한' }], ['echo', 'x'.repeat(200)], ['echo', 'x'.repeat(70000)], ['echo'], ['object'],
    ['nothing'], ['null'], ['zero'], ['false'], ['later', 3], ['later', null], ['later', { event: 'other', data: 1 }], ['awaited', 'a'], ['later-events'],
    ['refused', { a: 1 }], ['refused-object'], ['refused-later'], ['failed', 'd'], ['bad-request'], ['events-refused'], ['events-refused', 1], ['events-failed'], ['events-failed', 1],
    ['name', { name: 'a' }], ['name', {}], ['name', 'text'], ['name', ['a']], ['name', null], ['name'], ['plain', 9], ['plain'], ['send'],
    ['close'], ['close-plain'], ['terminate'], ['twice'], ['5'], [5], ['unknown'], ['constructor'], ['handleConnection'],
  ].map(([event, data]) => one(WS, event, data)),
  one(WS, 'slow', 60, { wait: 60 }),
  one(WS, 'ticks', undefined, { wait: 90 }),
  ...['{', 'null', '1', '"x"', '[]', '{}', '{"event":"text","event":"zero"}', '{"data":1}', '', ' {"event":"text"} ', '\ufeff{"event":"text"}'].map((payload) => ({ name: `the text ${JSON.stringify(payload)}`, steps: [WS, text(payload), ask('text')] })),
  { name: 'JSON in a binary frame', steps: [WS, frame(2, '{"event":"echo","data":1}')] },
  { name: '__proto__ in the data', steps: [WS, text('{"event":"echo","data":{"__proto__":{"a":1},"b":2}}')] },
  { name: 'numbers and escapes in the data', steps: [WS, text('{"event":"echo","data":[1e21,-0,1.0,"\\u2028\\ud800\\/"]}')] },
  { name: 'to the other clients', steps: [WS, { from: 'b', send: WS }, { from: 'c', send: WS }, ask('others', 'a to all'), { from: 'c', send: ask('others', 'c to all') }] },
  { name: 'one leaves, another stays', steps: [WS, { from: 'b', send: WS }, close(1000), { from: 'b', send: ask('others', 'x') }] },
];

/** Messages in one packet. The order of the replies is Node's order of microtasks. */
const ORDER = [
  { name: 'in one packet: slow 60, slow 10, text, events, later, refused', wait: 60, steps: [WS, together(ask('slow', 60), ask('slow', 10), ask('text'), ask('events'), ask('later', 1), ask('refused'))] },
  { name: 'in one packet: events, text', steps: [WS, together(ask('events'), ask('text'))] },
  { name: 'in one packet: text, refused', steps: [WS, together(ask('text'), ask('refused'))] },
  { name: 'in one packet: text, a ping, text', steps: [WS, together(ask('text'), ping('p'), ask('echo', 1))] },
  { name: 'in one packet: text, send, text', steps: [WS, together(ask('text'), ask('send'), ask('text'))] },
  { name: 'in one packet: a message, a close', steps: [WS, together(ask('text'), ask('later', 1), close(1000))] },
  { name: 'in one packet: a close, a message', steps: [WS, together(close(1000), ask('text'))] },
  { name: 'in one packet: text, close (the handler), text', steps: [WS, together(ask('text'), ask('close'), ask('nothing'))] },
  { name: 'in one packet: text, terminate, nothing', steps: [WS, together(ask('text'), ask('terminate'), ask('nothing'))] },
  { name: 'in one packet: text, a bad frame', steps: [WS, together(ask('text'), frame(3, 'x'), ask('text'))] },
  { name: 'in one packet: every kind of reply, last to first', steps: [WS, together(ask('failed'), ask('refused'), ask('events-refused'), ask('later-events'), ask('events'), ask('later', 1), ask('text'))] },
  ...shuffled('/ws', 10, [['text'], ['later', 1], ['events'], ['later-events'], ['refused'], ['events-refused'], ['plain', 2], ['name', { name: 'n' }], ['send'], ['later', { event: 'e', data: 2 }]]),
  ...shuffled('/enhanced', 10, [['bare'], ['guarded', { role: 'admin' }], ['guarded', 1], ['int', { id: '1' }], ['trimmed', ' a '], ['trimmed', 1], ['enveloped', 1], ['enveloped-events'], ['cached'], ['filtered'], ['create', { name: 'a', age: 1 }], ['guard-refuses'], ['all', { role: 'admin', name: 'b' }]]),
];

/** `count` packets of the same messages, each in another order (always the same ones). */
function shuffled(path, count, messages) {
  let seed = 1;
  const below = (n) => {
    seed = (seed * 48271) % 2147483647;
    return seed % n;
  };
  return Array.from({ length: count }, (_, i) => {
    const order = [...messages];
    for (let at = order.length - 1; at > 0; at--) {
      const other = below(at + 1);
      [order[at], order[other]] = [order[other], order[at]];
    }
    return { name: `${path} in one packet, order ${i + 1}: ${order.map(([event]) => event).join(', ')}`, steps: [upgrade(path), together(...order.map(([event, data]) => ask(event, data)))] };
  });
}

const FRAMES = [
  { name: 'a message in two frames, a ping between them', steps: [WS, frame(1, '{"event":', { fin: false }), ping('p'), frame(0, '"text"}')] },
  { name: 'a character split over two frames', steps: [WS, together(frame(1, Buffer.from('{"event":"echo","data":"한"}').subarray(0, 25), { fin: false }), frame(0, Buffer.from('{"event":"echo","data":"한"}').subarray(25)))] },
  { name: 'empty frames around a message', steps: [WS, together(frame(1, '', { fin: false }), frame(0, '{"event":"text"}', { fin: false }), frame(0, ''))] },
  { name: 'pings and a pong', steps: [WS, ping(''), ping('y'.repeat(125)), frame(10, 'z')] },
  { name: '60 pings in one packet', steps: [WS, together(...Array.from({ length: 60 }, (_, i) => ping(String(i)))), ask('text')] },
  { name: '100 pings in one packet', steps: [WS, together(...Array.from({ length: 100 }, (_, i) => ping(String(i))))] },
  { name: 'one byte at a time', steps: [WS, ...Array.from(ask('text'), (byte) => Buffer.from([byte]))] },
  ...[
    ['no mask', frame(1, 'x', { mask: false })], ['RSV1', frame(1, 'x', { rsv: 0x40 })], ['RSV2', frame(1, 'x', { rsv: 0x20 })], ['RSV3', frame(1, 'x', { rsv: 0x10 })],
    ['opcode 3', frame(3, 'x')], ['opcode 11', frame(11, 'x')], ['a continuation of nothing', frame(0, 'x')],
    ['a new text inside a fragmented one', together(frame(1, 'x', { fin: false }), frame(1, 'y'))], ['a ping without FIN', frame(9, 'x', { fin: false })],
    ['a ping of 126 bytes', ping('x'.repeat(126))], ['bad UTF-8', frame(1, Buffer.from([0xc3, 0x28]))], ['a surrogate in UTF-8', frame(1, Buffer.from([0xed, 0xa0, 0x80]))],
    ['bad UTF-8 in a binary frame', frame(2, Buffer.from([0xc3, 0x28]))], ['1 MiB + 1 announced', frame(1, '', { len: MIB + 1, form: 64 })],
    ['1 MiB + 1 in two frames', together(frame(1, 'x'.repeat(MIB), { fin: false }), frame(0, 'x'))], ['a message of 1 MiB', frame(1, 'x'.repeat(MIB))],
    ['2^53 announced', frame(1, '', { len: 2 ** 53, form: 64 })], ['a 16-bit length for a short message', frame(1, '{"event":"zero"}', { form: 16 })],
    ['a 64-bit length for a short message', frame(1, '{"event":"zero"}', { form: 64 })],
  ].map(([name, bytes]) => ({ name, steps: [WS, bytes, ask('text')] })),
];

const CLOSES = [
  ...[1000, 1001, 1003, 1004, 1005, 1006, 1007, 1011, 1012, 1014, 1015, 1016, 2999, 3000, 4999, 5000, 0, 65535].map((code) => ({ name: `close ${code}`, steps: [WS, close(code, 'why'), FIN] })),
  { name: 'close without a code', steps: [WS, frame(8), FIN] },
  { name: 'close of one byte', steps: [WS, frame(8, 'x'), FIN] },
  { name: 'close, bad UTF-8 in the reason', steps: [WS, frame(8, Buffer.from([3, 232, 0xc3, 0x28])), FIN] },
  { name: 'close, a reason of 123 bytes', steps: [WS, close(1000, 'r'.repeat(123)), FIN] },
  { name: 'close, and the client leaves the connection open', steps: [WS, close(1000)] },
  { name: 'FIN without a close', steps: [WS, FIN] },
  { name: 'FIN in the middle of a frame', steps: [WS, ask('text').subarray(0, 9), FIN] },
  { name: 'RST', steps: [WS, RST] },
  { name: 'the client leaves while a handler runs', wait: 60, steps: [WS, { send: ask('slow', 60), end: 'FIN' }] },
  { name: 'the client answers the close of a handler', steps: [WS, ask('close'), close(4000), FIN] },
  { name: 'the client answers with another code', steps: [WS, ask('close'), close(3000, 'mine'), FIN] },
  { name: 'a message after the close of a handler', steps: [WS, ask('close'), ask('nothing'), close(4000), FIN] },
];

const HOOKS = [
  ...['', '?hello', '?kick', '?cut', '?refuse', '?fail', '?reject', '?slow'].map((query) => ({ name: `handleConnection ${query}`.trim(), wait: 60, steps: [upgrade(`/hooks${query}`), ask('text'), close(1000), FIN] })),
  ...['?hello', '?kick', '?cut', '?refuse'].map((query) => ({ name: `handleConnection ${query}, a message with the handshake`, steps: [together(upgrade(`/hooks${query}`), ask('text'))] })),
  { name: 'a filter of the gateway for its hooks', steps: [upgrade('/filtered-hooks'), ask('refused', 1), close(1000), FIN] },
];

const ENHANCERS = [
  ['bare'], ['guarded', { role: 'admin' }], ['guarded', { role: 'user' }], ['guarded'], ['guarded-slowly', 'yes'], ['guarded-slowly', 'no'], ['guard-refuses'],
  ['int', { id: '12' }], ['int', { id: 'x' }], ['int', {}], ['int', 'text'], ['trimmed', '  a '], ['trimmed', 1],
  ['create', { name: 'a', age: 1, more: true }], ['create', { name: 'a', age: 'b' }], ['create'], ['create', 'text'], ['create-checked', { name: 'a', age: 1 }], ['create-checked', { age: 'b' }],
  ['create-filtered', { name: 'a', age: 1 }], ['create-filtered', { name: 1 }], ['logged'], ['enveloped', 5], ['enveloped', null], ['enveloped'], ['enveloped-events'], ['cached'],
  ['filtered', 1], ['filtered-events', 1], ['filtered-events', 9], ['all', { role: 'admin', name: ' a ' }], ['all', { role: 'admin', name: 1 }], ['all', { name: 'a' }],
].map(([event, data]) => one(ENHANCED, event, data));

const PUSHES = [
  { name: 'a service sends to its clients', steps: [upgrade('/notifications'), ask('subscribe'), { from: 'b', send: upgrade('/notifications') }, { from: 'b', send: ask('subscribe') }, { from: 'http', send: 'POST /notify/news HTTP/1.1\r\nHost: h\r\nContent-Length: 0\r\n\r\n' }, close(1000), { from: 'http', send: 'POST /notify/more HTTP/1.1\r\nHost: h\r\nContent-Length: 0\r\n\r\n' }] },
  { name: 'a service sends over time', wait: 60, steps: [upgrade('/notifications'), ask('countdown')] },
];

const BIG = 24 * MIB;
const FLOWS = [
  { name: 'replies below 1 MiB unread: messages go on', steps: [FLOW, { stop: 'a' }, ask('big', 1_000_000), ask('ran', 'second'), { read: 'a' }] },
  { name: 'replies above 1 MiB unread: no message runs until they are read', steps: [FLOW, { stop: 'a' }, ask('big', BIG), ask('ran', 'second'), { read: 'a' }] },
  { name: 'replies above 1 MiB unread: what came in one packet runs', steps: [FLOW, { stop: 'a' }, together(ask('big', BIG), ask('ran', 'second'), ask('ran', 'third')), ask('ran', 'fourth'), { read: 'a' }] },
  { name: 'what a handler sends itself, unread: messages go on until one is answered', steps: [FLOW, { stop: 'a' }, ask('push', BIG), ask('ran', 'second'), ask('ran', 'third'), { read: 'a' }] },
  { name: 'a client that does not read leaves', steps: [FLOW, { stop: 'a' }, ask('big', BIG), RST] },
  { name: 'more than 128 MiB unread: the client is cut', steps: [FLOW, { stop: 'a' }, together(...Array.from({ length: 7 }, () => ask('big', BIG))), { read: 'a' }] },
  { name: 'more than 128 MiB sent by handlers: cut at the next message', steps: [FLOW, { stop: 'a' }, together(...Array.from({ length: 7 }, () => ask('push', BIG))), { read: 'a' }] },
  {
    name: '1,100 messages that wait: 1,000 run, and the client is pinged after 5 s',
    slow: true,
    steps: [FLOW, { from: 'b', send: FLOW }, { from: 'b', send: ask('reset') }, together(...Array.from({ length: 1100 }, () => ask('hold'))), { from: 'b', send: ask('held') }, ask('ran', 'while others wait'), { wait: 6500 }, { from: 'b', send: ask('release') }],
  },
  {
    name: '1,100 messages that wait, and the client leaves: noticed by the second ping',
    slow: true,
    steps: [FLOW, { from: 'b', send: FLOW }, { from: 'b', send: ask('reset') }, together(...Array.from({ length: 1100 }, () => ask('hold'))), { leave: 'a' }, { wait: 6500 }, { wait: 5000 }, { from: 'b', send: ask('release') }],
  },
];

const say = (value) => `POST /api/chat/say HTTP/1.1\r\nHost: h\r\nContent-Type: application/json\r\nContent-Length: ${value.length}\r\n\r\n${value}`;
const CHAT = upgrade('/chat', { 'X-User': 'ann' });

const PATHS = [
  { name: 'two gateways on one path: both answer', steps: [CHAT, ask('where'), ask('counted')] },
  { name: 'two gateways on one path, in one packet', steps: [CHAT, together(ask('where'), ask('counted'), ask('where'))] },
  { name: 'a DTO, a global ValidationPipe', steps: [CHAT, { from: 'b', send: CHAT }, ask('message', { text: 'hi', room: 1 }), ask('message', { text: 'hi', room: 'x' })] },
  { name: 'a path written without its slash', steps: [upgrade('/alerts'), ask('raise', 'fire')] },
  { name: 'that path, a slash behind it', steps: [upgrade('/alerts/')] },
  { name: 'a gateway without options: /', steps: [upgrade('/'), ask('where')] },
  { name: 'the global prefix is no part of a path', steps: [upgrade('/api/chat')] },
  { name: 'routes beside gateways', steps: [get('/api'), get('/chat')] },
  { name: 'a controller sends through a service and a gateway', steps: [CHAT, { from: 'b', send: CHAT }, { from: 'http', send: say('{"text":"news"}') }, { from: 'b', send: close(1000) }, { from: 'http', send: say('{"text":"more"}') }, { from: 'http', send: say('{}') }] },
  { name: 'a request in front of the upgrade, one packet', pipelined: true, steps: [together(get('/api'), CHAT), ask('where')] },
  { name: 'a request in front of the upgrade, a message behind it, one packet', pipelined: true, steps: [together(get('/api'), CHAT, ask('where'))] },
  { name: 'a slow request in front of the upgrade, one packet', wait: 100, pipelined: true, steps: [together(get('/api/slow'), CHAT), ask('where')] },
  { name: 'a slow request, then the upgrade while it runs', wait: 100, pipelined: true, steps: [{ send: get('/api/slow'), hasty: true }, CHAT, ask('where')] },
  { name: 'two requests in front of the upgrade', wait: 100, pipelined: true, steps: [together(get('/api/slow'), get('/api'), CHAT), ask('where')] },
  { name: 'a request in front of an upgrade nobody takes', pipelined: true, steps: [together(get('/api'), upgrade('/nope'))] },
  { name: 'a slow request in front of an upgrade nobody takes', wait: 100, pipelined: true, steps: [together(get('/api/slow'), upgrade('/nope'))] },
  { name: 'a request in front of a bad upgrade', pipelined: true, steps: [together(get('/api'), upgrade('/chat', { 'Sec-WebSocket-Key': null }))] },
  { name: 'a slow request in front of a bad upgrade', wait: 100, pipelined: true, steps: [together(get('/api/slow'), upgrade('/chat', { 'Sec-WebSocket-Key': null }))] },
];

const PORTS = [
  { name: 'own port: any path', on: 18081, steps: [upgrade('/any/path?x=1'), ask('where')] },
  { name: 'own port: not a gateway of the application port', on: 18081, steps: [upgrade('/chat'), ask('counted'), ask('where')] },
  { name: 'own port: GET', on: 18081, steps: [get('/'), get('/again')] },
  { name: 'own port: POST with a body', on: 18081, steps: ['POST / HTTP/1.1\r\nHost: h\r\nContent-Length: 3\r\n\r\nabc'] },
  { name: 'own port: HEAD', on: 18081, steps: ['HEAD / HTTP/1.1\r\nHost: h\r\n\r\n'] },
  { name: 'own port: GET, then the upgrade', on: 18081, steps: [together(get('/'), upgrade('/')), ask('where')] },
  { name: 'own port: no HTTP', on: 18081, steps: ['hello\r\n\r\n'] },
  { name: 'own port: POST with an upgrade', on: 18081, steps: [upgrade('/', {}, { method: 'POST' })] },
  { name: 'own port: no key', on: 18081, steps: [upgrade('/', { 'Sec-WebSocket-Key': null })] },
  { name: 'own port: a Host no URL can have', on: 18081, steps: [upgrade('/', { Host: 'a b' }), ask('where')] },
  { name: 'own port: a message right behind the request', on: 18081, steps: [together(upgrade('/'), ask('where'))] },
  { name: 'a port of two paths: /admin', on: 18082, steps: [upgrade('/admin'), ask('where')] },
  { name: 'a port of two paths: /metrics', on: 18082, steps: [upgrade('/metrics'), ask('where')] },
  { name: 'a port of two paths: another path', on: 18082, steps: [upgrade('/other')] },
  { name: 'a port of two paths: GET', on: 18082, steps: [get('/admin')] },
];

const SHUTDOWN = [
  {
    name: 'a client that comes before the hooks are done',
    fresh: true,
    steps: [{ line: 'onApplicationBootstrap begins' }, { from: 'early', on: 18083, send: together(upgrade('/'), ask('hello')) }, { line: 'onApplicationBootstrap ends' }, { from: 'later', on: 18083, send: upgrade('/') }, { from: 'later', on: 18083, send: ask('hello') }],
  },
  {
    name: 'SIGTERM with clients in every phase',
    fresh: true,
    steps: [
      { listening: true },
      { from: 'a', send: upgrade('/room?a') }, { from: 'b', send: upgrade('/room?b') }, { from: 'hall', send: upgrade('/hall') }, { from: 'port', on: 18083, send: upgrade('/') },
      { from: 'a', send: together(ask('slow', 2700), ask('slow', 9000)) },
      { signal: 'SIGTERM' }, { line: 'onModuleDestroy begins' },
      { from: 'b', send: ask('hello') }, { from: 'c', send: upgrade('/room?c') }, { from: 'c', send: ask('hello') },
      { line: 'beforeApplicationShutdown SIGTERM begins' },
      { from: 'b', send: ask('hello') }, { from: 'd', send: upgrade('/room?d') }, { from: 'port', send: ask('hello') },
      { exit: true },
    ],
  },
  {
    name: 'SIGINT with a client that has begun to close and one that does not read',
    fresh: true,
    steps: [{ listening: true }, { from: 'a', send: upgrade('/room?a') }, { from: 'b', send: upgrade('/room?b') }, { from: 'a', send: close(1000) }, { stop: 'b' }, { signal: 'SIGINT' }, { exit: true }],
  },
  {
    name: 'SIGTERM with a connection to the port of the gateway that was answered with 426',
    fresh: true,
    steps: [{ listening: true }, { from: 'idle', on: 18083, send: get('/') }, { signal: 'SIGTERM' }, { exit: true, within: 12_000 }, { leave: 'idle' }, { exit: true }],
  },
  {
    // Node 22 and 24 wait for that client, for good; 26 cuts it, and so does the binary.
    name: 'SIGTERM with a connection to the port of the gateway that never said anything',
    node: 26,
    fresh: true,
    steps: [{ listening: true }, { from: 'silent', on: 18083, send: '' }, { signal: 'SIGTERM' }, { exit: true, within: 12_000 }, { leave: 'silent' }, { exit: true }],
  },
  {
    // Nest 12.6.3 waits for that client, for good; 12.7.6 cuts it.
    name: 'SIGTERM with half a request on the port of the gateway',
    fresh: true,
    steps: [{ listening: true }, { from: 'half', on: 18083, send: 'GET / HTTP/1.1\r\nHo' }, { signal: 'SIGTERM' }, { exit: true, within: 12_000 }, { leave: 'half' }, { exit: true }],
  },
  { name: 'SIGTERM without clients', fresh: true, steps: [{ listening: true }, { signal: 'SIGTERM' }, { exit: true }] },
];

const ROOMS = upgrade('/rooms');
const CLASS = upgrade('/class');
const ERRORS = upgrade('/errors');

/** Forms of applications: untyped clients, decorators on the class, filters of all kinds. */
const FORMS = [
  { name: 'rooms: join, say, leave', steps: [ROOMS, { from: 'b', send: ROOMS }, ask('join', 'x'), { from: 'b', send: ask('join', 'x') }, ask('say', { room: 'x', text: 'hi' }), ask('leave', { room: 'x' }), ask('leave', { room: 'x' }), ask('leave', { room: 'y' }), ask('leave'), { from: 'b', send: close(1000) }] },
  { name: 'every client, from a gateway and from a service', steps: [ROOMS, { from: 'b', send: ROOMS }, ask('all', 'news'), { from: 'http', send: 'POST /tell/told HTTP/1.1\r\nHost: h\r\nContent-Length: 0\r\n\r\n' }] },
  { name: 'what is set on a client', steps: [ROOMS, ask('own', 1), ask('own')] },
  ...[1000, 1005, 999, 3000, 'x'].map((code) => one(ROOMS, 'bad-close', code)),
  one(ROOMS, 5),
  one(ROOMS, '5'),
  { name: 'a message longer than `maxPayload` of the adapter', steps: [ROOMS, ask('own', 'x'.repeat(2000))] },
  one(CLASS, 'plain', 'x'),
  one(CLASS, 'admin'),
  one(CLASS, 'number', { n: '7' }),
  one(CLASS, 'number', { n: 'x' }),
  one(CLASS, 'number'),
  one(CLASS, 'even', [1, 2, 3, 4, 5, 6]),
  one(CLASS, 'even', []),
  one(CLASS, 'empty'),
  one(CLASS, 'ticks', undefined, { wait: 200 }),
  one(CLASS, 'nothing'),
  one(CLASS, 'late', 'yes'),
  one(CLASS, 'late', 'no'),
  { name: '`maxConcurrentMessages: 2` of the adapter', wait: 200, steps: [CLASS, together(ask('ticks'), ask('ticks'), ask('plain', 1), ask('late', 'a'), ask('late', 'b'))] },
  one(ERRORS, 'order', { item: 'tea', count: 2 }),
  one(ERRORS, 'order', { item: 3, count: 0 }),
  one(ERRORS, 'order', { item: 'tea', count: 1, more: true }),
  one(ERRORS, 'order'),
  one(ERRORS, 'order', 'x'),
  ...[['tea', { item: 3 }], [], 5].map((data) => one(ERRORS, 'order', data)),
  ...[{ item: 'tea', count: 1, more: true }, ['tea'], 'x'].map((data) => one(ERRORS, 'stripped', data)),
  one(ERRORS, 'ws'),
  one(ERRORS, 'ws-object'),
  one(ERRORS, 'http'),
  one(ERRORS, 'missing'),
  one(ERRORS, 'error'),
  one(ERRORS, 'caught', 'text'),
  { name: 'the forms in one packet', wait: 200, steps: [ERRORS, together(ask('missing'), ask('ws'), ask('order', { item: 3 }), ask('http'), ask('caught', 'x'), ask('ws-object'))] },
];

const SIGNATURES = [
  { name: 'hooks with `...args`', steps: [upgrade('/rest?a=1', { 'X-Rest': 'yes' }), close(3001)] },
  { name: 'hooks with `...[request]` and decorated parameters', steps: [upgrade('/decorated?a=1'), ask('a'), FIN] },
];

const EVENTS = upgrade('/events');
const pong = (payload) => frame(10, payload);
const LISTENERS = [
  { name: 'listeners in front of Nest and behind it', steps: [EVENTS, ask('listen'), ask('unknown'), close(3002, 'bye')] },
  ...['stop-early', 'stop-late'].map((event) => ({ name: `listeners that close the client: ${event}`, steps: [EVENTS, ask('listen'), ask(event)] })),
  { name: 'listeners: several messages in one packet', steps: [EVENTS, together(ask('listen'), ask('unknown'), frame(2, 'bytes'), text('{'))] },
  { name: 'listeners: ping and pong of the client', steps: [EVENTS, together(ping('a'), pong('b'), ping()), pong('later')] },
  { name: 'listeners: a bad frame', steps: [EVENTS, frame(3, 'x')] },
  { name: 'listeners: text that is no UTF-8', steps: [EVENTS, frame(1, Buffer.from([0xff]))] },
  { name: 'listeners: FIN', steps: [EVENTS, FIN] },
  { name: 'listeners: removed', steps: [EVENTS, ask('remove'), ask('unknown'), ask('unknown')] },
  { name: 'listeners: a message to a client that closes', steps: [EVENTS, ask('callback', true), ask('unknown')] },
  { name: '`send()` with a callback', steps: [EVENTS, ask('callback', false)] },
  { name: '`ping()` and `pong()`', steps: [EVENTS, ask('ping'), ask('ping', 'abc'), ask('ping', 5), ask('ping', null), ask('ping', 'x'.repeat(126)), ask('ping', {})] },
  { name: 'the heartbeat: who does not answer is cut off', fresh: true, wait: 500, steps: [{ listening: true }, EVENTS, { from: 'b', send: EVENTS }, { from: 'b', send: ask('heartbeat', 4) }] },
  { name: 'too many listeners', fresh: true, steps: [{ listening: true }, EVENTS, ask('many'), ask('many')] },
  { name: 'listeners: an error thrown in front of Nest', fresh: true, steps: [{ listening: true }, EVENTS, together(ask('throws-first'), ask('unknown')), { exit: true }] },
  ...['now', 'later'].map((how) => ({ name: `listeners: an error thrown ${how}`, fresh: true, steps: [{ listening: true }, EVENTS, ask('throw', how), ask('unknown'), { exit: true }] })),
];

const JOBS = upgrade('/jobs');
const PACKAGES = [
  { name: '`@OnEvent()` on a gateway', steps: [JOBS, ask('emit', { id: 1 }), ask('ship', 2)] },
  { name: '`@Interval()` on a gateway', fresh: true, wait: 200, steps: [{ listening: true }, JOBS, ask('await', 'interval')] },
  { name: '`@Cron()` on a gateway', fresh: true, wait: 1100, steps: [{ listening: true }, JOBS, ask('await', 'cron')] },
  { name: '`@Timeout()` on a gateway', fresh: true, env: { JOBS: '1' }, steps: [{ line: 'timeout 0' }] },
];

const BASE = ['who', 'hidden', 'twice', 'again'];
const BASES = [
  ...['/first', '/second'].map((path) => ({ name: `handlers of a base class: ${path}`, fresh: true, steps: [{ listening: true }, upgrade(path), ...BASE.map((event) => ask(event, 1)), ask('note', { text: 'x' }), ask('note', { text: 1 }), ask('generic', { a: 1 })] })),
  { name: '`@OnEvent()` of a base class', steps: [JOBS, ask('emit', 'base')] },
  { name: 'fields of an injected service and gateway', fresh: true, steps: [{ listening: true }, { from: 'c', send: get('/shared') }, upgrade('/first'), ask('tell', 'hi'), { from: 'd', send: get('/shared') }, ask('tell', 'ho')] },
];

const KINDS = upgrade('/kinds');
/** What a message holds instead of what the handler's types say. */
const WRONG = [undefined, null, true, 5, '', 'h\u00e9\ud83d\ude00', [], [1, 'a', null], {}, { length: 2, 0: 'a' }, { length: '2', 0: 'a' }];

const VALUES = [
  ...WRONG.map((ids) => one(KINDS, 'from', { ids })),
  one(KINDS, 'from-first', { ids: 'abc' }),
  ...['set', 'map', 'buffer', 'observable', 'promise', 'rejected'].map((kind) => one(KINDS, 'from-made', kind)),
  ...['interval', 'timer'].flatMap((event) => [undefined, null, -5, '10', true].map((ms) => one(KINDS, event, { ms }, { wait: 40 }))),
  ...[undefined, null, -1, 1.5, '2', 'x'].map((count) => one(KINDS, 'take', { count })),
  ...[...WRONG, 0, false, 1.5, [104, 105], [1, '2', 300, -1, 'x', 1.7], { type: 'Buffer', data: [104, 105] }].map((data) => one(KINDS, 'send', { data })),
  ...['nothing', 'map', 'buffer', 'text', 'binary', 'pieces'].map((kind) => one(KINDS, 'send-made', kind)),
  one(KINDS, 'client'),
  // Node warns of the first `NaN` only.
  { name: 'timers of what is no number', node: 24, fresh: true, wait: 40, steps: [{ listening: true }, KINDS, ask('interval', { ms: 'x' }), ask('timer', { ms: {} }), ask('interval', { ms: 'x' })] },
  { name: '`client.send()` of a Date', fresh: true, env: { TZ: 'UTC' }, steps: [{ listening: true }, KINDS, ask('send-made', 'date')] },
  { name: 'a promise of `afterInit()` that is rejected', fresh: true, env: { INIT: 'rejects' }, steps: [{ exit: true }] },
];

/** By app, by group. */
export const ROWS = {
  'sample-16-gateways-ws': {
    sample: [
      { name: 'the event of the sample', on: 18080, steps: [upgrade('/'), ask('events', {}), ask('events'), close(1000), FIN] },
      { name: "Node's WebSocket", on: 18080, steps: [{ websocket: ['{"event":"events","data":{}}'] }] },
      { name: 'the port of the application has no gateway', steps: [upgrade('/')] },
      { name: 'the port of the gateway has no routes', on: 18080, steps: [get('/')] },
    ],
  },
  'ws-paths': { paths: PATHS, ports: PORTS },
  'ws-pipeline': {
    handshakes: HANDSHAKES,
    messages: MESSAGES,
    order: ORDER,
    frames: FRAMES,
    closes: CLOSES,
    hooks: HOOKS,
    enhancers: ENHANCERS,
    pushes: PUSHES,
    flow: FLOWS,
    client: [{ name: "Node's WebSocket", steps: [{ websocket: ['{"event":"echo","data":"한"}', '{"event":"events"}', '{"event":"refused"}'], path: '/ws' }] }],
  },
  'ws-logger': { messages: [one(upgrade('/cats'), 'find'), one(upgrade('/dogs'), 'find', undefined, { name: 'the same event of another gateway' }), one(upgrade('/cats'), 'lose', 1), { name: 'a bad frame', steps: [upgrade('/cats'), frame(3, 'x')] }] },
  'ws-shutdown': { shutdown: SHUTDOWN },
  'ws-forms': { forms: FORMS, signatures: SIGNATURES, listeners: LISTENERS, packages: PACKAGES, bases: BASES, values: VALUES },
};
