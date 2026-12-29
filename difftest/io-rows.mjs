// The rows of io.mjs: what the clients of each application do. A step:
//   { from, kind }      a client by its name; its first step connects it, over a raw WebSocket
//                       (`ws`), by requests (`polling`) or with socket.io-client (`real`)
//     join, auth, query, headers, path, on   how, and to which namespace, path and port
//     emit: [event, ...args]   an event; 'ACK' at the end: it wants an acknowledgement
//     emits: [...]             several, in one write
//     send                     messages of engine.io as they are
//     to                       the namespace, if it is not the one of `join`
//     answers                  what the real client answers from now on
//     mute                     no answer to heartbeats from now on
//     leave, disconnect        ends the connection; `disconnect`: with a packet
//     wait                     the longest timer that runs, and room for a machine that stalls
//     hasty                    only until the server has read it
//   { http: [method, target, headers, body] }
//   { line }, { listening }, { signal }, { exit }   of a row with a server of its own (`fresh`,
//                            with `env` in its environment)

const LEAVE = { leave: true };
const main = { from: 'a', join: '/' };

const joined = (name, join, more) => ({ from: name, join, ...more });
/** Joins a namespace, then one step for each of `emits`. */
const talk = (join, emits, more) => [joined('a', join, more), ...emits.map((emit) => ({ from: 'a', emit }))];
const row = (name, steps, more) => ({ name, steps, ...more });

const ann = joined('ann', '/chat', { auth: { name: 'Ann' }, query: { device: 'phone' } });
const bob = joined('bob', '/chat', { auth: { name: 'Bob' } });
const cat = joined('cat', '/chat', { auth: { name: 'Cat' }, kind: 'real' });
const inRoom = (...names) => names.map((from) => ({ from, emit: ['join', { room: 'r1' }, 'ACK'] }));

const cors = (origin, method = 'GET', more = {}) => ['http', [method, '/socket.io/?EIO=4&transport=polling', { ...(origin ? { Origin: origin } : {}), ...more }]];
const http = (...request) => ({ http: request });

