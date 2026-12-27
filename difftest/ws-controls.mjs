// The negative controls of ws.mjs: a proxy in front of real Nest that breaks one thing, the
// rows that must turn red for it and rows of the same kind that must stay green.
//
// A control may have
//   head(text)          the head of a `101` on its way to the client
//   frames(frames)      the frames of one read on their way to the client, as buffers
//   lateFirst           the first of them comes 20 ms late, behind those sent with it
//   messages(frames)    the frames of one read on their way to the server, as buffers
//   oneByOne            the server gets those in a read each
//   atEnd(state)        what the client gets before the server's FIN or RST; `state.closed`
//                       tells whether a close frame went by
//   end                 'RST': instead of FIN; 'never': the end of a gateway's client is kept back
//   log(lines)          what the server printed

import { isUtf8 } from 'node:buffer';
import net from 'node:net';
import { frame } from './ws-rows.mjs';
import { splitFrames } from './ws-wire.mjs';

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const plain = (opcode, payload, more) => frame(opcode, payload, { mask: false, ...more });
const swap = (list) => (list.length > 1 ? [list[1], list[0], ...list.slice(2)] : list);

export const CONTROLS = [
  {
    // Without the rows of clients that do not read (a proxy does) or that wait for minutes.
    name: 'a proxy that changes nothing, ws-pipeline',
    app: 'ws-pipeline',
    red: [],
    green: (row) => !row.steps.some((step) => step.stop || step.leave || step.end === 'RST'),
  },
  { name: 'a proxy that changes nothing, ws-paths', app: 'ws-paths', red: [], green: () => true },
  { name: 'a proxy that changes nothing, ws-shutdown', app: 'ws-shutdown', red: [], green: (row) => !row.steps.some((step) => step.stop) },
  { name: 'two frames swapped', app: 'ws-pipeline', red: ['"events"', '"send"'], green: ['"text"', '"refused" {"a":1}'], lateFirst: true },
  {
    name: 'close 1000 where ws closes with 1002',
    app: 'ws-pipeline',
    red: ['opcode 3', 'close 1005', 'no mask'],
    green: ['close 1000', 'close 3000', 'bad UTF-8', '1 MiB + 1 announced'],
    frames: (frames) => frames.map(({ opcode, payload, bytes }) => (opcode === 8 && payload.length >= 2 && payload.readUInt16BE(0) === 1002 ? plain(8, Buffer.from([0x03, 0xe8])) : bytes)),
  },
  { name: 'a Date in the 101', app: 'ws-pipeline', red: ['a handshake', '"text"'], green: ['no key', 'POST', 'a path of no gateway'], head: (text) => text.replace(/\r\n\r\n$/, '\r\nDate: Mon, 28 Dec 2026 00:00:00 GMT\r\n\r\n') },
  { name: 'header names of the 101 in lower case', app: 'ws-pipeline', red: ['a handshake'], green: ['no version'], head: (text) => text.replace(/(?<=\r\n)[A-Za-z-]+(?=: )/g, (name) => name.toLowerCase()) },
  {
    name: 'no check of UTF-8',
    app: 'ws-pipeline',
    red: ['bad UTF-8', 'a surrogate in UTF-8'],
    green: ['bad UTF-8 in a binary frame', 'opcode 3', '"text"'],
    messages: (frames) => frames.map(({ opcode, payload, bytes }) => (opcode === 1 && !isUtf8(payload) ? frame(1, '?') : bytes)),
  },
  {
    name: 'the messages of a packet handled one at a time',
    app: 'ws-pipeline',
    red: ['in one packet: slow 60, slow 10, text, events, later, refused', 'in one packet: text, refused', 'in one packet: a message, a close', '100 pings in one packet'],
    green: ['"text"', '60 pings in one packet', 'a message in two frames, a ping between them', 'in one packet: a close, a message'],
    oneByOne: true,
  },
  { name: 'a message in two frames', app: 'ws-pipeline', red: ['"text"'], green: ['"nothing"', 'pings and a pong'], frames: (frames) => frames.flatMap(({ opcode, payload, bytes }) => (opcode === 1 ? [plain(1, payload.subarray(0, 1), { fin: false }), plain(0, payload.subarray(1))] : [bytes])) },
  { name: 'RST instead of FIN', app: 'ws-pipeline', red: ['a path of no gateway', 'close 1000'], green: ['a handshake', '"text"'], end: 'RST' },
  { name: 'the connection stays open after the close', app: 'ws-pipeline', red: ['close, and the client leaves the connection open', 'opcode 3'], green: ['a handshake', '"close"'], end: 'never' },
  { name: 'a server that does not wait for a client that does not read', app: 'ws-pipeline', red: ['replies above 1 MiB unread: no message runs until they are read', 'replies above 1 MiB unread: what came in one packet runs'], green: ['replies below 1 MiB unread: messages go on'] },
  { name: 'a line of the log lost', app: 'ws-pipeline', red: ['"nothing"'], green: ['a path of no gateway'], log: (lines) => lines.filter((line) => line !== 'nothing ran') },
  { name: 'two lines of the log swapped', app: 'ws-pipeline', red: ['"all" {"role":"admin","name":" a "}'], green: ['"bare"', '"filtered" 1'], log: (lines) => (lines[0]?.startsWith('guard ') ? swap(lines) : lines) },
  { name: 'a close frame at shutdown', app: 'ws-shutdown', red: ['SIGTERM with clients in every phase'], green: ['SIGTERM without clients'], atEnd: ({ closed }) => (closed ? null : plain(8, Buffer.from([0x03, 0xe9]))) },
];

