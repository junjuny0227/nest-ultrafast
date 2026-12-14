// Bundles entry.js and its npm packages into one classic script (dist/bundle.js) that any
// embedded engine can evaluate: ESM and CommonJS are resolved here, at build time, by
// esbuild, so the engine needs no module loader. Node built-ins are mapped to shims.
import { build } from 'esbuild';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
import { statSync } from 'node:fs';

const here = dirname(fileURLToPath(import.meta.url));
const shim = (p) => join(here, p);

const result = await build({
  absWorkingDir: here, // the aliases below resolve from here
  entryPoints: [join(here, 'entry.js')],
  outfile: join(here, 'dist/bundle.js'),
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  minify: true,
  legalComments: 'none',
  metafile: true,
  define: { global: 'globalThis' },
  inject: [shim('shims/globals.js')],
  plugins: [
    {
      // `node:x` specifiers name the same built-ins as `x`.
      name: 'node-prefix',
      setup(b) {
        b.onResolve({ filter: /^node:/ }, (args) => b.resolve(args.path.slice(5), { kind: args.kind, resolveDir: args.resolveDir }));
      },
    },
  ],
  alias: {
    crypto: shim('shims/crypto.cjs'),
    'util/types': shim('shims/util-types.js'),
    buffer: 'buffer',
    events: 'events',
    stream: 'stream-browserify',
    util: 'util',
  },
  logLevel: 'warning',
});

const out = join(here, 'dist/bundle.js');
const inputs = Object.entries(result.metafile.outputs[Object.keys(result.metafile.outputs)[0]].inputs);
const byPackage = new Map();
for (const [file, info] of inputs) {
  const m = file.match(/node_modules\/((?:@[^/]+\/)?[^/]+)/);
  const name = m ? m[1] : '(spike)';
  byPackage.set(name, (byPackage.get(name) ?? 0) + info.bytesInOutput);
}
const report = {
  bytes: statSync(out).size,
  packages: Object.fromEntries([...byPackage].sort((a, b) => b[1] - a[1])),
};
console.log(JSON.stringify(report));