export const ROWS = {
  'sample-02-gateways': [
    row('events', talk('/', [['events', { test: 'test' }], ['events', { test: 'test' }, 'ACK']])),
    row('identity', talk('/', [['identity', 0, 'ACK'], ['identity', 7], ['identity', 'x', 'ACK'], ['identity', { a: [1] }, 'ACK'], ['identity', 'ACK']])),
    row('two arguments', talk('/', [['identity', 1, 2, 'ACK']])),
    row('no such event', talk('/', [['nothing', 1, 'ACK']])),
    row('in one packet: identity, events, identity', [main, { from: 'a', emits: [['identity', 1, 'ACK'], ['events', {}], ['identity', 2, 'ACK']] }]),
    row('polling', [{ ...main, kind: 'polling' }, { from: 'a', emit: ['events', {}] }, { from: 'a', emit: ['identity', 5, 'ACK'] }]),
    row('polling, three in one request', [{ ...main, kind: 'polling' }, { from: 'a', emits: [['identity', 1, 'ACK'], ['events', {}], ['identity', 2, 'ACK']] }]),
    row('the real client, with its upgrade', [{ ...main, kind: 'real' }, { from: 'a', emit: ['events', { test: 'test' }] }, { from: 'a', emit: ['identity', 3, 'ACK'] }, { from: 'a', disconnect: true }]),
    row('the real client, WebSocket only', [{ ...main, kind: 'real', transports: ['websocket'] }, { from: 'a', emit: ['identity', 3, 'ACK'] }]),
    row('CORS, any origin', [http(...cors('https://any.example')[1]), http(...cors('https://any.example', 'OPTIONS', { 'Access-Control-Request-Method': 'POST' })[1]), http(...cors(null)[1])]),
    row('no such namespace', [joined('a', '/other')]),
    row('HTTP beside it', [http('GET', '/'), http('GET', '/socket.io/socket.io.js'), http('GET', '/socket.io/?EIO=3&transport=polling')]),
  ],

  'io-chat': [
    row('without a name', [joined('a', '/chat')]),
    row('without a name, the real client', [joined('a', '/chat', { kind: 'real' })]),
    row('two in the lobby', [ann, bob, { from: 'ann', send: '41/chat,' }, { from: 'ann', ...LEAVE }]),
    row('one connection, two namespaces', [ann, { from: 'ann', send: '40' }, { from: 'ann', emit: ['online', 'ACK'] }, { from: 'ann', send: '41' }, { from: 'ann', emit: ['online', 'ACK'] }]),
    row('join and say', [ann, bob, ...inRoom('ann', 'bob'), { from: 'bob', emit: ['say', { room: 'r1', text: 'hi' }, 'ACK'] }]),
    row('leave', [ann, bob, ...inRoom('ann', 'bob'), { from: 'ann', emit: ['leave', { room: 'r1' }, 'ACK'] }, { from: 'bob', emit: ['say', { room: 'r1', text: 'alone' }, 'ACK'] }, { from: 'ann', emit: ['say', { room: 'r1', text: 'no' }, 'ACK'] }]),
    row('say in a room one is not in', [ann, bob, { from: 'ann', emit: ['say', { room: 'r1', text: 'no' }, 'ACK'] }]),
    row('say to the others', [ann, bob, cat, ...inRoom('ann', 'bob', 'cat'), { from: 'ann', emit: ['say-others', { room: 'r1', text: 'you' }] }]),
    row('say except', [ann, bob, cat, ...inRoom('ann'), { from: 'bob', emit: ['say-except', { room: 'r1', text: 'not Ann' }] }]),
    row('who is in a room', [ann, bob, ...inRoom('ann'), { from: 'bob', emit: ['who', { room: 'r1' }, 'ACK'] }, { from: 'bob', emit: ['who', { room: 'none' }, 'ACK'] }]),
    row('who is there', [ann, bob, cat, { from: 'cat', emit: ['all', 'ACK'] }]),
    row('the client answers', [{ ...cat, answers: 'yes' }, { from: 'cat', emit: ['ask', 'well?'] }]),
    row('a raw client answers', [ann, { from: 'ann', emit: ['ask', 'well?'] }, { from: 'ann', send: '43/chat,0["raw"]' }, { from: 'ann', send: '43/chat,0["again"]' }]),
    row('the client answers in time', [{ ...cat, answers: 'yes' }, { from: 'cat', emit: ['ask-in-time', 'well?'], wait: 600 }]),
    row('the client answers too late', [cat, { from: 'cat', emit: ['ask-in-time', 'well?'], wait: 600 }]),
    row('ask and wait', [{ ...cat, answers: 'yes' }, { from: 'cat', emit: ['ask-and-wait', 'well?', 'ACK'], wait: 600 }]),
    row('ask and wait in vain', [cat, { from: 'cat', emit: ['ask-and-wait', 'well?', 'ACK'], wait: 600 }]),
    row('poll everybody', [{ ...cat, answers: 'cat' }, { ...cat, from: 'dan', auth: { name: 'Dan' }, answers: 'dan' }, { from: 'cat', emit: ['poll', 'who?', 'ACK'], wait: 700 }]),
    row('poll, one does not answer', [{ ...cat, answers: 'cat' }, { ...cat, from: 'dan', auth: { name: 'Dan' } }, { from: 'cat', emit: ['poll', 'who?', 'ACK'], wait: 700 }]),
    row('a receipt by hand', [ann, { from: 'ann', emit: ['receipt', 'four', 'ACK'] }, { from: 'ann', emit: ['receipt-perhaps', 'ACK'] }, { from: 'ann', emit: ['receipt-perhaps'] }]),
    row('a receipt nobody wants', [ann, { from: 'ann', emit: ['receipt', 'four'] }, { from: 'ann', emit: ['online', 'ACK'] }]),
    row('close a room', [ann, bob, ...inRoom('ann', 'bob'), { from: 'ann', emit: ['close-room', { room: 'r1' }] }, { from: 'bob', emit: ['say', { room: 'r1', text: 'x' }, 'ACK'] }]),
    row('kick', [ann, bob, cat, { from: 'ann', emit: ['kick', { name: 'Bob' }, 'ACK'] }, { from: 'ann', emit: ['kick', { name: 'Cat' }, 'ACK'] }]),
    row('news from a service', [main, ann, http('POST', '/news', { 'Content-Type': 'application/json' }, '{"title":"rain"}'), http('POST', '/news', { 'Content-Type': 'application/json' }, '{"title":"storm!"}'), joined('late', '/'), http('GET', '/news')]),
    row('the last connection breaks', [ann, bob, { from: 'bob', ...LEAVE }]),
    row('polling', [{ ...ann, kind: 'polling' }, bob, { from: 'ann', emit: ['join', { room: 'r1' }, 'ACK'] }, { from: 'ann', send: '41/chat,' }]),
    row('CORS: a known origin', [http(...cors('https://chat.example')[1]), http(...cors('https://chat.example', 'OPTIONS', { 'Access-Control-Request-Method': 'POST', 'Access-Control-Request-Headers': 'x-a' })[1])]),
    row('CORS: another origin', [http(...cors('https://evil.example')[1]), http(...cors('https://evil.example', 'OPTIONS')[1])]),
  ],

  'io-pipeline': [
    ...[
      ['text', ['echo', 'x', 'ACK']], ['an object', ['echo', { a: 1 }, 'ACK']], ['no data', ['echo', 'ACK']], ['two arguments', ['echo', 1, { b: 2 }, 'ACK']], ['an array', ['echo', [1, 2], 'ACK']],
      ['an object with an event', ['echo', { event: 'mine', data: 3 }, 'ACK']], ['no acknowledgement wanted', ['echo', 'x']],
      ['nothing', ['nothing', 'ACK']], ['null', ['null', 'ACK']], ['zero', ['zero', 'ACK']], ['false', ['false', 'ACK']], ['empty', ['empty', 'ACK']],
      ['event', ['event', 5, 'ACK']], ['event without data', ['event']], ['event-empty', ['event-empty', 'ACK']], ['event-reserved', ['event-reserved', 'ACK']],
      ['later', ['later', 20, 'ACK']], ['events', ['events', 'ACK']], ['values', ['values', 'ACK']],
      ['refused', ['refused', { a: 1 }, 'ACK']], ['refused-object', ['refused-object', 'ACK']], ['refused-later', ['refused-later', 'ACK']], ['failed', ['failed', 'x', 'ACK']], ['bad-request', ['bad-request', 'ACK']], ['events-refused', ['events-refused', 'x', 'ACK']],
      ['plain', ['plain', 'x', 'ACK']], ['plain without data', ['plain', 'ACK']], ['plain-ack', ['plain-ack', 'x', 'ACK']], ['ack-type', ['ack-type', 'ACK']], ['ack-type without one', ['ack-type']],
      ['two-emits', ['two-emits', 'ACK']], ['twice', ['twice']], ['a number', ['5', 'ACK']], ['disconnecting from a client', ['disconnecting', 'x', 'ACK']],
    ].map(([name, emit]) => row(name, talk('/answers', [emit]))),
    row('ticks', [joined('a', '/answers'), { from: 'a', emit: ['ticks'], wait: 120 }]),
    row('leaving', talk('/answers', [['leaving', 'ACK']])),
    row('a client leaves its Observable', [joined('a', '/answers'), { from: 'a', emits: [['ticks-forever'], ['leaving']] }]),
    row('bytes', [joined('a', '/answers'), { from: 'a', send: ['451-/answers,7["echo",{"_placeholder":true,"num":0}]', Buffer.from([1, 2, 255])] }, { from: 'a', send: ['451-/answers,["refused",{"b":{"_placeholder":true,"num":0}}]', Buffer.from('b')] }]),
    row('the same bytes twice', [joined('a', '/answers'), { from: 'a', send: ['451-/answers,7["echo",{"_placeholder":true,"num":0},{"_placeholder":true,"num":0}]', Buffer.from('x')] }]),
    row('no packet', [joined('a', '/answers'), { from: 'a', send: '42/answers,{"a":1}' }]),
    row('in one packet: later 40, later 10, echo, refused, event', [joined('a', '/answers'), { from: 'a', emits: [['later', 40, 'ACK'], ['later', 10, 'ACK'], ['echo', 1, 'ACK'], ['refused'], ['event', 2]], wait: 50 }]),
    row('in one packet: refused-object, echo, events, zero, failed', [joined('a', '/answers'), { from: 'a', emits: [['refused-object'], ['echo', 1, 'ACK'], ['events'], ['zero', 'ACK'], ['failed']] }]),
    row('in one packet: everything around', [joined('a', '/around', { auth: { role: 'admin' } }), { from: 'a', emits: [['all-of-it', 1, 'ACK'], ['wrapped', 2, 'ACK'], ['guarded', 3, 'ACK'], ['stamped', 4, 'ACK'], ['order', { item: 'tea', count: 2 }, 'ACK'], ['told', 5], ['answered', 'ACK']] }]),
    ...[
      ['guarded, nobody', undefined, ['guarded', 1, 'ACK']], ['guarded, an admin', { role: 'admin' }, ['guarded', 1, 'ACK']], ['wrapped', undefined, ['wrapped', { a: 1 }, 'ACK']], ['answered', undefined, ['answered', 'ACK']],
      ['stamped', undefined, ['stamped', 'x', 'ACK']], ['stamped, bad', undefined, ['stamped', 'bad', 'ACK']], ['order', undefined, ['order', { item: 'tea', count: 2 }, 'ACK']], ['order, wrong', undefined, ['order', { item: 1, count: 0 }, 'ACK']], ['told', undefined, ['told', 'x']], ['not-told', undefined, ['not-told']], ['all', undefined, ['all', 'x']],
      ['all-of-it, nobody', undefined, ['all-of-it', 1, 'ACK']], ['all-of-it, an admin', { role: 'admin' }, ['all-of-it', 1, 'ACK']],
    ].map(([name, auth, emit]) => row(name, talk('/around', [emit], { auth }))),
    row('an exception is for its client', [joined('a', '/answers'), joined('b', '/answers'), { from: 'b', emit: ['refused', 'mine'] }]),
    row('hooks', [joined('a', '/hooks'), { from: 'a', emit: ['hello', 'ACK'] }, { from: 'a', send: '41/hooks,' }]),
    ...['out', 'cut', 'error', 'later', 'bye-error'].map((wants) => row(`hooks, ${wants}`, [joined('a', '/hooks', { query: { wants } }), { from: 'a', emit: ['hello', 'ACK'] }, { from: 'a', ...LEAVE }])),
    row('hooks, one ends all', [joined('a', '/hooks', { query: { wants: 'all' } }), joined('b', '/hooks'), joined('c', '/hooks'), { from: 'a', ...LEAVE }]),
    row('the main namespace', [joined('a', '/hooks'), { from: 'a', send: '40' }, { from: 'a', to: '/', emit: ['hello', 'ACK'] }, { from: 'a', to: '/', emit: ['namespaces', 'ACK'] }]),
    row('any: a room', [joined('a', '/any', { query: { user: 'A' } }), joined('b', '/any', { query: { user: 'B' } }), { from: 'a', emit: ['room', 'x', 'ACK'] }, { from: 'b', emit: ['room', 'x', 'ACK'] }]),
    row('any: everybody', [joined('a', '/any', { query: { user: 'A' } }), joined('b', '/any'), { from: 'a', emit: ['to-all', [1, null]] }, { from: 'a', emit: ['set', 1, 'ACK'] }]),
  ],

  'io-forms': [
    row('enter', [joined('a', '/game', { headers: { Authorization: 'Bearer t' } }), joined('b', '/game', { auth: { token: 'u' } }), { from: 'a', emit: ['enter', { name: 'Ann', more: 1 }, 'ACK'] }, { from: 'b', emit: ['enter', { name: 'Bob', table: 2 }, 'ACK'] }, { from: 'b', ...LEAVE }]),
    row('enter, wrong', talk('/game', [['enter', { name: 1 }, 'ACK'], ['enter', 'x'], ['enter']])),
    row('a bad token', [joined('a', '/game', { auth: { token: 'bad' } })]),
    row('score', [joined('a', '/game'), joined('b', '/game'), { from: 'a', emit: ['score', { points: 1 }, 'ACK'] }, { from: 'a', emit: ['enter', { name: 'Ann' }] }, { from: 'b', emit: ['enter', { name: 'Bob' }] }, { from: 'a', emit: ['score', { points: 2 }, 'ACK'] }]),
    row('tell', [joined('a', '/game'), joined('b', '/game'), { from: 'a', emit: ['enter', { name: 'Ann' }] }, { from: 'b', emit: ['tell', 'x', 'ACK'] }]),
    row('later', [joined('a', '/game'), { from: 'a', emit: ['enter', { name: 'Ann' }] }, { from: 'a', emit: ['later', 30, 'ACK'], wait: 40 }]),
    row('a global guard', [...talk('/game', [['tell', { forbidden: true }, 'ACK']]), { from: 'a', emits: [['tell', { forbidden: true }], ['score', { points: 1 }, 'ACK']] }]),
    row('ids', [main, { from: 'b', join: '/' }, { from: 'b', emit: ['ids', 'ACK'] }]),
    row('by id', [main, { from: 'b', join: '/', kind: 'real' }, { from: 'a', emit: ['by-id', { index: 1, text: 'x' }, 'ACK'] }, { from: 'a', emit: ['by-id', { index: 0, text: 'y' }, 'ACK'] }, { from: 'a', emit: ['by-id', { index: 9, text: 'z' }, 'ACK'] }]),
    ...['rooms', 'several', 'values', 'remote', 'object', 'thrown'].map((event) => row(event, [main, { from: 'b', join: '/', kind: 'real' }, { from: 'a', emit: [event, 'ACK'] }, { from: 'b', emit: [event, 'x', 'ACK'] }])),
    row('acks', [main, ...[0, 1, 2, 3].map((which) => ({ from: 'a', emit: ['acks', which, 'ACK'] })), { from: 'b', join: '/', kind: 'real' }, ...[0, 1, 2, 3].map((which) => ({ from: 'b', emit: ['acks', which, 'ACK'] }))]),
    row('all out', [main, { from: 'b', join: '/', kind: 'real' }, { from: 'a', emit: ['out', false] }]),
    row('all out, closed', [main, { from: 'b', join: '/', kind: 'real' }, { from: 'a', emit: ['out', true] }]),
    row('CORS', [http(...cors('https://a.example')[1]), http('GET', '/', { Origin: 'https://a.example' })]),
    row('a promise of `afterInit()` that is rejected', [{ exit: true }], { fresh: true, env: { INIT: 'rejects' } }),
  ],

  'io-more': [
    row('a guard that skips the gateway', [{ listening: true }, http('GET', '/limited'), http('GET', '/limited'), http('GET', '/limited'), joined('a', '/limited'), ...[1, 2, 3, 4].map((n) => ({ from: 'a', emit: ['free', n, 'ACK'] })), { signal: 'SIGTERM' }, { exit: true }], { fresh: true }),
    row('the response of a message', talk('/limited', [['status', { statusCode: 5 }, 'ACK'], ['status', 'text', 'ACK'], ['status', 'ACK'], ['status', null, 'ACK'], ['status', 1, 'ACK']])),
    row('the filter of Nest by itself', talk('/limited', [['refused', 'why', 'ACK'], ['refused', 'ACK'], ['own-first', 'ACK'], ['base-first', 'ACK']])),
    row('the request of a client', talk('/forms', [['request', 'ACK']], { headers: { 'X-Token': 't' } })),
    row('the request of a client, polling', talk('/forms', [['request', 'ACK'], ['conn', 'ACK']], { kind: 'polling' })),
    row('the connection of a client', talk('/forms', [['conn', 'ACK']])),
    row('the connection of the real client', [joined('a', '/forms', { kind: 'real', transports: ['websocket'] }), { from: 'a', emit: ['conn', 'ACK'] }]),
    row('ids of the clients', [joined('a', '/forms'), joined('b', '/forms'), { from: 'a', emit: ['sids', 'ACK'] }, { from: 'b', emit: ['sids', 'ACK'] }]),
    row('a list as arguments', [joined('b', '/forms'), ...talk('/forms', [['list', [1, { a: 2 }, null]], ['list', []], ['list', 'ab'], ['list', 5], ['list', null], ['list', { a: 1 }]])]),
    row('data by a key', talk('/forms', [['data', 'x', 'ACK'], ['data', 'x', 'ACK'], ['data', 'y z', 'ACK'], ['data', 5, 'ACK']])),
    row('what join gives', talk('/forms', [['join', 'r', 'ACK']])),
    row('exceptions of its own', talk('/forms', [0, 1, 2, 3, 4].flatMap((which) => [['own', which], ['own-caught', which, 'ACK']]))),
    row('a filter that acknowledges', talk('/forms', [['answered', { a: 1 }, 'ACK'], ['answered', 'ACK'], ['answered', 'x'], ['answered'], ['answered-by-hand', 1, 'ACK'], ['answered-by-hand', 1]])),
    row('an acknowledgement as a value', talk('/forms', [['ack-itself', 1, 'ACK'], ['ack-itself', 1]])),
    ...['x', 'none', 'bad', 'data', 'out'].map((token) => row(`middleware, ${token}`, [joined('a', '/watched', { auth: { token } })])),
    row('middleware, the real client', [joined('a', '/watched', { kind: 'real', auth: { token: 'none' } }), joined('b', '/watched', { kind: 'real', auth: { token: 'x' } }), { from: 'b', emit: ['sum', 1, 2, 'ACK'] }]),
    row('listeners', talk('/watched', [['say', 1], ['say', 'x', 2], ['say'], ['never', 1], ['sum', 1, 2, 'ACK'], ['perhaps', 1, 'ACK'], ['perhaps', 1], ['once', 1], ['once', 2], ['both', 1], ['both', 2], ['both', 3]], { auth: { token: 'x' } })),
    row('listeners of a middleware', talk('/watched', [['order', 1], ['asked', 1, 'ACK'], ['asked', 1, 'ACK']], { auth: { token: 'x' } })),
    row('a listener that throws', [{ listening: true }, joined('a', '/watched', { auth: { token: 'x' } }), { from: 'a', emits: [['lost', 1], ['order', 1]] }, { exit: true }], { fresh: true }),
    row('a middleware that throws behind next()', [{ listening: true }, joined('a', '/watched', { auth: { token: 'throws' } }), { exit: true }], { fresh: true }),
    row('listeners, the client leaves', [joined('a', '/watched', { auth: { token: 'x' } }), { from: 'a', send: '41/watched,' }]),
    row('listeners, the connection breaks', [joined('a', '/watched', { auth: { token: 'x' } }), { from: 'a', ...LEAVE }]),
    row('listeners, no packet', [joined('a', '/watched', { auth: { token: 'x' } }), { from: 'a', send: '42/watched,{"a":1}' }]),
  ],

  'io-paths': [
    row('a path', talk('/', [['path', 'ACK']], { path: '/events' })),
    row('a namespace on the same path', talk('/more', [['path', 'ACK'], ['path', 'long enough for ten bytes', 'ACK']], { path: '/events' })),
    row('the default path is no one\'s', [http('GET', '/socket.io/?EIO=4&transport=polling'), http('GET', '/api/events'), http('GET', '/events')]),
    row('two at a time, three wait', [joined('a', '/', { path: '/events' }), { from: 'a', emits: [300, 90, 90, 210, 30].map((ms) => ['slow', ms, 'ACK']), wait: 450 }]),
    row('more than three wait', [joined('a', '/', { path: '/events' }), { from: 'a', emits: [60, 60, 1, 1, 1, 1, 1].map((ms) => ['slow', ms, 'ACK']), wait: 100 }]),
    row('the handshake', talk('/', [['handshake', 'ACK']], { path: '/events', headers: { 'X-Token': 't', Origin: 'https://a.example' }, query: { room: 'r' }, auth: { a: 1 } })),
    row('CORS of a path', [http('GET', '/events/?EIO=4&transport=websocket', { Origin: 'https://b.example' }), http('OPTIONS', '/events/?EIO=4&transport=polling', { Origin: 'https://b.example', 'Access-Control-Request-Method': 'POST' }), http('OPTIONS', '/events/?EIO=4&transport=polling', { Origin: 'https://no.example' })]),
    row('WebSocket only', [http('GET', '/ws-only/?EIO=4&transport=polling'), http('GET', '/ws-only/socket.io.js'), ...talk('/', [['length', 'four', 'ACK']], { path: '/ws-only' })]),
    row('bytes', [joined('a', '/', { path: '/ws-only' }), { from: 'a', send: ['451-1["bytes",{"_placeholder":true,"num":0}]', Buffer.from('abc')] }]),
    row('longer than allowed', talk('/', [['length', 'x'.repeat(100), 'ACK']], { path: '/ws-only' })),
    row('no answer to a heartbeat', [joined('a', '/', { path: '/ws-only' }), { from: 'a', mute: true, wait: 500 }]),
    row('answers to heartbeats', [joined('a', '/', { path: '/ws-only' }), { from: 'a', emit: ['length', 'x', 'ACK'], wait: 900 }]),
    row('a port of its own', [...talk('/', [['path', 'ACK']], { path: '/own', on: 18084 }), ...['b'].flatMap((from) => [joined(from, '/inner', { path: '/own', on: 18084 }), { from, emit: ['path', 'ACK'] }])]),
    row('a port of its own, HTTP', [{ http: ['GET', '/own/?EIO=4&transport=polling&x=1', { Origin: 'https://x.example' }], on: 18084 }, { http: ['GET', '/own/?transport=polling'], on: 18084 }]),
  ],
};

