// `SwaggerModule.setup()` of @nestjs/swagger, computed when the application is built (M16).
//
// What `setup()` serves is a function of the application's code, not of a request: the
// OpenAPI document (`SwaggerModule.createDocument()` scans the modules' controllers and the
// metadata their decorators and the CLI plugin left), its JSON and YAML text, the two HTML
// pages of Swagger UI, `swagger-ui-init.js` and the files of swagger-ui-dist. So the build
// runs the application's own JavaScript in Node, with the installed @nestjs/swagger, and
// keeps what each of those answers; the binary serves it frozen. The parts that depend on
// the request (route matching, the stock-file guard, `send`'s conditional and range
// requests, Nest's 404s) stay the runtime's (packages/serve_static/swagger.rs).
//
// The run (`captureSwagger`):
// 1. The application's files are emitted as `nest build` emits them: with the
//    application's own TypeScript and, when nest-cli.json lists it for the tsc builder,
//    the @nestjs/swagger compiler plugin (`before` transformer), into a hidden directory
//    beside the build output (same depth, so `../package.json` and `node_modules`
//    resolve alike), removed afterwards.
// 2. A child Node process loads what the entry file imports, in its order, then calls
//    `NestFactory.create(AppModule, { preview: true, logger: false })` (preview mode scans
//    the modules and creates no instance; `listen()` is refused there), replays
//    `app.setGlobalPrefix()`, and runs the application's own `DocumentBuilder` chain,
//    `createDocument()` and `setup()` with the arguments the build read (constants).
// 3. It records what `setup()` registered on Express, in order (routes, the guard
//    middleware, static mounts), and asks each route's handler what it answers, through a
//    one-route Express application; the guard is probed for the methods it refuses.
// 4. The run is made twice; when the two differ (a `Date`, `Math.random()`), the build
//    refuses the call: the binary would serve one run's answer forever.
//
// Rejected: porting @nestjs/swagger's explorer to Rust (5.6k lines of dist, 37 files
// changed between 12.1.2 and 12.1.3, a re-port per release; the build-time run inherits
// every release for free), and serving the document computed from the frontend's own
// reading of the decorators (the plugin's metadata, `type: () => X` and the scanner's
// rules would be a second implementation).

import { spawnSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import zlib from 'node:zlib';

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { isEsmFile } from './loadorder.mjs';
import { resolveSymbol } from './symbols.mjs';

export const SWAGGER = '@nestjs/swagger';
export const SWAGGER_HELP =
  "nest-ultrafast computes what `SwaggerModule.setup()` serves when the application is built, by running the application's modules in Node (`NestFactory.create(AppModule, { preview: true })`) with the installed @nestjs/swagger: it supports `const config = new DocumentBuilder()....build()` (one chain, arguments known when the application is built), `const document = SwaggerModule.createDocument(app, config, options)` and `SwaggerModule.setup(path, app, document, options)` (a plain path; options without functions, `patchDocumentOnRequest` or `customSwaggerUiPath`), also under a condition the code computes at startup; the document itself is not available to the application's code";

/** The name `declaration` (a class) is exported under from its file, or null. */
export function exportedName(checker, declaration) {
  const file = checker.getSymbolAtLocation(declaration.getSourceFile());
  const symbol = declaration.name ? resolveSymbol(checker, declaration.name) : null;
  if (!file || !symbol) return null;
  for (const exported of checker.getExportsOfModule(file)) {
    const target = exported.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(exported) : exported;
    if (target === symbol) return exported.name;
  }
  return null;
}


/** The @nestjs/swagger entry of nest-cli.json's `compilerOptions.plugins`: `{ options }`, or null. */
export function swaggerPlugin(project) {
  const plugins = project.nest?.get?.('compilerOptions', 'plugins');
  if (!Array.isArray(plugins)) return null;
  const entry = plugins.find((e) => (typeof e === 'string' ? e : e?.name) === SWAGGER);
  if (entry === undefined) return null;
  return { options: typeof entry === 'object' && entry.options && typeof entry.options === 'object' ? entry.options : {} };
}

/** The builder `nest build` uses: `tsc`, `webpack`, `swc` or `rspack`. */
export function nestBuilder(project) {
  const nest = project.nest;
  if (!nest?.get) return 'tsc';
  if (nest.get('compilerOptions', 'webpack') === true) return 'webpack';
  const value = nest.get('compilerOptions', 'builder') ?? 'tsc';
  return typeof value === 'string' ? value : value?.type ?? 'tsc';
}

/**
 * The application's JavaScript as `nest build` (tsc builder) emits it: `{ files, outputOf,
 * base, esm }` (`files`: output path -> text; `outputOf`: source file -> output path; `base`:
 * the directory the outputs mirror), or `{ problem }`. Cached on the project.
 */
export function emitApp(project) {
  if (project.swaggerEmit) return project.swaggerEmit;
  project.swaggerEmit = emitNow(project);
  return project.swaggerEmit;
}

function emitNow(project) {
  const require = createRequire(path.join(project.appDir, 'package.json'));
  let appTs;
  try {
    appTs = require('typescript');
  } catch {
    return { problem: "the application's own TypeScript (`typescript` where Node loads it from the application) is not installed: the build emits the JavaScript `nest build` runs with it" };
  }
  const builder = nestBuilder(project);
  if (builder !== 'tsc') return { problem: `the ${builder} builder of nest-cli.json: nest-ultrafast computes what \`SwaggerModule.setup()\` serves from the JavaScript the tsc builder emits` };
  const configPath = project.configPath;
  let parsed;
  try {
    parsed = appTs.getParsedCommandLineOfConfigFile(configPath, {}, { ...appTs.sys, onUnRecoverableConfigFileDiagnostic: (d) => { throw new Error(appTs.flattenDiagnosticMessageText(d.messageText, '\n')); } });
  } catch (error) {
    return { problem: `the application's TypeScript cannot read ${path.basename(configPath)}: ${error.message}` };
  }
  if (Object.keys(parsed.options.paths ?? {}).length > 0) {
    return { problem: "tsconfig `paths`, which `nest build` rewrites in the emitted JavaScript (its tsconfig-paths hook), are not supported with `SwaggerModule.setup()` yet" };
  }
  const options = { ...parsed.options, noEmit: false, emitDeclarationOnly: false, declaration: false, declarationMap: false, composite: false, incremental: false, tsBuildInfoFile: undefined, sourceMap: false, inlineSourceMap: false, inlineSources: false };
  const program = appTs.createProgram({ rootNames: parsed.fileNames, options, projectReferences: parsed.projectReferences });
  const before = [];
  const plugin = swaggerPlugin(project);
  if (plugin) {
    let loaded;
    try {
      // The Nest CLI's PluginsLoader: `<name>/plugin`, from the application.
      loaded = require(require.resolve(`${SWAGGER}/plugin`, { paths: [path.join(project.appDir, 'node_modules'), project.appDir] }));
    } catch (error) {
      return { problem: `the compiler plugin of @nestjs/swagger cannot be loaded from the application: ${error.message}` };
    }
    before.push(loaded.before(plugin.options, program));
  }
  const files = new Map();
  const outputOf = new Map();
  const result = program.emit(undefined, (name, text, _bom, _onError, sources) => {
    files.set(path.resolve(name), text);
    for (const source of sources ?? []) {
      if (/\.[cm]?js$|\.json$/.test(name)) outputOf.set(path.resolve(source.fileName), path.resolve(name));
    }
  }, undefined, false, { before });
  if (result.emitSkipped) return { problem: "the application's TypeScript emitted nothing for this tsconfig" };
  const base = path.resolve(options.outDir ?? program.getCommonSourceDirectory());
  return { files, outputOf, base, plugin: Boolean(plugin) };
}

/**
 * The modules a source file's emitted JavaScript loads: `[{ specifier, eager }]` in text
 * order. `eager`: while the file itself runs (an `import`, a top-level `require()`, or one
 * in a decorator's arguments); otherwise inside a function, which runs later (the plugin's
 * `_OPENAPI_METADATA_FACTORY()`, `type: () => require(...)`).
 */
export function emittedLoads(text) {
  const file = ts.createSourceFile('emitted.js', text, ts.ScriptTarget.Latest, true, ts.ScriptKind.JS);
  const loads = [];
  const visit = (node, inFunction) => {
    if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier)) {
      loads.push({ specifier: node.moduleSpecifier.text, eager: true });
    } else if (ts.isCallExpression(node) && node.arguments.length === 1 && ts.isStringLiteral(node.arguments[0])) {
      if (ts.isIdentifier(node.expression) && node.expression.text === 'require') loads.push({ specifier: node.arguments[0].text, eager: !inFunction });
      else if (node.expression.kind === ts.SyntaxKind.ImportKeyword) loads.push({ specifier: node.arguments[0].text, eager: false });
    }
    const nested = inFunction || ts.isFunctionLike(node);
    ts.forEachChild(node, (child) => visit(child, nested));
  };
  visit(file, false);
  return loads;
}