/** A proxy in front of `target` that does what `control` says; `{ port, close }`. */
export function proxy(target, control) {
  const sockets = new Set();
  const server = net.createServer({ allowHalfOpen: true, noDelay: true }, (client) => {
    const upstream = net.connect({ port: target, host: '127.0.0.1', allowHalfOpen: true, noDelay: true });
    for (const socket of [client, upstream]) {
      sockets.add(socket);
      socket.on('close', () => sockets.delete(socket));
    }
    connect(client, upstream, control);
  });
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => resolve({
      port: server.address().port,
      close: () => {
        server.close();
        for (const socket of sockets) socket.destroy();
      },
    }));
  });
}

function connect(client, upstream, control) {
  const state = { closed: false };
  let late = control.lateFirst;
  const toClient = reader(/^HTTP\/1\.1 101 /, (head) => (control.head ? control.head(head) : head), (frames) => {
    state.closed ||= frames.some(({ opcode }) => opcode === 8);
    return control.frames ? control.frames(frames) : frames.map(({ bytes }) => bytes);
  });
  const reads = control.head || control.frames || control.atEnd || control.end || control.lateFirst;
  upstream.on('data', (chunk) => {
    const framed = toClient.switched();
    for (const piece of reads ? toClient.read(chunk) : [chunk]) {
      if (late && framed) {
        late = false;
        setTimeout(() => client.write(piece), 20);
      } else {
        client.write(piece);
      }
    }
  });
  const ends = (reset) => {
    if (control.end === 'never' && toClient.switched()) return;
    const last = toClient.switched() && control.atEnd?.(state);
    if (last) client.write(last);
    if (reset || control.end === 'RST') client.resetAndDestroy();
    else client.end();
  };
  upstream.on('end', () => ends(false));
  upstream.on('error', () => ends(true));

  const toServer = reader(/\r\nupgrade: websocket\r\n/i, (head) => head, (frames) => (control.messages ? control.messages(frames) : frames.map(({ bytes }) => bytes)));
  // One after the other, also what a later read brings.
  let sent = Promise.resolve();
  client.on('data', (chunk) => {
    const pieces = control.oneByOne || control.messages ? toServer.read(chunk) : [chunk];
    if (!control.oneByOne) {
      for (const piece of pieces) upstream.write(piece);
      return;
    }
    for (const piece of pieces) {
      sent = sent.then(async () => {
        upstream.write(piece);
        await sleep(3);
      });
    }
  });
  client.on('end', () => { sent.then(() => upstream.end()); });
  client.on('error', () => upstream.resetAndDestroy());
}

/** Bytes as they come until a head that `upgraded` matches; `frames` gets the ones behind it. */
function reader(upgraded, head, frames) {
  let switched = false;
  let rest = Buffer.alloc(0);
  return {
    switched: () => switched,
    read(chunk) {
      rest = Buffer.concat([rest, chunk]);
      const out = [];
      if (!switched) {
        // The last head in it: requests may stand in front of an upgrade.
        const text = rest.toString('latin1');
        const start = Math.max(0, ...[...text.matchAll(/(?:^|\r\n\r\n|(?<=[^\n]))(?=GET \/|POST \/|HTTP\/1\.1 101 )/g)].map(({ index, 0: before }) => index + before.length));
        const end = text.indexOf('\r\n\r\n', start);
        if (end < 0 || !upgraded.test(text.slice(start, end + 4))) {
          out.push(rest);
          rest = Buffer.alloc(0);
          return out;
        }
        switched = true;
        if (start > 0) out.push(rest.subarray(0, start));
        out.push(Buffer.from(head(text.slice(start, end + 4)), 'latin1'));
        rest = rest.subarray(end + 4);
      }
      const split = splitFrames(rest);
      rest = split.rest;
      out.push(...frames(split.frames));
      return out;
    },
  };
}