const shutdown = (port, more) => [
  row('clients of every kind, SIGTERM', [
    { listening: true },
    joined('a', '/', { query: { name: 'a' } }),
    { ...joined('p', '/', { query: { name: 'p' } }), kind: 'polling' },
    { ...joined('r', '/', { query: { name: 'r' } }), kind: 'real', transports: ['websocket'] },
    { ...joined('own', '/'), on: port },
    { from: 'a', emit: ['slow', 2700, 'ACK'], hasty: true },
    { signal: 'SIGTERM' },
    { line: 'onModuleDestroy begins' },
    { from: 'a', emit: ['hello', 'ACK'] },
    { line: 'beforeApplicationShutdown SIGTERM begins' },
    { from: 'a', emit: ['hello', 'ACK'] },
    { exit: true },
  ], { fresh: true }),
  row('clients while it starts', [{ line: 'onApplicationBootstrap begins' }, { ...joined('early', '/'), on: port }, { listening: true }, { ...joined('late', '/'), on: port }, { from: 'late', emit: ['hello', 'ACK'] }, { signal: 'SIGTERM' }, { exit: true }], { fresh: true }),
  row('nobody, SIGTERM', [{ listening: true }, { signal: 'SIGTERM' }, { exit: true }], { fresh: true }),
  ...(more ?? []),
];
ROWS['io-shutdown'] = shutdown(18085);
ROWS['io-shutdown-force'] = shutdown(18086);