const CHILD = `
const http = require('node:http');
const { pathToFileURL } = require('node:url');
const config = JSON.parse(require('node:fs').readFileSync(process.argv[2], 'utf8'));
const load = (spec) => (config.esm ? import(spec.startsWith('/') ? pathToFileURL(spec).href : spec) : Promise.resolve(require(spec)));
const MARK = '\\u0000nest-ultrafast';
async function decode(value) {
  if (Array.isArray(value)) { const out = []; for (const v of value) out.push(await decode(v)); return out; }
  if (value && typeof value === 'object') {
    if (value[MARK] === 'undefined') return undefined;
    if (value[MARK] === 'class') return (await load(value.file))[value.name];
    if (value[MARK] === 'requestMethod') return (await load('@nestjs/common')).RequestMethod[value.name];
    const out = {};
    for (const [k, v] of Object.entries(value)) out[k] = await decode(v);
    return out;
  }
  return value;
}
function request(port, method, target) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, method, path: target, agent: false }, (res) => {
      const chunks = [];
      res.on('data', (c) => chunks.push(c));
      res.on('end', () => resolve({ status: res.statusCode, type: res.headers['content-type'] ?? null, body: Buffer.concat(chunks) }));
    });
    req.on('error', reject);
    req.end();
  });
}
async function serve(handler, probe) {
  const server = http.createServer(handler);
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  try { return await probe(server.address().port); } finally { await new Promise((resolve) => server.close(resolve)); }
}
const errorHandler = (err, req, res, next) => {
  res.statusCode = 599;
  let response = null;
  try { response = typeof err?.getResponse === 'function' ? JSON.stringify(err.getResponse()) : null; } catch {}
  res.end(JSON.stringify({ status: err?.status ?? null, name: err?.constructor?.name ?? null, response }));
};
async function main() {
  for (const spec of config.entryLoads) await load(spec);
  const { NestFactory } = await load('@nestjs/core');
  const { DocumentBuilder, SwaggerModule } = await load('@nestjs/swagger');
  const express = require(require.resolve('express', { paths: [require.resolve('@nestjs/platform-express')] }));
  const AppModule = (await load(config.rootModule.file))[config.rootModule.name];
  if (typeof AppModule !== 'function') throw new Error('the root module ' + config.rootModule.name + ' is not exported by its file');
  const app = await NestFactory.create(AppModule, { preview: true, logger: false, abortOnError: false });
  if (config.prefix) app.setGlobalPrefix(config.prefix.prefix, await decode(config.prefix.options));
  const adapter = app.getHttpAdapter();
  let layers = null;
  let inStatic = false;
  const get = adapter.get.bind(adapter);
  adapter.get = (...args) => {
    if (layers && typeof args[0] === 'string' && typeof args[1] === 'function' && args.length === 2) layers.push({ kind: 'route', path: args[0], handler: args[1] });
    else if (layers) throw new Error('setup() registered a route this build does not know: get(' + args.map((a) => typeof a).join(', ') + ')');
    return get(...args);
  };
  const use = adapter.use.bind(adapter);
  adapter.use = (...args) => {
    if (layers && !inStatic) {
      if (typeof args[0] === 'string' && typeof args[1] === 'function' && args.length === 2) layers.push({ kind: 'guard', mount: args[0], handler: args[1] });
      else throw new Error('setup() mounted a middleware this build does not know');
    }
    return use(...args);
  };
  const useStatic = adapter.useStaticAssets.bind(adapter);
  adapter.useStaticAssets = (dir, options) => {
    if (layers) layers.push({ kind: 'static', dir, options: JSON.stringify(options) });
    inStatic = true;
    try { return useStatic(dir, options); } finally { inStatic = false; }
  };
  const configs = [];
  for (const calls of config.configs) {
    let builder = new DocumentBuilder();
    for (const [method, args] of calls) builder = builder[method](...(await decode(args)));
    configs.push(builder.build());
  }
  const documents = [];
  for (const doc of config.documents) documents.push(SwaggerModule.createDocument(app, configs[doc.config], await decode(doc.options)));
  const setups = [];
  for (const setup of config.setups) {
    layers = [];
    const document = setup.factory ? () => documents[setup.document] : documents[setup.document];
    SwaggerModule.setup(setup.path, app, document, await decode(setup.options));
    setups.push(layers);
    layers = null;
  }
  const out = { setups: [], documents: documents.map((d) => JSON.stringify(d)) };
  for (const registered of setups) {
    const result = [];
    for (const layer of registered) {
      if (layer.kind === 'static') { result.push({ kind: 'static', dir: layer.dir, options: layer.options }); continue; }
      const mini = express();
      if (layer.kind === 'route') mini.get(layer.path, layer.handler);
      else mini.use(layer.mount, layer.handler);
      mini.use((req, res) => { res.statusCode = 598; res.end(); });
      mini.use(errorHandler);
      const probes = layer.kind === 'route'
        ? variants(layer.path).map((target) => ['GET', target])
        : ['GET', 'HEAD', 'POST', 'PUT', 'DELETE', 'PATCH', 'OPTIONS'].flatMap((method) => [[method, layer.mount + '/index.html'], [method, layer.mount + '/LICENSE'], [method, layer.mount + '/x.css']]);
      const answers = await serve(mini, async (port) => {
        const list = [];
        for (const [method, target] of probes) {
          const answer = await request(port, method, target);
          list.push({ method, target, status: answer.status, type: answer.type, body: answer.body.toString('base64') });
        }
        return list;
      });
      result.push(layer.kind === 'route' ? { kind: 'route', path: layer.path, answers } : { kind: 'guard', mount: layer.mount, answers });
    }
    out.setups.push(result);
  }
  // A file, not stdout: \`process.exit()\` would cut a pipe's pending write short.
  require('node:fs').writeFileSync(process.argv[3], JSON.stringify(out));
}
// The requests that reach a route of \`path\` with a pathname of each kind the HTML
// handler tells apart (ending in '/' or '/index.html', or not): Express matches routes
// case-insensitively and with an optional trailing slash.
function variants(path) {
  const list = [path];
  if (!path.endsWith('/')) list.push(path + '/');
  else if (path.length > 1) list.push(path.slice(0, -1));
  const last = path.lastIndexOf('/');
  const upper = path.slice(0, last + 1) + path.slice(last + 1).toUpperCase();
  if (upper !== path) list.push(upper);
  return list;
}
main().then(() => process.exit(0), (error) => {
  process.stderr.write('\\u0000capture-error:' + (error && error.stack ? error.stack : String(error)));
  process.exit(3);
});
`;

