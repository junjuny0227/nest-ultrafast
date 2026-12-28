// The generated cases of the oracle: packets, valid or nearly, over both transports and cut at
// random places; then the real client, and the end of the servers.

import { createRequire } from 'node:module';

/** Packets of Socket.IO, most of them well-formed. */
export const packets = ({ below, many, pick, random }) => {
  const json = (deep = 3) => pick([
    () => below(100), () => -random(), () => null, () => true, () => pick(['', 'a', 'é', '한', '😀', '\u2028', '"\\', '\u0000\u001f', 'x'.repeat(below(300))]),
    ...(deep ? [() => many(3, () => json(deep - 1)), () => Object.fromEntries(many(3, () => [pick(['a', 'b', '1', '0', 'é', '_placeholder', 'num']), json(deep - 1)]))] : []),
  ])();
  const harmless = ['echo', 'ack', 'soon', 'sooner', 'data', 'rooms', 'volatile', 'burst', 'unknown', 'bytes'];
  const args = (name) => (name === 'burst' ? [below(5)] : many(3, () => json()));
  const event = () => { const name = pick(harmless); return `42${random() < 0.4 ? below(1000) : ''}${JSON.stringify([name, ...args(name)])}`; };
  const binary = () => {
    const count = 1 + below(3);
    const data = Array.from({ length: count }, (_, num) => ({ _placeholder: true, num }));
    return [`45${count}-${random() < 0.4 ? below(100) : ''}${JSON.stringify([pick(['echo', 'ack', 'send back']), ...data, json(1)])}`, ...data.map(() => Buffer.from(many(20, () => below(256))))];
  };
  const mutated = () => {
    const text = event();
    const at = below(text.length);
    const char = pick(['', '[', '"', ' ', '4', '/', ',', '-', '0', 'x', '\u00a0', '{']);
    return text.slice(0, at) + char + text.slice(at + pick([0, 1, 1, 3]));
  };
  return { json, event, binary, mutated };
};

