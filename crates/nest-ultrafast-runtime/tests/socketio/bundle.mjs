// Writes src/socketio/client/: the browser's client of the installed socket.io, as raw
// deflate streams (src/socketio/bundle.rs). The oracle compares what they hold.
//
//   node bundle.mjs <directory whose node_modules is read>

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import zlib from 'node:zlib';

const root = createRequire(path.join(path.resolve(process.argv[2]), 'package.json'));
const from = createRequire(root.resolve('@nestjs/platform-socket.io')).resolve('socket.io');
const target = new URL('../../src/socketio/client/', import.meta.url);
mkdirSync(target, { recursive: true });
for (const name of ['socket.io.esm.min.js', 'socket.io.js', 'socket.io.min.js', 'socket.io.msgpack.min.js']) {
  for (const file of [name, `${name}.map`]) {
    const data = readFileSync(path.join(path.dirname(from), '../client-dist', file));
    writeFileSync(new URL(`${file}.deflate`, target), zlib.deflateRawSync(data, { level: 9, memLevel: 9 }));
  }
}