/** A value for the child: JSON with `undefined` and class references marked. */
export function encodeValue(value) {
  if (value === undefined) return { '\u0000nest-ultrafast': 'undefined' };
  if (Array.isArray(value)) return value.map(encodeValue);
  if (value && typeof value === 'object') {
    if (value instanceof ClassRef) return { '\u0000nest-ultrafast': 'class', file: value.file, name: value.name };
    if (value instanceof RequestMethodRef) return { '\u0000nest-ultrafast': 'requestMethod', name: value.name };
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, encodeValue(v)]));
  }
  return value;
}

/** `RequestMethod.X` of @nestjs/common (an excluded route of the global prefix). */
export class RequestMethodRef {
  constructor(name) {
    this.name = name;
  }
}

/** A class of the application passed to `createDocument()` (`include`, `extraModels`). */
export class ClassRef {
  constructor(sourceFile, name) {
    this.sourceFile = sourceFile;
    this.name = name;
    this.file = null;
  }
}

/**
 * Runs the application twice in Node and returns what each `setup()` serves:
 * `{ setups: [[layer]], assets }` or `{ problem, which }` (`which`: `document` index,
 * `setup` index or null for the run itself). `request`: `{ esm, entryFile, entryLoads,
 * rootModule: { file, name }, prefix, configs, documents, setups }` (`entryLoads`: the
 * specifiers the entry file's JavaScript loads before its code runs).
 */