for (const [app, rows] of Object.entries(ROWS)) {
  const twice = rows.find(({ name }, i) => rows.findIndex((other) => other.name === name) !== i);
  if (twice) throw new Error(`${app} has two rows \`${twice.name}\``);
}

const chat = 'chat.gateway.js';
const answers = 'answers.gateway.js';

export const CONTROLS = [
  { name: 'nothing changed, io-chat', app: 'io-chat', edits: [], red: [] },
  { name: 'nothing changed, io-pipeline', app: 'io-pipeline', edits: [], red: [] },
  { name: 'an acknowledgement is lost', app: 'io-chat', edits: [[chat, 'return { left: room };', '']], red: ['leave'], green: ['join and say', 'kick'] },
  { name: 'a room is not left', app: 'io-chat', edits: [[chat, 'client.leave(room);', '']], red: ['leave'], green: ['join and say', 'close a room'] },
  { name: 'an exception goes to everybody', app: 'io-pipeline', edits: [[answers, "throw new websockets_1.WsException('no such thing');", "client.nsp.emit('exception', { status: 'error', message: 'no such thing', cause: { pattern: 'refused', data } });"], [answers, 'refused() {', 'refused(client, data) {']], red: ['an exception is for its client'], green: ['refused', 'refused-object'] },
  { name: 'two emits swapped', app: 'io-pipeline', edits: [[answers, "client.emit('first', 1);", ''], [answers, "client.emit('second', 2);", "client.emit('second', 2); client.emit('first', 1);"]], red: ['two-emits'], green: ['events', 'refused'] },
  { name: 'another reason of a disconnect', app: 'io-pipeline', edits: [['hooks.gateway.js', '`second: gone, ${reason}`', "`second: gone, ${reason.replace('client namespace', 'server namespace')}`"]], red: ['hooks'], green: ['hooks, out', 'hooks, later'] },
  { name: 'CORS without credentials', app: 'io-chat', edits: [[chat, 'credentials: true', 'credentials: false']], red: ['CORS: a known origin', 'CORS: another origin'], green: ['leave'] },
  { name: 'an event is acknowledged', app: 'io-pipeline', edits: [[answers, "return { event: 'answer', data };", 'return data;']], red: ['event', 'event without data', 'in one packet: later 40, later 10, echo, refused, event'], green: ['events', 'refused'] },
  { name: 'an answer some microtasks later', app: 'io-pipeline', edits: [[answers, 'echo(data) {\n        return data;', 'async echo(data) {\n        for (let i = 0; i < 9; i++) await null;\n        return data;']], red: ['in one packet: later 40, later 10, echo, refused, event', 'in one packet: refused-object, echo, events, zero, failed'], green: ['text', 'an object', 'no data'] },
  { name: 'the gateways in another order', app: 'io-pipeline', edits: [['app.module.js', 'hooks_gateway_js_1.FirstGateway, hooks_gateway_js_1.SecondGateway', 'hooks_gateway_js_1.SecondGateway, hooks_gateway_js_1.FirstGateway']], red: ['startup', 'hooks', 'hooks, out', 'hooks, cut'], green: ['text'] },
  { name: 'a client hears itself', app: 'io-chat', edits: [[chat, "client.broadcast.to(said.room).emit('message'", "this.server.to(said.room).emit('message'"]], red: ['say to the others'], green: ['join and say'] },
];
