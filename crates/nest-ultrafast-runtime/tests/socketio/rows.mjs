// The written cases of the oracle: each behaviour of engine.io and socket.io by name.

export default ({ SEP, add, frame, message, sleep }) => {
  const gzip = { 'Accept-Encoding': 'gzip, deflate' };
  const end = (item) => /^frame 88/.test(item);

  // ---- requests and their refusals ---------------------------------------------------------
  const plain = (name, method, url, options) => add(name, async (side) => { await side.http(method, url.replace('ID', side.id), options); });
  for (const base of ['/socket.io/', '/plain/', '/fast/', '/ws/', '/ck', '/raw/']) {
    for (const [name, method, query, options] of [
      ['handshake', 'GET', '?EIO=4&transport=polling'],
      ['handshake, Origin', 'GET', '?EIO=4&transport=polling', { headers: { Origin: 'http://b', 'User-Agent': 'x Trident/7' } }],
      ['handshake, MSIE', 'GET', '?EIO=4&transport=polling', { headers: { Origin: 'http://c', 'User-Agent': 'a;MSIE' } }],
      ['handshake, b64 and more', 'GET', '?EIO=4&transport=polling&b64=1&t=x&EIO=4&a=%F0%9F%98%80'],
      ['no query', 'GET', ''],
      ['no transport', 'GET', '?EIO=4'],
      ['transport twice', 'GET', '?EIO=4&transport=x&transport=polling'],
      ['transport as a name of Object', 'GET', '?EIO=4&transport=constructor'],
      ['webtransport', 'GET', '?EIO=4&transport=webtransport'],
      ['EIO=3', 'GET', '?EIO=3&transport=polling'],
      ['no EIO', 'GET', '?transport=polling'],
      ['EIO twice', 'GET', '?EIO=3&EIO=4&transport=polling'],
      ['unknown sid', 'GET', '?EIO=4&transport=polling&sid=nope'],
      ['sid of Object', 'GET', '?EIO=4&transport=polling&sid=__proto__'],
      ['empty sid', 'GET', '?EIO=4&transport=polling&sid='],
      ['POST without sid', 'POST', '?EIO=4&transport=polling', { body: '40' }],
      ['HEAD', 'HEAD', '?EIO=4&transport=polling'],
      ['PUT', 'PUT', '?EIO=4&transport=polling', { body: 'x' }],
      ['websocket without an upgrade', 'GET', '?EIO=4&transport=websocket'],
      ['OPTIONS', 'OPTIONS', '?EIO=4&transport=polling', { headers: { Origin: 'http://a', 'Access-Control-Request-Method': 'POST', 'Access-Control-Request-Headers': 'x-a, x-b' } }],
      ['jsonp', 'GET', '?EIO=4&transport=polling&j=1a2'],
      ['HTTP/1.0', 'GET', '?EIO=4&transport=polling', { version: '1.0' }],
      ['HTTP/1.0, refused', 'GET', '?EIO=4', { version: '1.0' }],
      ['Connection: close', 'GET', '?EIO=4&transport=polling', { headers: { Connection: 'close' } }],
      ['a body with a GET', 'GET', '?EIO=4&transport=polling', { body: 'abc' }],
    ]) plain(`${base}: ${name}`, method, base + query, options);
  }
  for (const [name, url] of [
    ['without the slash', '/socket.io'], ['longer', '/socket.iox'], ['another', '/x'], ['two slashes', '//socket.io/'],
    ['below', '/socket.io/a/b?EIO=4&transport=polling'], ['encoded', '/socket%2eio/?EIO=4&transport=polling'], ['dots', '/a/../socket.io/?EIO=4&transport=polling'],
    ['no slash needed', '/ckx?EIO=4&transport=polling'], ['fragment', '/socket.io/?EIO=4&transport=polling#x'],
  ]) plain(`path: ${name}`, 'GET', url);
  // (Express's text for such a target is not this module's.)
  add('path: absolute', async (side) => { side.note((await side.http('GET', 'http://h/socket.io/?EIO=4&transport=polling', { quiet: true })).split('\n')[0]); });
  add('own port: another path', async (side) => { await side.http('GET', '/x'); await side.http('POST', '/x', { body: 'abc' }); }, { port: 'own' });
  add('own port: a session', async (side) => {
    const wire = await side.ws();
    await side.say(wire, '42["echo",1]');
  }, { port: 'own' });

  add('own port: polling only, a request for an upgrade is one like any', async (side) => {
    for (const url of [side.url(), side.url('', 'websocket'), '/x']) {
      const wire = side.wire();
      wire.send(side.upgradeHead(url));
      side.note(await wire.next());
    }
  }, { port: 'silent' });

  // ---- the browser's client ----------------------------------------------------------------
  const files = ['socket.io.js', 'socket.io.min.js', 'socket.io.esm.min.js', 'socket.io.msgpack.min.js'].flatMap((file) => [file, `${file}.map`]);
  for (const file of files) for (const headers of [{}, gzip]) plain(`bundle ${file} ${JSON.stringify(headers)}`, 'GET', `/socket.io/${file}`, { headers });
  for (const accept of ['br', 'deflate', 'gzip;q=0.5, br;q=0.1', 'deflate, gzip', '*', 'gzip;q=0', 'identity, gzip;q=0.5', '*;q=0.1, deflate;q=0.2', 'x', '']) {
    plain(`bundle, Accept-Encoding: ${accept}`, 'GET', '/socket.io/socket.io.min.js?v=1', { headers: { 'Accept-Encoding': accept } });
  }
  for (const etag of ['"4.8.4"', 'W/"4.8.4"', '4.8.4', '"4.8.4", "x"', '*']) plain(`bundle, If-None-Match: ${etag}`, 'GET', '/socket.io/socket.io.js', { headers: { 'If-None-Match': etag } });
  for (const [name, method, url] of [
    ['HEAD', 'HEAD', '/socket.io/socket.io.js'], ['POST', 'POST', '/socket.io/socket.io.js'], ['OPTIONS', 'OPTIONS', '/socket.io/socket.io.js'],
    ['another name', 'GET', '/socket.io/socket.io.x.js'], ['any character for the slash', 'GET', '/socket.io-socket.io.js'], ['off', 'GET', '/plain/socket.io.js'],
    ['below another path', 'GET', '/fast/socket.io.js'], ['with CORS', 'GET', '/ck/socket.io.js.map'],
  ]) plain(`bundle: ${name}`, method, url, { headers: { Origin: 'http://a' } });

  // ---- polling -----------------------------------------------------------------------------
  add('polling: events, acks and what waits', async (side) => {
    await side.poll();
    await side.post(['42["echo",1,{"a":[null,true]}]', '421["ack","é",2]', '42["soon"]', '42["sooner"]'].join(SEP));
    await side.get();
    const waits = side.get({ quiet: true });
    await side.arrived();
    await side.post('42["burst",3]');
    side.note(await waits);
    await side.get({ ms: 60, quiet: true });
  });
  for (const base of ['/socket.io/', '/ck', '/raw/', '/plain/']) {
    for (const headers of [{}, gzip, { 'Accept-Encoding': 'deflate' }, { 'Accept-Encoding': 'br' }]) {
      add(`polling ${base}: compression ${JSON.stringify(headers)}`, async (side) => {
        await side.poll();
        // (1024 and 200 bytes, the thresholds, are 506 and 94 times two and the packet around.)
        for (const body of ['42["big",50]', '42["big",93]', '42["big",94]', '42["big",505]', '42["big",506]', '42["big",20000]', '42["small",3000]', `42["small",3000]${SEP}42["big",1]`]) {
          await side.post(body);
          await side.get({ headers });
        }
      }, { base });
    }
  }
  add('polling: a cookie once', async (side) => { await side.poll(); await side.post('42["echo"]'); await side.get(); }, { base: '/ck' });
  add('polling: two GETs at once', async (side) => {
    await side.poll();
    const first = side.get({ quiet: true });
    await side.arrived();
    await side.get();
    side.note(await first);
    await side.get();
  });
  add('polling: two POSTs at once', async (side) => {
    await side.poll();
    const wire = side.wire();
    wire.send(side.request('POST', side.url(side.query), { headers: { 'Content-Length': 10 } }));
    await side.arrived();
    await side.post('42["echo"]');
    side.note(await wire.next(500));
  });
  add('polling: a session closed while a POST comes', async (side) => {
    await side.poll();
    const wire = side.wire();
    wire.send(side.request('POST', side.url(side.query), { headers: { 'Content-Length': 10 } }));
    await side.arrived();
    const wait = side.wire();
    wait.send(side.request('GET', side.url(side.query)));
    await side.arrived();
    await side.get();
    side.note(await wire.until(() => false, 500), await wait.next(500));
  });
  for (const [name, body, headers] of [
    ['binary', Buffer.from('4x'), { 'Content-Type': 'application/octet-stream' }],
    ['close packet', '1'],
    ['close packet between others', `42["echo",1]${SEP}1${SEP}42["echo",2]`],
    ['no packet', ''],
    ['unknown packet', '9'],
    ['unknown packet behind a good one', `42["echo",1]${SEP}9${SEP}42["echo",2]`],
    ['a ping', '2'],
    ['a pong', '3'],
    ['noop, open, upgrade', ['6', '0', '5', '42["echo"]'].join(SEP)],
    ['not UTF-8', Buffer.from([0x34, 0x32, 0x5b, 0x22, 0x65, 0x63, 0x68, 0x6f, 0x22, 0x2c, 0x22, 0xff, 0xc3, 0x22, 0x5d])],
    ['a wrong packet of Socket.IO', '42{}'],
    ['a second connect', '40'],
    ['bytes', `451-["echo",{"_placeholder":true,"num":0}]${SEP}bAQL/`],
    ['bytes in other base64', `452-["echo",{"_placeholder":true,"num":1},{"_placeholder":true,"num":0}]${SEP}b_-8${SEP}b AQ L=xx`],
    ['bytes from nowhere', 'bAQID'],
  ]) {
    add(`polling: POST with ${name}`, async (side) => {
      await side.poll();
      const waits = side.get({ quiet: true, ms: 300 });
      await side.arrived();
      await side.post(body, { headers });
      side.note(await waits);
      await side.post('42["echo","after"]');
    });
  }
  add('polling: bytes to the client', async (side) => { await side.poll(); await side.post('42["bytes"]'); await side.get(); });
  add('polling: other methods with a sid', async (side) => {
    await side.poll();
    for (const method of ['PUT', 'DELETE', 'OPTIONS', 'HEAD']) await side.http(method, side.url(side.query));
    await side.post('42["echo"]');
    await side.get();
  }, { base: '/plain/' });
  add('polling: another protocol or transport with a sid', async (side) => {
    await side.poll();
    await side.http('GET', side.url(side.query).replace('EIO=4', 'EIO=3'));
    await side.http('GET', side.url(side.query, 'websocket'));
    await side.post('42["echo"]');
    await side.get();
  });
  add('polling: a client that leaves its GET', async (side) => {
    await side.poll();
    const wire = side.wire();
    wire.send(side.request('GET', side.url(side.query)));
    await side.arrived();
    wire.close();
    await side.arrived();
    await side.get();
  });
  add('polling: a client that leaves its POST', async (side) => {
    await side.poll();
    const wire = side.wire();
    wire.send(side.request('POST', side.url(side.query), { headers: { 'Content-Length': 10 } }));
    await side.arrived();
    wire.close();
    await side.arrived();
    await side.get();
  });
  for (const [name, options] of [
    ['too long', { body: 'x'.repeat(1001) }],
    ['as long as may be', { body: `42["echo","${'x'.repeat(989)}"]` }],
    ['too long, in chunks', { headers: { 'Transfer-Encoding': 'chunked', 'Content-Length': null }, body: `400\r\n${'x'.repeat(1024)}\r\n0\r\n\r\n` }],
    ['announced too long', { headers: { 'Content-Length': 5000 }, body: 'x'.repeat(1500) }],
    ['too slow', { headers: { 'Content-Length': 5000 }, body: 'x' }],
  ]) {
    add(`polling: a POST ${name}`, async (side) => {
      await side.poll();
      const wire = side.wire();
      const { body, headers } = options;
      wire.send(side.request('POST', side.url(side.query), { headers: { 'Content-Length': body.length, ...headers }, body }));
      side.note(await wire.next(1000));
      if (!name.startsWith('as long')) side.note(await wire.next(1000));
    }, { base: '/fast/' });
  }
  add('polling: kicked while a GET waits', async (side) => {
    await side.poll();
    const waits = side.get({ quiet: true });
    await side.arrived();
    await side.post('42["kick"]');
    side.note(await waits);
    await side.get({ ms: 100 });
    await side.post('42["echo"]');
  });
  add('polling: kicked for good while a GET waits', async (side) => {
    await side.poll();
    const waits = side.get({ quiet: true });
    await side.arrived();
    await side.post('42["kick all"]');
    side.note(await waits);
    await side.get();
    await side.get();
  });
  add('polling: kicked for good, then a GET', async (side) => {
    await side.poll();
    await side.post('42["kick all"]');
    await side.get();
    await side.get();
  });
  add('polling: volatile', async (side) => {
    await side.poll();
    await side.post('42["volatile"]');
    const waits = side.get({ quiet: true });
    await side.arrived();
    await side.post('42["volatile"]');
    side.note(await waits);
    await side.post('42["echo"]');
    await side.get();
  });
  add('polling: several requests on one connection', async (side) => {
    await side.poll();
    const wire = side.wire();
    for (const body of ['42["echo",1]', '42["echo",2]']) await side.post(body, { wire });
    await side.get({ wire });
    wire.send(Buffer.concat([side.request('POST', side.url(side.query), { body: '42["echo",3]' }), side.request('GET', side.url(side.query)), side.request('GET', '/socket.io/')]));
    side.note(await wire.next(), await wire.next(), await wire.next());
  });
  add('polling: Expect', async (side) => {
    await side.poll();
    const wire = side.wire();
    wire.send(side.request('POST', side.url(side.query), { headers: { 'Content-Length': 2, Expect: '100-continue' } }));
    side.note(await wire.next());
    wire.send('41');
    side.note(await wire.next());
  });
  add('jsonp', async (side) => {
    await side.poll({ query: '&j=7' });
    await side.post(`d=${encodeURIComponent('42["echo","a\\nb","c\\\\nd\u2028"]')}`);
    await side.get();
    await side.post(`d=${encodeURIComponent('42["echo",1]\\\\n')}`);
    await side.post('e=1');
    await side.post('d=42%5B%22echo%22%5D&d=1');
    await side.post(`d=42%5B%22echo%22%2C%22+%22%5D`);
    await side.get();
  });

  // ---- WebSocket ---------------------------------------------------------------------------
  for (const base of ['/socket.io/', '/plain/', '/ws/', '/ck', '/fast/']) {
    add(`websocket ${base}: connect`, async (side) => {
      const wire = await side.ws({ headers: { Origin: 'http://a', 'Sec-WebSocket-Protocol': 'x, y', 'Sec-WebSocket-Extensions': 'permessage-deflate' } });
      await side.say(wire, '42["echo",1]', '42["handshake"]');
      wire.send(frame(8, Buffer.from([3, 232])));
      side.note(await wire.until(() => false));
    }, { base });
  }
  for (const [name, query, headers, transport] of [
    ['unknown transport', '', {}, 'x'], ['unknown sid', '&sid=nope', {}, 'websocket'], ['EIO=3', '&EIO=3', {}, 'websocket'], ['polling', '', {}, 'polling'],
    ['no key', '', { 'Sec-WebSocket-Key': null }, 'websocket'], ['version 7', '', { 'Sec-WebSocket-Version': '7' }, 'websocket'], ['another protocol', '', { Upgrade: 'h2c' }, 'websocket'],
    ['a wrong subprotocol', '', { 'Sec-WebSocket-Protocol': 'a b' }, 'websocket'],
  ]) {
    for (const base of ['/socket.io/', '/plain/', '/raw/']) {
      add(`websocket ${base}: ${name}`, async (side) => {
        const wire = side.wire();
        wire.send(side.upgradeHead(side.url(query, transport), headers));
        side.note(await wire.until(end, 2000));
      }, { base });
    }
  }
  add('websocket: POST', async (side) => {
    const wire = side.wire();
    wire.send(side.upgradeHead(side.url('', 'websocket')).toString().replace('GET', 'POST'));
    side.note(await wire.until(end, 2000));
  });
  for (const base of ['/socket.io/', '/plain/']) {
    add(`websocket ${base}: OPTIONS`, async (side) => {
      const wire = side.wire();
      wire.send(side.upgradeHead(side.url('', 'websocket')).toString().replace('GET', 'OPTIONS'));
      side.note(await wire.until(end, 2000));
    }, { base });
  }
  add('websocket: another path ends after a second', async (side) => {
    const wire = side.wire();
    const from = Date.now();
    wire.send(side.upgradeHead('/other'));
    side.note(await wire.next());
    const took = Date.now() - from;
    side.note(took > 900 && took < 2500);
  });
  // Without the `cors` middleware what comes in one packet with the request is lost.
  for (const base of ['/socket.io/', '/plain/']) {
    for (const [name, ...frames] of [
      ['connect', message('40')], ['ping', frame(9, 'x')], ['close', frame(8)], ['a wrong frame', Buffer.from([0x83, 0x80, 0, 0, 0, 0])], ['ping and connect', frame(9, 'x'), message('40')],
    ]) {
      add(`websocket ${base}: ${name} in the packet of the request`, async (side) => {
        const wire = side.wire();
        wire.send(Buffer.concat([side.upgradeHead(side.url('', 'websocket')), ...frames]));
        side.note(await wire.until(() => false, 150));
        wire.send(message('40'));
        side.note(await wire.until(() => false, 100));
      }, { base });
    }
  }
  for (const [name, ...messages] of [
    ['a message before connect', '42["echo"]'], ['a disconnect before connect', '41'], ['an ack before connect', '431[]'], ['a connect error', '44{"a":1}'],
    ['connect and an event in one packet', '40', '42["echo",1]'], ['two connects in one packet', '40', '40'], ['two namespaces in one packet', '40', '40/chat,'],
    ['connect to nothing', '40/none,'], ['connect to nothing, with auth', '40/none?a=1,{"b":1}'], ['connect with auth', '40{"hello":"x"}'], ['kicked at connect', '40{"kick":false,"hello":1}'],
    ['kicked for good at connect', '40{"kick":true,"hello":1}'], ['auth that is no object', '40[]'], ['auth that is null', '40null'], ['auth that is no JSON', '40{'], ['an ack id with connect', '4012{"hello":1}'],
    ['a namespace without a comma', '40/chat'], ['white space', '4 '], ['white space and a payload', '4 {"hello":2}'], ['an empty message', '4'], ['bytes', Buffer.from([1])],
  ]) {
    add(`websocket: ${name}`, async (side) => {
      const wire = await side.ws({ connect: null });
      wire.send(Buffer.concat(messages.map((data) => message(data))));
      side.note(await wire.until(end, 150));
    });
  }
  const answers = ['42["echo",5]', '421["echo",null]', '422["ack"]', '423["ack",0]', '424["ack",1,2]', '42["echo",{"a":1}]', '42["unknown"]', '427["unknown"]', '42[5]', '42[5.0]', '42["connect"]', '42["disconnect"]', '42["disconnecting"]', '42["newListener"]', '42["error",1]',
    '42[null]', '42[""]', '42[]', '42{}', '42"x"', '42', '4212', '42[', '4x', '49', '47', '3', '2', '2probe', '5', '1', '0', '6', '9', '', 'x', '41', '411', '41{}', '41x', '40', '40/chat,', '40/none,', '44', '44"x"', '43', '431', '431[]', '43[]', '431{}', '42/chat,["echo"]', '42/,["echo"]', '42/', '42/a',
    '4 2["echo"]', '42 1["ack"]', '42 ["ack"]', '421 2["ack"]', '4212345678901234567890["ack"]', '42007["ack"]', '42-1["ack"]', '421.5["ack"]', '42\u00a01["ack"]', '42１["ack"]',
    '45', '450-["echo"]', '45-["echo"]', '451["echo"]', '451-', '4511-["echo"]', '4510-["echo"]', '451e0-["echo"]', '451.0-["echo"]', '450x1-["echo"]', '45 1 -["echo"]', '451-/chat,["echo"]', '451-1["echo"]', '451-{}', '461-1[]', '46-1[]',
    '42["volatile"]', '42["bytes"]', '42["reserved"]', '42["data"]', '42["rooms"]', '42["soon",1]', '42["sooner",1]', '42["kick"]', '42["kick all"]', '42["burst",5]', '42["handshake"]', '42["volatile all"]', '42["small",10]',
    '42["echo","\\ud800"]', '42["echo","\u2028<é😀"]', '42["echo",1e400,-0,1e21,0.1]', '42["echo",{"__proto__":1,"2":1,"1":2,"a":1,"a":3}]', `42["echo"${',1'.repeat(98)}]`, `42["echo"${',1'.repeat(99)}]`, `42["echo"${',1'.repeat(100)}]`, `421["ack"${',1'.repeat(100)}]`, `42["echo",${'['.repeat(150)}${']'.repeat(150)}]`];
  for (const packet of answers) {
    add(`websocket packet ${packet.slice(0, 60)}`, async (side) => {
      const wire = await side.ws();
      await side.say(wire, packet);
      await side.say(wire, '42["echo","after"]');
    });
  }
  const placeholder = (num) => `{"_placeholder":true,"num":${num}}`;
  for (const [name, ...messages] of [
    ['one', `451-["echo",${placeholder(0)}]`, Buffer.from([1, 2, 3])], ['two, deep and swapped', `452-["echo",{"a":[${placeholder(1)}],"b":${placeholder(0)}}]`, Buffer.from('a'), Buffer.alloc(0)],
    ['one used twice', `451-["echo",${placeholder(0)},${placeholder(0)}]`, Buffer.from('a')], ['one of two used', `452-["echo",${placeholder(0)}]`, Buffer.from('a'), Buffer.from('b')],
    ['a number too high', `451-["echo",${placeholder(1)}]`, Buffer.from('a')], ['a number below 0', `451-["echo",${placeholder(-1)}]`, Buffer.from('a')], ['half a number', `451-["echo",${placeholder(0.5)},1]`, Buffer.from('a')],
    ['no number', `451-["echo",{"_placeholder":true}]`, Buffer.from('a')], ['a placeholder that is not true', `451-["echo",{"_placeholder":1,"num":0}]`, Buffer.from('a')],
    ['text instead of bytes', `451-["echo",${placeholder(0)}]`, '42["echo"]'], ['too many', `451-["echo",${placeholder(0)}]`, Buffer.from('a'), Buffer.from('b')],
    ['an ack with bytes', `451-7["ack",${placeholder(0)}]`, Buffer.from('xyz')], ['a deep one', `451-["echo",${'['.repeat(100)}${placeholder(0)}${']'.repeat(100)}]`, Buffer.from('a')],
    ['one at the limit of depth', `451-["echo",${'['.repeat(98)}${placeholder(0)}${']'.repeat(98)}]`, Buffer.from('a')], ['the name itself', `451-[${placeholder(0)}]`, Buffer.from('echo')], ['no attachment used', '451-["echo",1]', Buffer.from('a')],
    ['base64 in a text', `451-["echo",${placeholder(0)}]`, 'nope', Buffer.from('a')],
  ]) {
    add(`websocket attachments: ${name}`, async (side) => {
      const wire = await side.ws();
      await side.say(wire, ...messages.map((data) => (data === 'nope' ? 'bAQID' : data)));
      await side.say(wire, '42["send back",1]');
    });
  }
  add('websocket: b64', async (side) => { const wire = await side.ws({ query: '&b64=1' }); await side.say(wire, '42["bytes"]'); });
  add('websocket: bytes back', async (side) => { const wire = await side.ws(); await side.say(wire, `451-["send back",${placeholder(0)}]`, Buffer.from('q')); });
  add('websocket: close frame, FIN and reset', async (side) => {
    for (const how of [(wire) => wire.send(frame(8, Buffer.from([3, 232, 97]))), (wire) => wire.socket.end(), (wire) => wire.socket.resetAndDestroy(), (wire) => wire.send(Buffer.from([0xc1, 0x80, 0, 0, 0, 0])), (wire) => wire.send(message('4'.repeat(1001)))]) {
      const wire = await side.ws();
      how(wire);
      side.note(await wire.until(() => false, 300));
      await side.allLeft();
    }
  }, { base: '/fast/' });
  add('websocket: a client that is gone while much waits for it', async (side) => {
    const wire = await side.ws();
    wire.socket.pause();
    wire.send(message('42["big",6000000]'));
    wire.send(message('42["big",6000000]'));
    await sleep(300);
    wire.socket.resetAndDestroy();
  });
  add('websocket: a big message', async (side) => {
    const wire = await side.ws();
    wire.send(message('42["big",3000000]'));
    wire.send(message('42["burst",3]'));
    const got = await wire.until((item) => item === 'text 42["n",2]', 8000);
    side.note(got.map((item) => (item.length > 100 ? item.length : item)));
  });

  // ---- events within a turn ----------------------------------------------------------------
  add('turn: all events of a packet, then their promises', async (side) => {
    const wire = await side.ws();
    await side.say(wire, '42["soon",1]', '42["echo",2]', '42["sooner",3]', '421["ack",4]', '42["soon",5]', '42["echo",6]');
  });
  add('turn: volatile behind another packet', async (side) => {
    const wire = await side.ws();
    await side.say(wire, '42["echo",1]', '42["volatile"]', '42["echo",2]');
    await side.say(wire, '42["volatile"]');
    await side.say(wire, '42["volatile"]', '42["volatile"]');
  });
  add('turn: kicked in front of other events', async (side) => {
    const wire = await side.ws();
    wire.send(Buffer.concat(['42["soon",1]', '42["kick"]', '42["echo",2]', '421["ack"]'].map((data) => message(data))));
    side.note(await wire.until(end, 200));
    wire.send(message('40'));
    side.note(await wire.until(end, 200));
  });
  add('turn: kicked for good in front of other events', async (side) => {
    const wire = await side.ws();
    wire.send(Buffer.concat(['42["soon",1]', '42["echo",0]', '42["kick all"]', '42["echo",2]'].map((data) => message(data))));
    side.note(await wire.until(end, 200));
  });
  add('turn: disconnect of the client between events', async (side) => {
    const wire = await side.ws();
    wire.send(Buffer.concat(['42["echo",1]', '41', '42["echo",2]', '40'].map((data) => message(data))));
    side.note(await wire.until(end, 200));
  });
  add('turn: an error behind good packets', async (side) => {
    const wire = await side.ws();
    wire.send(Buffer.concat(['42["echo",1]', '421["ack",1]', '4x', '42["echo",2]'].map((data) => message(data))));
    side.note(await wire.until(end, 200));
  });

  // ---- acknowledgements --------------------------------------------------------------------
  add('acks: answered, twice, unknown and late', async (side) => {
    const wire = await side.ws();
    const ask = async (event) => { wire.send(message(event)); const item = await wire.next(); side.note(item.replace(/^text 42\d+/, 'text 42N')); return /^text 42(\d+)/.exec(item)[1]; };
    let id = await ask('42["ask","a"]');
    await side.say(wire, `43${id}["x",{"y":1}]`, `43${id}["again"]`, '43999["nobody"]');
    id = await ask('42["ask","b"]');
    await side.say(wire, `43${id}[]`);
    id = await ask('42["ask","c"]');
    wire.send(Buffer.concat([message(`461-${id}[${placeholder(0)}]`), message(Buffer.from('zz'))]));
    await side.say(wire, '42["echo"]');
    id = await ask('42["ask in time","d"]');
    await side.say(wire, `43${id}["quick"]`);
    id = await ask('42["ask in time","e"]');
    await sleep(120);
    await side.say(wire, `43${id}["late"]`);
  }, { base: '/plain/', alone: true });
  add('acks: of a room', async (side) => {
    const [a, b] = [await side.ws(), await side.ws()];
    await side.say(a, `42["join","${side.id}"]`);
    await side.say(b, `42["join","${side.id}"]`);
    for (const late of [false, true]) {
      a.send(message(`42["ask all","${side.id}",${late ? 80 : 2000}]`));
      const ids = [];
      for (const wire of [a, b]) { const item = await wire.next(); ids.push(/^text 42(\d+)/.exec(item)[1]); side.note(item.replace(/^text 42\d+/, 'text 42N')); }
      a.send(message(`43${ids[0]}["a",1]`));
      await sleep(20);
      if (!late) b.send(message(`43${ids[1]}["b"]`));
      side.note(await a.next());
    }
    await side.say(a, '42["ask all","nobody",2000]');
    side.note(await a.next(300));
  }, { base: '/plain/', alone: true });

  // ---- namespaces, rooms, broadcasts -------------------------------------------------------
  add('rooms', async (side) => {
    const wires = [];
    for (let i = 0; i < 4; i++) wires.push(await side.ws());
    const [a, b, c, d] = wires;
    const room = side.id;
    const all = async () => { for (const wire of wires) await side.say(wire); };
    await side.say(a, `42["join","${room}"]`, `42["join",["${room}","${room}x",7]]`);
    await side.say(b, `42["join","${room}"]`, '42["join",7]', '42["join","7"]');
    await side.say(c, `42["join",["${room}x"]]`);
    await side.say(a, `42["to","${room}",1]`, `42["in","${room}",2]`, `42["in",["${room}","${room}x"],3]`, `42["except","${room}","${room}x",4]`, '42["to",7,5]', '42["in","7",6]', '42["in","none",7]');
    await all();
    await side.say(a, `42["move","${room}","${room}y"]`);
    await side.say(d, `42["in","${room}",8]`, `42["in","${room}y",9]`);
    await all();
    await side.say(b, `42["leave","${room}y"]`, `42["to","${room}y",10]`, '42["leave","none"]');
    await all();
    await side.say(a, '42["rooms"]');
    d.send(message(`42["throw out","${room}y",false]`));
    d.send(message(`42["throw out","${room}x",true]`));
    side.note(await a.until(end, 150), await c.until(end, 150));
    await side.say(d, '42["rooms"]');
  });
  add('broadcasts to everybody', async (side) => {
    const [a, b, chat] = [await side.ws(), await side.ws(), await side.ws({ connect: '40/chat,' })];
    await side.poll({ query: '&p' });
    await side.say(a, '42["all",1,"x"]', '42["others",2]', '42["volatile all"]');
    await side.say(b, '42["all",3]');
    await side.say(a);
    await side.get();
    chat.send(Buffer.concat(['42/chat,["all",4]', '42/chat,["others",5]', '42/chat,1["ack",6]', '42/chat,["rooms"]'].map((data) => message(data))));
    side.note(await chat.until((item) => item.includes('rooms')));
    chat.send(message('41/chat,'));
    await side.arrived();
    chat.send(message('42/chat,["echo"]'));
    side.note(await chat.until(end, 200));
  }, { base: '/ws', alone: true });
  add('namespaces of one client', async (side) => {
    const wire = await side.ws();
    wire.send(message('40/chat,{"hello":"chat"}'));
    side.note(await wire.next(), await wire.next());
    await side.say(wire, '42/chat,["echo",1]', '42/chat,2["ack"]', '42["data"]', '42/chat,["data"]', '42["data"]', '451-/chat,["echo",{"_placeholder":true,"num":0}]', Buffer.from('b'), '41/chat,', '42["echo",2]');
    await side.say(wire, '40/chat,');
    await side.say(wire, '42/chat,["kick all"]');
  });
  add('namespaces: kicked out of one', async (side) => {
    const wire = await side.ws();
    wire.send(message('40/chat,'));
    side.note(await wire.next());
    await side.say(wire, '42/chat,["kick"]', '42["echo"]');
    await side.say(wire, '40/chat,');
  });

  // ---- time --------------------------------------------------------------------------------
  const pongs = async (side, wire, count) => { for (let i = 0; i < count; i++) { side.note(await wire.until((item) => item === 'text 2')); wire.send(message('3')); } };
  add('heartbeat: a ping without its pong', async (side) => { const wire = await side.ws(); side.note(await wire.until(() => false, 1000)); }, { base: '/fast/' });
  add('heartbeat: pongs', async (side) => { const wire = await side.ws(); await pongs(side, wire, 3); side.note(await wire.until(() => false, 1000)); }, { base: '/fast/' });
  add('heartbeat: another packet puts the end off once', async (side) => {
    const wire = await side.ws();
    side.note(await wire.until((item) => item === 'text 2'));
    const from = Date.now();
    for (let i = 0; i < 3; i++) { await sleep(90); wire.send(message('42["echo"]')); }
    side.note(await wire.until(end, 1000));
    side.note(Date.now() - from < 330);
  }, { base: '/fast/', alone: true });
  add('heartbeat: polling', async (side) => {
    await side.poll();
    await side.get();
    await side.post('3');
    await side.get();
    await side.get({ ms: 1000 });
    await side.get();
  }, { base: '/fast/' });
  add('connect timeout', async (side) => { 
    const wire = await side.ws({ connect: null });
    // Its heartbeat is fine.
    for (let item = 'text 2'; item === 'text 2';) {
      item = await wire.next(600);
      if (item === 'text 2') wire.send(message('3'));
      else side.note(item);
    }
  }, { base: '/fast/' });
  add('connect timeout with an unknown namespace', async (side) => { const wire = await side.ws({ connect: null }); wire.send(message('40/none,')); side.note(await wire.until(end, 1000)); }, { base: '/fast/' });

  // ---- the upgrade -------------------------------------------------------------------------
  const upgrade = async (side, headers) => {
    const wire = side.wire();
    wire.send(side.upgradeHead(side.url(side.query, 'websocket'), headers));
    side.note(await wire.next());
    return wire;
  };
  for (const base of ['/socket.io/', '/plain/']) {
    add(`upgrade ${base}`, async (side) => {
      await side.poll();
      const waits = side.get({ quiet: true });
      await side.arrived();
      const wire = await upgrade(side);
      wire.send(message('2probe'));
      side.note(await wire.next(), await waits);
      await side.post('42["echo","still polling"]');
      wire.send(message('5'));
      side.note(await wire.next());
      await side.say(wire, '42["echo",1]', '42["bytes"]');
      await side.get();
      await side.post('42["echo"]');
      const again = await upgrade(side);
      side.note(await again.until(end, 200));
      await side.say(wire, '42["kick all"]');
    }, { base });
  }
  add('upgrade: the probe in the packet of the request', async (side) => {
    await side.poll();
    const wire = side.wire();
    wire.send(Buffer.concat([side.upgradeHead(side.url(side.query, 'websocket')), message('2probe')]));
    side.note(await wire.next(), await wire.next());
    wire.send(message('5'));
    await side.say(wire, '42["echo"]');
  }, { base: '/plain/' });
  for (const [name, ...packets] of [
    ['another ping', '2x'], ['a message', '42["echo"]'], ['no probe, upgrade at once', '5'], ['two probes', '2probe', '2probe'], ['nonsense', 'x'],
  ]) {
    add(`upgrade: ${name}`, async (side) => {
      await side.poll();
      const wire = await upgrade(side);
      wire.send(Buffer.concat(packets.map((data) => message(data))));
      side.note(await wire.until(end, 150));
      await side.post('42["echo","after"]');
      await side.get({ ms: 200 });
    });
  }
  add('upgrade: with a GET that waits when it is done', async (side) => {
    await side.poll();
    const wire = await upgrade(side);
    const waits = side.get({ quiet: true });
    await side.arrived();
    wire.send(message('5'));
    side.note(await waits);
    await side.say(wire, '42["echo"]');
  });
  add('upgrade: what waited goes over the WebSocket', async (side) => {
    await side.poll();
    const wire = await upgrade(side);
    await side.post('42["burst",3]');
    wire.send(message('5'));
    side.note(await wire.next(), await wire.next(), await wire.next());
    await side.say(wire);
  });
  add('upgrade: two at once', async (side) => {
    await side.poll();
    const [first, second] = [await upgrade(side), await upgrade(side)];
    side.note(await second.until(end, 200));
    first.send(message('5'));
    await side.say(first, '42["echo"]');
  });
  add('upgrade: not in time', async (side) => {
    await side.poll();
    const wire = await upgrade(side);
    const waits = side.get({ quiet: true });
    side.note(await wire.until(end, 1000));
    side.note(await waits);
    await side.post('3');
    await side.post('42["echo"]');
    await side.get();
  }, { base: '/fast/' });
  add('upgrade: the WebSocket leaves', async (side) => {
    await side.poll();
    const wire = await upgrade(side);
    wire.send(message('2probe'));
    side.note(await wire.next());
    wire.close();
    await side.arrived();
    await side.post('42["echo"]');
    await side.get();
  });
  add('upgrade: the session ends', async (side) => {
    await side.poll();
    const wire = await upgrade(side);
    await side.post('1');
    side.note(await wire.until(end, 300));
  });
  add('upgrade: kicked for good while a transport is tried', async (side) => {
    await side.poll();
    const wire = await upgrade(side);
    wire.send(message('2probe'));
    side.note(await wire.next());
    await side.post('42["kick all"]');
    wire.send(message('5'));
    side.note(await wire.until(end, 300));
  });
  add('upgrade: of a session that is a WebSocket already', async (side) => {
    const first = side.wire();
    first.send(side.upgradeHead(side.url('', 'websocket')));
    side.note(await first.next());
    const open = await first.next();
    side.note(open);
    side.query = `&sid=${/"sid":"([^"]*)"/.exec(open)[1]}`;
    first.send(message('40'));
    side.note(await first.next());
    const wire = await upgrade(side);
    wire.send(message('2probe'));
    side.note(await wire.next());
    wire.send(message('5'));
    await side.say(wire, '42["echo"]');
    side.note(await first.until(end, 300));
  });
  add('upgrade: with allowUpgrades off', async (side) => {
    await side.poll();
    const wire = await upgrade(side, { Origin: 'http://a' });
    wire.send(message('2probe'));
    side.note(await wire.next());
  }, { base: '/ck' });
};