export function captureSwagger(project, request) {
  const emitted = emitApp(project);
  if (emitted.problem) return { problem: emitted.problem, which: null };
  const temp = path.join(path.dirname(emitted.base), `.nest-ultrafast-swagger-${process.pid}-${crypto.randomBytes(4).toString('hex')}`);
  const mapped = (output) => path.join(temp, path.relative(emitted.base, output));
  const outputFor = (sourceFile) => {
    const output = emitted.outputOf.get(path.resolve(sourceFile));
    if (!output) throw new Error(`no JavaScript was emitted for ${sourceFile}`);
    return mapped(output);
  };
  const resolveClasses = (value) => {
    if (value instanceof ClassRef) value.file = outputFor(value.sourceFile);
    else if (Array.isArray(value)) value.forEach(resolveClasses);
    else if (value && typeof value === 'object') Object.values(value).forEach(resolveClasses);
  };
  const runs = [];
  try {
    for (const [output, text] of emitted.files) {
      const target = mapped(output);
      fs.mkdirSync(path.dirname(target), { recursive: true });
      fs.writeFileSync(target, text);
    }
    resolveClasses([request.prefix?.options, request.configs, request.documents, request.setups]);
    const config = {
      esm: request.esm,
      // What the entry file loads before its code runs, in its order (relative ones from
      // where its JavaScript is).
      entryLoads: request.entryLoads.map((specifier) => (specifier.startsWith('.') ? path.join(path.dirname(outputFor(request.entryFile)), specifier) : specifier)),
      rootModule: { file: outputFor(request.rootModule.file), name: request.rootModule.name },
      prefix: request.prefix ? { prefix: request.prefix.prefix, options: encodeValue(request.prefix.options) } : null,
      configs: request.configs.map((calls) => calls.map(([method, args]) => [method, encodeValue(args)])),
      documents: request.documents.map((d) => ({ config: d.config, options: encodeValue(d.options) })),
      setups: request.setups.map((s) => ({ document: s.document, factory: s.factory, path: s.path, options: encodeValue(s.options) })),
    };
    const configFile = path.join(temp, '__nest_ultrafast_swagger.json');
    fs.writeFileSync(configFile, JSON.stringify(config));
    const script = path.join(temp, '__nest_ultrafast_swagger.cjs');
    fs.writeFileSync(script, CHILD);
    for (let run = 0; run < 2; run++) {
      const outFile = path.join(temp, `__nest_ultrafast_swagger.${run}.json`);
      const child = spawnSync(process.execPath, [script, configFile, outFile], { cwd: project.appDir, encoding: 'utf8', maxBuffer: 1 << 30, timeout: 120_000, env: process.env });
      if (child.status !== 0) {
        const marker = (child.stderr ?? '').indexOf('\u0000capture-error:');
        const why = marker >= 0 ? child.stderr.slice(marker + 15).split('\n')[0] : (child.error?.message ?? `exit ${child.status ?? child.signal}: ${(child.stderr ?? '').trim().split('\n').slice(-1)[0] ?? ''}`);
        return { problem: `running the application at build time (\`NestFactory.create(AppModule, { preview: true })\`, then its Swagger calls) failed: ${why}`, which: null };
      }
      runs.push(fs.readFileSync(outFile, 'utf8'));
    }
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
  const [first, second] = runs.map((text) => JSON.parse(text));
  for (let i = 0; i < first.documents.length; i++) {
    if (first.documents[i] !== second.documents[i]) return { problem: `the OpenAPI document differs between two runs of the application at build time (${firstDifference(first.documents[i], second.documents[i])}): a value computed when it starts (a \`Date\`, \`Math.random()\`, a field initializer the CLI plugin copies as \`default\`) would be frozen into the binary`, which: { document: i } };
  }
  for (let i = 0; i < first.setups.length; i++) {
    if (JSON.stringify(first.setups[i]) !== JSON.stringify(second.setups[i])) return { problem: 'what `SwaggerModule.setup()` serves differs between two runs of the application at build time: it would be frozen into the binary', which: { setup: i } };
  }
  return { setups: first.setups };
}

function firstDifference(a, b) {
  let i = 0;
  while (i < a.length && a[i] === b[i]) i++;
  const show = (text) => JSON.stringify(text.slice(Math.max(0, i - 40), i + 40));
  return `at character ${i}: ${show(a)} and ${show(b)}`;
}

/**
 * The files of a static directory as the binary keeps them: one zstd frame of the files
 * one after another (`zstd`, base64) and `[{ name, offset, size, mtime }]`, `mtime` the
 * milliseconds `fs.stat()` gives (send's `ETag` and `Last-Modified`).
 */
export function packAssets(dirs) {
  const files = [];
  const chunks = [];
  let offset = 0;
  const roots = [];
  for (const dir of dirs) {
    const list = [];
    const walk = (at, prefix) => {
      for (const entry of fs.readdirSync(at, { withFileTypes: true }).sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))) {
        const full = path.join(at, entry.name);
        const stat = fs.statSync(full);
        if (stat.isDirectory()) walk(full, `${prefix}${entry.name}/`);
        else if (stat.isFile()) list.push({ name: `${prefix}${entry.name}`, full, stat });
      }
    };
    walk(dir, '');
    roots.push({ root: dir, files: list.map(({ name, full, stat }) => {
      const bytes = fs.readFileSync(full);
      const file = { name, offset, size: bytes.length, mtime: stat.mtime.getTime() };
      chunks.push(bytes);
      offset += bytes.length;
      return file;
    }) });
  }
  for (const root of roots) files.push(root);
  const raw = Buffer.concat(chunks);
  const zstd = zlib.zstdCompressSync(raw, { params: { [zlib.constants.ZSTD_c_compressionLevel]: 19, [zlib.constants.ZSTD_c_windowLog]: 24 } });
  return { roots: files, size: raw.length, zstd: zstd.toString('base64') };
}