export default (kit) => {
  const { SEP, add, below, frame, many, message, ours, pick, random, root, sleep, theirs } = kit;
  const { event, binary, mutated } = packets(kit);
  const encoded = (data) => (typeof data === 'string' ? data : `b${data.toString('base64')}`);

  // Packets in one write come in one read: one turn on both sides.
  for (let i = 0; i < 500; i++) {
    const turns = Array.from({ length: 1 + below(4) }, () => many(5, () => (random() < 0.2 ? binary() : random() < 0.06 ? [mutated()] : [event()])).flat());
    add(`generated websocket ${i}`, async (side) => {
      const wire = await side.ws();
      for (const turn of turns) await side.say(wire, ...turn);
    }, { base: pick(['/socket.io/', '/plain/', '/ws/']) });
  }
  // However the bytes are cut, the answers of these are the same.
  // (Not so with a packet that ends the session: which events in front of it are still told
  // depends on the reads. An argument that looks like an attachment makes such a packet.)
  const whole = () => {
    const made = binary();
    return made[0].split('_placeholder').length === made.length ? made : whole();
  };
  for (let i = 0; i < 250; i++) {
    const sent = many(8, () => (random() < 0.3 ? whole() : [event().replace(/soon(er)?|volatile/, 'echo')])).flat();
    const bytes = Buffer.concat([...sent.map((data) => message(data)), ...(random() < 0.3 ? [frame(9, 'ping')] : []), message('421["ack","last"]')]);
    const cuts = many(6, () => below(bytes.length)).sort((a, b) => a - b);
    add(`generated websocket, cut ${i}`, async (side) => {
      const wire = await side.ws();
      let from = 0;
      for (const cut of [...cuts, bytes.length]) {
        wire.send(bytes.subarray(from, cut));
        from = cut;
        await new Promise(setImmediate);
      }
      const got = await wire.until((item) => item === 'text 431["last"]');
      // A pong goes out when the ping is read, answers at the end of the turn: the cuts and
      // the system decide which is first.
      const isPong = (item) => item.startsWith('frame 8a');
      side.note(got.filter((item) => !isPong(item)), got.filter(isPong));
    }, { base: pick(['/socket.io/', '/plain/']) });
  }
  for (let i = 0; i < 400; i++) {
    const posts = Array.from({ length: 1 + below(4) }, () => many(5, () => (random() < 0.2 ? binary() : random() < 0.06 ? [mutated()] : [event()])).flat());
    const headers = pick([{}, {}, { 'Accept-Encoding': 'gzip' }]);
    const jsonp = random() < 0.15;
    const waits = random() < 0.3;
    const cut = random() < 0.3;
    add(`generated polling ${i}`, async (side) => {
      await side.poll({ query: jsonp ? '&j=0' : '' });
      for (const post of posts) {
        // (Half of a character can go in no body.)
        const text = [...post, '421["ack","last"]'].map(encoded).join(SEP).toWellFormed();
        const body = jsonp ? `d=${encodeURIComponent(text.replace(/\n/g, '\\n'))}` : text;
        const get = waits ? side.get({ headers, quiet: true }) : undefined;
        if (get) await side.arrived();
        if (cut) {
          const wire = side.wire();
          const bytes = side.request('POST', side.url(side.query), { body });
          const at = bytes.length - 1 - below(0) - Math.floor(Buffer.byteLength(body) / 2);
          wire.send(bytes.subarray(0, at));
          await sleep(3);
          wire.send(bytes.subarray(at));
          side.note(await wire.next());
        } else await side.post(body);
        side.note(get ? await get : '');
        // What came behind the answer to a GET that waited.
        if (!get) await side.get({ headers, ms: 400 });
        else await side.post('42["echo","more"]').then(() => side.get({ headers, ms: 400 }));
      }
    }, { base: pick(['/socket.io/', '/plain/', '/ck']) });
  }
  // Requests with a query and headers of any kind.
  for (let i = 0; i < 300; i++) {
    const query = many(6, () => `${pick(['EIO', 'transport', 'sid', 'j', 'b64', 't', 'transport', 'EIO', ''])}${pick(['=', '=', '=', '', '=='])}${pick(['4', '4', '3', 'polling', 'polling', 'websocket', '', '%34', 'poll+ing', '%zz', '#'])}`).join(pick(['&', '&', '&&', ';']));
    const method = pick(['GET', 'GET', 'GET', 'POST', 'OPTIONS', 'DELETE']);
    const headers = Object.fromEntries(many(4, () => pick([['Origin', pick(['http://a', 'http://b', '', 'null', 'é'])], ['Access-Control-Request-Headers', pick(['a', 'a,b', ''])], ['Content-Type', 'text/plain'], ['User-Agent', pick(['Trident/', 'x'])]])));
    const upgrades = random() < 0.4;
    const base = pick(['/socket.io/', '/plain/', '/ws/', '/ck', '/raw/']);
    add(`generated request ${i}: ${method} ${base}?${query}`, async (side) => {
      if (!upgrades) { await side.http(method, `${base}?${query}`, { headers }); return; }
      const wire = side.wire();
      const head = side.upgradeHead(`${base}?${query}`, headers).toString('latin1').replace('GET', method);
      wire.send(Buffer.from(head, 'latin1'));
      side.note(await wire.until((item) => /^frame 88|^text 0/.test(item), 1500));
    });
  }
  // `Accept-Encoding`, as negotiator reads it.
  for (let i = 0; i < 150; i++) {
    const accept = many(4, () => `${pick(['', ' '])}${pick(['gzip', 'deflate', 'br', '*', 'identity', 'GZIP', 'x', 'g zip', ''])}${pick(['', '', ';q=0.5', '; q=0.1', ';q=0', ';q=1.0', ';q=', ';q=x', ';a=1;q=.3', ';q=0.5;q=0.9', ' ;q=0.5e0'])}`).join(',');
    add(`generated Accept-Encoding ${accept}`, async (side) => {
      await side.http('GET', '/socket.io/socket.io.msgpack.min.js', { headers: { 'Accept-Encoding': accept } });
      await side.poll();
      await side.post('42["big",600]');
      await side.get({ headers: { 'Accept-Encoding': accept } });
    });
  }

  // ---- the real client -----------------------------------------------------------------------
  const { io } = createRequire(root.resolve('@nestjs/common'))('socket.io-client');
  for (const transports of [['polling', 'websocket'], ['websocket'], ['polling']]) {
    for (const base of ['/socket.io', '/plain']) {
      add(`socket.io-client ${transports} ${base}`, async (side) => {
        const url = `http://127.0.0.1:${side.side.ports.shared}`;
        const options = { path: base, transports, query: { id: side.id }, forceNew: true, reconnection: false, auth: { hello: 'client' }, multiplex: false };
        const socket = io(url, options);
        const seen = [];
        const once = (event, of = socket) => new Promise((resolve) => { of.once(event, (...args) => resolve(args)); });
        socket.onAny((event, ...args) => { seen.push([event, ...args.filter((arg) => typeof arg !== 'function')]); });
        socket.on('question', (what, answer) => answer(what, Buffer.from('answer')));
        await once('connect');
        if (transports.length > 1 && socket.io.engine.transport.name !== 'websocket') await new Promise((resolve) => { socket.io.engine.once('upgrade', resolve); });
        side.note(socket.io.engine.transport.name, await socket.timeout(3000).emitWithAck('ack', 1, { a: 'é' }));
        for (const args of [['echo', 1, null, { a: [] }], ['echo', Buffer.from([1, 2, 3])], ['bytes'], ['big', 5000], ['burst', 20], ['ask', 'q'], ['send back', { b: Buffer.from('b') }], ['soon', 's']]) socket.emit(...args);
        side.note(await socket.timeout(3000).emitWithAck('ack', Buffer.from('end')));
        // The answer to `ask` is there before the other connection is: only the order within
        // one is the server's.
        await socket.timeout(3000).emitWithAck('ack', 'settled');
        const chat = io(`${url}/chat`, { ...options, transports: ['websocket'] });
        await once('connect', chat);
        side.note(await chat.timeout(3000).emitWithAck('ack', 'chat'));
        const refused = io(`${url}/none`, options);
        side.note((await once('connect_error', refused)).map((error) => error.message));
        refused.disconnect();
        const gone = once('disconnect', chat);
        chat.emit('kick');
        side.note((await gone)[0]);
        await sleep(50);
        side.note(JSON.stringify(seen).length, seen.map((args) => JSON.stringify(args)).map((text) => (text.length > 500 ? text.length : text)));
        socket.disconnect();
      }, { base: `${base}/` });
    }
  }

  // ---- the end -------------------------------------------------------------------------------
  add('close: every kind of client', async (side) => {
    const socket = await side.ws();
    const silent = await side.ws({ connect: null });
    const chat = await side.ws();
    chat.send(message('40/chat,'));
    side.note(await chat.next());
    await side.poll({ query: '&p' });
    const waits = side.get({ quiet: true });
    await side.arrived();
    await side.say(socket, `42["join","${side.id}"]`);
    await side.side.close();
    for (const wire of [socket, silent, chat]) side.note(await wire.until((item) => /^frame 88/.test(item), 1000));
    side.note(await waits);
    // Its connections go on until their clients answer; no other gets in.
    socket.send(message('42["echo"]'));
    side.note(await socket.next(100));
    socket.send(frame(8));
    side.note(await socket.next(1000));
  }, { alone: true });
  void [ours, theirs];
};