/** Plain route paths and mounts: what the runtime's matching reproduces. */
const PLAIN_ROUTE = /^(?:\/[A-Za-z0-9._~-]+)+\/?$/;

/**
 * The IR's `swagger` for the bootstrap's `SwaggerModule` calls (`bootstrap.swagger`, from
 * bootstrap.mjs `swaggerRequest`): the build-time run's answers, checked against what
 * the runtime reproduces, and the static files packed. Null after diagnostics.
 */
export function swaggerIr(project, bootstrap, bag) {
  const request = bootstrap.swagger;
  const first = request.setups[0]?.node ?? request.documents[0].node;
  const report = (node, message) => {
    bag.at(node, Code.BOOTSTRAP, message, { help: SWAGGER_HELP });
    return null;
  };
  const rootName = exportedName(project.checker, bootstrap.rootModule);
  if (rootName === null) return report(first, `the root module \`${bootstrap.rootModule.name?.text}\` is not exported by its file, where the build-time run of @nestjs/swagger reads it`);
  const emitted = emitApp(project);
  if (emitted.problem) return report(first, `what \`SwaggerModule.setup()\` serves cannot be computed: ${emitted.problem}`);
  const entry = emitted.outputOf.get(path.resolve(project.entryFile.fileName));
  const entryLoads = entry ? emittedLoads(emitted.files.get(entry)).filter((l) => l.eager).map((l) => l.specifier) : [];
  const result = captureSwagger(project, {
    esm: isEsmFile(project.program, project.entryFile),
    entryFile: project.entryFile.fileName,
    entryLoads,
    rootModule: { file: bootstrap.rootModule.getSourceFile().fileName, name: rootName },
    prefix: request.prefix,
    configs: request.configs,
    documents: request.documents.map(({ node, ...document }) => document),
    setups: request.setups.map(({ node, ...setup }) => setup),
  });
  if (result.problem) {
    const node = result.which?.document !== undefined ? request.documents[result.which.document].node : result.which?.setup !== undefined ? request.setups[result.which.setup].node : first;
    return report(node, result.problem);
  }
  const dirs = [];
  const setups = [];
  for (const [i, layers] of result.setups.entries()) {
    const node = request.setups[i].node;
    const out = [];
    for (const layer of layers) {
      const read = readLayer(layer, dirs);
      if (typeof read === 'string') return report(node, `\`SwaggerModule.setup()\` registers what nest-ultrafast does not reproduce: ${read}`);
      out.push(read);
    }
    setups.push({ prefixSites: request.setups[i].prefixSites, at: request.setups[i].at, layers: out });
  }
  const swagger = {
    documents: request.documents.map((d) => ({ prefixSites: d.prefixSites, at: d.at })),
    setups,
  };
  if (dirs.length > 0) {
    if (typeof zlib.zstdCompressSync !== 'function') return report(first, `the Swagger UI files are packed with zstd, which this Node.js (${process.version}) does not have: build with Node.js 22.15 or later`);
    const packed = packAssets(dirs);
    Object.assign(swagger, { assets: packed.roots, assetsSize: packed.size, zstd: packed.zstd });
  }
  return swagger;
}

/** A recorded registration as the IR's layer, or why it is not reproduced. */
function readLayer(layer, dirs) {
  if (layer.kind === 'static') {
    let options;
    try {
      options = JSON.parse(layer.options);
    } catch {
      options = null;
    }
    const keys = options && typeof options === 'object' ? Object.keys(options).sort().join(',') : '';
    if (keys !== 'index,prefix' || options.index !== false || typeof options.prefix !== 'string' || !PLAIN_ROUTE.test(options.prefix)) {
      return `\`app.useStaticAssets()\` with the options ${layer.options}`;
    }
    if (!dirs.includes(layer.dir)) dirs.push(layer.dir);
    return { kind: 'static', mount: options.prefix, root: dirs.indexOf(layer.dir) };
  }
  if (layer.kind === 'guard') {
    if (!PLAIN_ROUTE.test(layer.mount)) return `a middleware mounted at \`${layer.mount}\``;
    const refused = (a) => a.status === 599 && notFound(a);
    const stock = (a) => !a.target.endsWith('/x.css');
    const getHead = layer.answers.filter((a) => a.method === 'GET' || a.method === 'HEAD');
    const others = layer.answers.filter((a) => a.method !== 'GET' && a.method !== 'HEAD');
    const guards = (list) => list.every((a) => (stock(a) ? a.status === 599 && (a.method === 'HEAD' || refused(a)) : a.status === 598));
    const passes = (list) => list.every((a) => a.status === 598);
    if (!guards(getHead)) return `the middleware at \`${layer.mount}\`, which does not answer as @nestjs/swagger's stock-file guard`;
    if (guards(others)) return { kind: 'guard', mount: layer.mount, everyMethod: true };
    if (passes(others)) return { kind: 'guard', mount: layer.mount, everyMethod: false };
    return `the middleware at \`${layer.mount}\`, which does not answer as @nestjs/swagger's stock-file guard`;
  }
  if (!PLAIN_ROUTE.test(layer.path) || layer.path.includes('//')) return `the route \`${layer.path}\` (only plain paths are reproduced)`;
  if (layer.answers.every((a) => a.status === 599 && notFound(a))) return { kind: 'route', path: layer.path, answer: { kind: 'notFound' } };
  const types = new Set(layer.answers.map((a) => a.type));
  if (!layer.answers.every((a) => a.status === 200) || types.size !== 1 || [...types][0] === null) {
    return `the route \`${layer.path}\`, which answers ${layer.answers.map((a) => `${a.status} ${a.type ?? ''}`.trim()).join(', ')}`;
  }
  const bodies = { plain: new Set(), folder: new Set() };
  for (const answer of layer.answers) {
    const pathname = answer.target.split('?')[0];
    const bytes = Buffer.from(answer.body, 'base64');
    const text = bytes.toString('utf8');
    if (!Buffer.from(text, 'utf8').equals(bytes)) return `the route \`${layer.path}\`, which answers bytes that are not UTF-8 text`;
    bodies[pathname.endsWith('/') || pathname.endsWith('/index.html') ? 'folder' : 'plain'].add(text);
  }
  if (bodies.plain.size > 1 || bodies.folder.size > 1) return `the route \`${layer.path}\`, whose answer depends on more of the request than its path ending in \`/\` or \`/index.html\``;
  const plain = [...bodies.plain][0] ?? [...bodies.folder][0];
  const folder = [...bodies.folder][0] ?? plain;
  return { kind: 'route', path: layer.path, answer: { kind: 'send', contentType: [...types][0], plain, folder } };
}

/** The probe's answer is Nest's `new NotFoundException()` passed to `next()`. */
function notFound(answer) {
  try {
    const error = JSON.parse(Buffer.from(answer.body, 'base64').toString('utf8'));
    return error.status === 404 && error.name === 'NotFoundException' && error.response === '{"message":"Not Found","statusCode":404}';
  } catch {
    return false;
  }
}
