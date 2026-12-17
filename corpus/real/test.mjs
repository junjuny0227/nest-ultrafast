// Tests of the real-app corpus harness: `node --test corpus/real/test.mjs`.
// Needs `npm install` at the repository root (TypeScript, @nestjs/*) and cargo; the
// negative controls run the debug CLI on tampered copies of difftest/apps/hello-world.

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import { hasModules } from './analyze.mjs';
import { attribute, runtimeImports } from './attribute.mjs';
import { readToml } from './toml.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const scratch = path.join(root, 'target', 'real-corpus-test');
// run.mjs takes its cache directory when it loads: these tests never touch the real one.
const testCache = path.join(scratch, 'cache');
process.env.NEST_ULTRAFAST_REAL_CACHE = testCache;
const { buildTsconfig, bumpToNest12, cacheAncestors, checkApp, defaultCacheDir, satisfies } = await import('./run.mjs');
const cli = path.join(root, 'target', 'debug', 'nest-ultrafast');

/** A copy of hello-world under target/ (its @nestjs/* resolve from the repository). */
function helloWorld(name) {
  const dir = path.join(scratch, name);
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  const source = path.join(root, 'difftest/apps/hello-world');
  fs.cpSync(path.join(source, 'src'), path.join(dir, 'src'), { recursive: true });
  for (const file of ['package.json', 'tsconfig.json', 'nest-cli.json']) fs.copyFileSync(path.join(source, file), path.join(dir, file));
  return dir;
}

test.before(() => {
  const built = spawnSync('cargo', ['build', '-q', '-p', 'nest-ultrafast-cli'], { cwd: root, stdio: 'inherit' });
  assert.equal(built.status, 0);
});

test('apps.toml: every app pinned by a full SHA, with license, Nest major and packages', () => {
  const apps = readToml(path.join(root, 'corpus/real/apps.toml')).app;
  assert.ok(apps.length >= 40, `${apps.length} apps`);
  assert.equal(new Set(apps.map((a) => a.name)).size, apps.length);
  for (const app of apps) {
    assert.match(app.commit, /^[0-9a-f]{40}$/, app.name);
    assert.match(app.repo, /^https:\/\/github\.com\/[\w.-]+\/[\w.-]+$/, app.name);
    assert.ok([11, 12].includes(app.nest_major), app.name);
    assert.ok(app.license && Array.isArray(app.packages), app.name);
  }
});

test('satisfies: the npm ranges of peer dependencies', () => {
  assert.equal(satisfies('12.6.3', '^10.0.0 || ^11.0.0'), false);
  assert.equal(satisfies('12.6.3', '^11.0.0 || ^12.0.0'), true);
  assert.equal(satisfies('12.6.3', '>=10.0.0'), true);
  assert.equal(satisfies('12.6.3', '>=8.0.0 <12.0.0'), false);
  assert.equal(satisfies('12.6.3', '12.x'), true);
  assert.equal(satisfies('12.6.3', '~12.6.0'), true);
  assert.equal(satisfies('12.6.3', '~12.5.0'), false);
  assert.equal(satisfies('12.6.3', '*'), true);
});

test('the Nest 12 bump rewrites only @nestjs/* versions', async () => {
  const dir = path.join(scratch, 'bump');
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(path.join(dir, 'packages/lib'), { recursive: true });
  const app = '{\n  "name": "x",\n  "dependencies": {\n    "@nestjs/common": "^11.0.1",\n    "@nestjs/swagger": "^11.2.0",\n    "@nestjs/old": "^9.0.0",\n    "@x/lib": "workspace:*",\n    "rxjs": "^7.8.1"\n  },\n  "devDependencies": { "@nestjs/testing": "11.1.0" },\n  "resolutions": { "@nestjs/swagger/js-yaml": "4.1.0" }\n}\n';
  fs.writeFileSync(path.join(dir, 'package.json'), app);
  fs.writeFileSync(path.join(dir, 'packages/lib/package.json'), '{ "name": "@x/lib", "peerDependencies": { "@nestjs/core": "^11.0.0" } }\n');
  fs.writeFileSync(path.join(dir, 'pnpm-workspace.yaml'), "packages:\n  - packages/*\ncatalog:\n  '@nestjs/core': ^11.1.0\n  zod: ^3.0.0\n");
  for (const args of [['init', '-q'], ['add', '.']]) assert.equal(spawnSync('git', args, { cwd: dir }).status, 0);
  // No registry: the non-core package's Nest 12 release is given, @nestjs/old has none.
  const cache = new Map([['@nestjs/swagger', '^12.1.3'], ['@nestjs/old', null]]);
  const bump = await bumpToNest12(dir, dir, cache);
  const target = `^${bump.target}`;
  assert.deepEqual(bump.files, {
    'package.json': { '@nestjs/common': ['^11.0.1', target], '@nestjs/swagger': ['^11.2.0', '^12.1.3'], '@nestjs/testing': ['11.1.0', target] },
    'packages/lib/package.json': { '@nestjs/core': ['^11.0.0', target] },
    'pnpm-workspace.yaml': { '@nestjs/core': ['^11.1.0', target] },
  });
  assert.deepEqual(bump.kept, { '@nestjs/old': '^9.0.0' });
  // Only the versions changed: same text with the specs put back.
  const after = fs.readFileSync(path.join(dir, 'package.json'), 'utf8');
  assert.equal(after.replace(`"@nestjs/common": "${target}"`, '"@nestjs/common": "^11.0.1"').replace('"^12.1.3"', '"^11.2.0"')
    .replace(`"@nestjs/testing": "${target}"`, '"@nestjs/testing": "11.1.0"'), app);
  assert.match(fs.readFileSync(path.join(dir, 'pnpm-workspace.yaml'), 'utf8'), new RegExp(`'@nestjs/core': \\${target}\n  zod: \\^3\\.0\\.0`));
});

test('attribution: decorators, calls and injected members by their import', () => {
  const dir = path.join(scratch, 'attribute');
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(path.join(dir, 'node_modules/@nestjs/swagger'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'node_modules/@nestjs/swagger/package.json'), '{"name":"@nestjs/swagger","version":"12.1.3"}');
  const file = path.join(dir, 'cats.controller.ts');
  fs.writeFileSync(file, [
    "import { ApiTags, SwaggerModule } from '@nestjs/swagger';",
    "import { Roles } from './roles.decorator';",
    "import { Thing } from 'src/thing';",
    '@ApiTags()',
    'export class C {',
    '  constructor(private readonly docs: SwaggerModule) {}',
    '  @Roles() a() { return this.docs.createDocument(); }',
    '  b() { return Thing.make(); }',
    '}',
  ].join('\n'));
  const at = (line, column, message = 'x is not supported yet') => attribute(file, { code: 'NU0001', message, line, column }, { appDir: dir, repoDir: dir });
  assert.deepEqual(at(4, 1), { package: '@nestjs/swagger', via: 'import', symbol: 'ApiTags', module: '@nestjs/swagger' });
  assert.deepEqual(at(7, 3), { package: null, via: 'local', symbol: 'Roles', module: './roles.decorator' });
  assert.deepEqual(at(7, 25), { package: '@nestjs/swagger', via: 'import', symbol: 'SwaggerModule', module: '@nestjs/swagger' });
  // A path alias is not a package.
  assert.deepEqual(at(8, 16), { package: null, via: 'local', symbol: 'Thing', module: 'src/thing' });
  // The message names the package.
  assert.equal(at(1, 1, '`@ApiTags` of @nestjs/swagger is not supported yet').package, '@nestjs/swagger');
  // ... but not a phrase that only looks like one.
  assert.equal(at(1, 1, '`origin` of the CORS options: `origins` is not a literal').package, null);
  assert.deepEqual(attribute(path.join(dir, 'node_modules/.pnpm/a@1/node_modules/@scope/pkg/index.d.ts'), { code: 'NU0000', message: 'TS1', line: 1, column: 1 }, { appDir: dir, repoDir: dir }),
    { package: '@scope/pkg', via: 'node_modules' });
});

test('runtime imports: packages used as values count, type-only uses do not', () => {
  const dir = path.join(scratch, 'imports');
  fs.rmSync(dir, { recursive: true, force: true });
  for (const name of ['@nestjs/swagger', 'typeorm', 'uuid', 'express']) {
    fs.mkdirSync(path.join(dir, 'node_modules', name), { recursive: true });
    fs.writeFileSync(path.join(dir, 'node_modules', name, 'package.json'), `{"name":"${name}"}`);
  }
  fs.mkdirSync(path.join(dir, 'src'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'src/a.service.ts'), [
    "import { ApiProperty } from '@nestjs/swagger';",
    "import { Repository } from 'typeorm';",
    "import type { Request } from 'express';",
    "import { v4 } from 'uuid';",
    "import { local } from 'src/alias';",
    "import { readFileSync } from 'node:fs';",
    'export class A { @ApiProperty() x: string; constructor(private r: Repository<A>) {} f(q: Request) { return v4() + local + readFileSync; } }',
  ].join('\n'));
  fs.writeFileSync(path.join(dir, 'src/a.service.spec.ts'), "import { v4 } from 'uuid'; v4();");
  assert.deepEqual(runtimeImports(path.join(dir, 'src'), dir), { files: 1, packages: { '@nestjs/swagger': 1, uuid: 1 } });
});

test('negative control: a tampered app reports the known diagnostic at its location', async () => {
  const dir = helloWorld('tampered');
  const clean = await checkApp(cli, dir, dir);
  assert.equal(clean.status, 'supported', JSON.stringify(clean));
  const main = path.join(dir, 'src/main.ts');
  fs.writeFileSync(main, fs.readFileSync(main, 'utf8').replace('  await app.listen', '  app.enableVersioning();\n  await app.listen'));
  const tampered = await checkApp(cli, dir, dir);
  assert.equal(tampered.status, 'unsupported');
  assert.equal(tampered.stage, 'frontend');
  assert.deepEqual(tampered.diagnostics.map((d) => [d.code, d.file, d.line, d.message]),
    [['NU0006', 'src/main.ts', 6, '`app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet']]);
});

test('a TypeScript 5 tsconfig is read with the rules of the TypeScript the app installs', async () => {
  const dir = helloWorld('ts5-config');
  // The classic `nest new` tsconfig of Nest 10/11: baseUrl, no types, no rootDir, no strict.
  const config = {
    compilerOptions: {
      module: 'commonjs', declaration: true, removeComments: true, emitDecoratorMetadata: true, experimentalDecorators: true,
      allowSyntheticDefaultImports: true, target: 'ES2021', sourceMap: true, outDir: './dist', baseUrl: './', incremental: true,
      skipLibCheck: true, strictNullChecks: false, noImplicitAny: false, strictBindCallApply: false,
      forceConsistentCasingInFileNames: false, noFallthroughCasesInSwitch: false,
    },
  };
  fs.writeFileSync(path.join(dir, 'tsconfig.json'), `// comments as in a real tsconfig\n${JSON.stringify(config, null, 2)}\n`);
  const before = fs.readFileSync(path.join(dir, 'tsconfig.json'), 'utf8');
  // Which TypeScript the app installs: only its package.json is read.
  const installs = (version) => {
    fs.mkdirSync(path.join(dir, 'node_modules/typescript'), { recursive: true });
    fs.writeFileSync(path.join(dir, 'node_modules/typescript/package.json'), JSON.stringify({ name: 'typescript', version }));
  };
  // Negative control: an app on TypeScript 6 with this tsconfig stops at NU0000.
  installs('6.0.3');
  const ts6 = await checkApp(cli, dir, dir);
  assert.equal(ts6.status, 'unsupported');
  assert.ok(ts6.diagnostics.length > 0 && ts6.diagnostics.every((d) => d.code === 'NU0000'), JSON.stringify(ts6.diagnostics));
  assert.ok(ts6.diagnostics.some((d) => d.message.startsWith('TS5101:')), JSON.stringify(ts6.diagnostics));
  installs('5.9.3');
  const ts5 = await checkApp(cli, dir, dir);
  assert.equal(ts5.status, 'supported', JSON.stringify(ts5));
  // The check edits nothing.
  assert.equal(fs.readFileSync(path.join(dir, 'tsconfig.json'), 'utf8'), before);
});

test('buildTsconfig: the tsconfig nest build compiles with (tsConfigPath, solution, monorepo project)', () => {
  const dir = path.join(scratch, 'build-tsconfig');
  fs.rmSync(dir, { recursive: true, force: true });
  const write = (file, value) => {
    fs.mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
    fs.writeFileSync(path.join(dir, file), typeof value === 'string' ? value : JSON.stringify(value));
  };
  // Defaults: tsconfig.build.json before tsconfig.json.
  write('plain/tsconfig.json', { include: ['src'] });
  write('plain/tsconfig.build.json', { extends: './tsconfig.json' });
  write('plain/src/main.ts', 'export {};');
  assert.equal(buildTsconfig(path.join(dir, 'plain')), path.join(dir, 'plain/tsconfig.build.json'));
  // nest-cli.json's tsConfigPath wins over tsconfig.build.json.
  write('named/nest-cli.json', { compilerOptions: { tsConfigPath: 'configs/tsconfig.app.json' } });
  write('named/tsconfig.build.json', {});
  write('named/configs/tsconfig.app.json', { include: ['../src'] });
  assert.equal(buildTsconfig(path.join(dir, 'named')), path.join(dir, 'named/configs/tsconfig.app.json'));
  // A solution: the referenced project that holds src/main.ts, not the first one listed.
  write('solution/tsconfig.json', { files: [], references: [{ path: './tsconfig.spec.json' }, { path: './tsconfig.app.json' }] });
  write('solution/tsconfig.spec.json', { include: ['test/**/*.ts'] });
  write('solution/tsconfig.app.json', { include: ['src/**/*.ts'] });
  write('solution/src/main.ts', 'export {};');
  write('solution/test/a.spec.ts', 'export {};');
  assert.equal(buildTsconfig(path.join(dir, 'solution')), path.join(dir, 'solution/tsconfig.app.json'));
  // A Nest monorepo project: the workspace's nest-cli.json, paths relative to the workspace.
  write('workspace/nest-cli.json', { monorepo: true, projects: { admin: { root: 'apps/admin', compilerOptions: { tsConfigPath: 'apps/admin/tsconfig.app.json' } } } });
  write('workspace/apps/admin/tsconfig.app.json', {});
  assert.equal(buildTsconfig(path.join(dir, 'workspace/apps/admin')), path.join(dir, 'workspace/apps/admin/tsconfig.app.json'));
});

test('the cache: outside the repository by default, NEST_ULTRAFAST_REAL_CACHE or XDG_CACHE_HOME move it', () => {
  assert.equal(defaultCacheDir({}, '/home/u'), '/home/u/.cache/nest-ultrafast/corpus-real');
  assert.equal(defaultCacheDir({ XDG_CACHE_HOME: '/var/cache/u' }, '/home/u'), '/var/cache/u/nest-ultrafast/corpus-real');
  // The XDG base directory spec ignores a relative path.
  assert.equal(defaultCacheDir({ XDG_CACHE_HOME: 'cache' }, '/home/u'), '/home/u/.cache/nest-ultrafast/corpus-real');
  assert.equal(defaultCacheDir({ NEST_ULTRAFAST_REAL_CACHE: '/data/real', XDG_CACHE_HOME: '/var/cache/u' }, '/home/u'), '/data/real');
  const { NEST_ULTRAFAST_REAL_CACHE, ...env } = process.env;
  assert.ok(!defaultCacheDir(env).startsWith(`${root}${path.sep}`), defaultCacheDir(env));
});

test('the ancestor guard: @types/* or an imported package above the cache fails, other packages warn', () => {
  const dir = path.join(scratch, 'guard');
  fs.rmSync(dir, { recursive: true, force: true });
  const install = (at, name) => {
    fs.mkdirSync(path.join(dir, at, 'node_modules', name), { recursive: true });
    fs.writeFileSync(path.join(dir, at, 'node_modules', name, 'package.json'), JSON.stringify({ name, version: '1.0.0' }));
  };
  install('a', '@types/node');
  install('a/b', 'express');
  install('a/b', 'left-pad');
  install('a/b/cache', '@scope/tool');
  fs.mkdirSync(path.join(dir, 'a/b/cache/app'), { recursive: true });
  fs.symlinkSync('a/b/cache', path.join(dir, 'link'));
  // Only what lies under `dir` (the repository's own node_modules is further up).
  const mine = ({ fail, warn }) => ({
    fail: fail.filter((entry) => entry.dir.startsWith(dir)).map((entry) => [path.relative(dir, entry.dir), entry.packages]),
    warn: warn.filter((entry) => entry.dir.startsWith(dir)).map((entry) => [path.relative(dir, entry.dir), entry.packages]),
  });
  const cache = path.join(dir, 'a/b/cache');
  assert.deepEqual(mine(cacheAncestors(cache, new Set(['express']))), {
    fail: [['a/b/node_modules', ['express']], ['a/node_modules', ['@types/node']]],
    warn: [['a/b/cache/node_modules', ['@scope/tool']]],
  });
  assert.deepEqual(mine(cacheAncestors(cache, new Set())), {
    fail: [['a/node_modules', ['@types/node']]],
    warn: [['a/b/cache/node_modules', ['@scope/tool']], ['a/b/node_modules', ['express', 'left-pad']]],
  });
  // A link to the cache is judged by where it points: Node and TypeScript look up from there.
  assert.deepEqual(mine(cacheAncestors(path.join(dir, 'link'), new Set(['express']))), mine(cacheAncestors(cache, new Set(['express']))));
  // A cache inside this repository fails on the repository's own packages.
  const inside = cacheAncestors(dir, new Set());
  const repoModules = inside.fail.find((entry) => entry.dir === path.join(root, 'node_modules'));
  assert.ok(repoModules?.packages.some((name) => name.startsWith('@types/')), JSON.stringify(inside.fail));
});

test('all TypeScript errors of an app are written to the cache, named by a <cache> path', async () => {
  const dir = helloWorld('many-errors');
  fs.mkdirSync(testCache, { recursive: true });
  const written = path.join(testCache, 'many-errors.as-is.diagnostics.json');
  fs.rmSync(written, { force: true });
  fs.writeFileSync(path.join(dir, 'src/errors.ts'), Array.from({ length: 201 }, (_, i) => `export const x${i}: number = 'x';\n`).join(''));
  const result = await checkApp(cli, dir, dir);
  assert.equal(result.status, 'unsupported');
  assert.equal(result.typescriptErrors.total, 201);
  assert.equal(result.diagnostics.length, 200);
  assert.equal(result.typescriptErrors.all, '<cache>/many-errors.as-is.diagnostics.json');
  assert.equal(JSON.parse(fs.readFileSync(written, 'utf8')).length, 201);
});

test('hasModules: module-reader codes and library refusals outside the bootstrap files count, the rest does not', () => {
  const at = (code, file, message) => ({ code, file, line: 1, column: 1, message });
  // e-invoice-eu after M16 b4: every diagnostic is a library refusal inside its modules.
  const library = [
    at('NU0010', 'src/app.module.ts', '`v.parse()` is code of the package valibot: `validate` of `ConfigModule.forRoot()` would call it at startup, which is not supported'),
    at('NU0010', 'src/format/format.factory.service.ts', '`this.coreService.listFormatServices()` is code of the package @e-invoice-eu/core: calling it is not supported'),
    at('NU0010', 'src/mapping/mapping.service.ts', '`CoreMappingService` is a class of the package @e-invoice-eu/core, not of this application: `new` is supported for classes of this application only'),
    at('NU0010', 'src/invoice/invoice.controller.ts', '`ValidationError` is a class of the package ajv: `instanceof` with it is not supported'),
    at('NU0010', 'src/schema/schema.controller.ts', '`invoiceSchema` is a value of the package @e-invoice-eu/core: reading it is not supported'),
  ];
  assert.equal(hasModules({ diagnostics: library }), true);
  for (const d of library) assert.equal(hasModules({ diagnostics: [d] }), true, d.message);
  assert.equal(hasModules({ diagnostics: [at('NU0010', 'src/x.ts', '`Foo` is a class of a declaration file, not of this application: `new` is supported for classes of this application only')] }), true);
  assert.equal(hasModules({ diagnostics: [at('NU0007', 'src/a.service.ts', 'extending `X` of a package is not supported yet')] }), true);
  // Negative controls: a library refusal in an app with an NU0006, in the NU0006's file or
  // in a helper the bootstrap calls (goat-it-api never reaches its root module), version
  // refusals, other NU0010s and NU0004 are no evidence the modules were read.
  const stop = at('NU0006', 'src/main.ts', 'the bootstrap code never calls `NestFactory.create()`');
  assert.equal(hasModules({ diagnostics: [stop, { ...library[1], file: 'src/main.ts' }] }), false);
  assert.equal(hasModules({ diagnostics: [stop, at('NU0010', 'src/server/request-id.helpers.ts', '`fastifyInstance.addHook()` is code of the package fastify: calling it is not supported')] }), false);
  assert.equal(hasModules({ diagnostics: [stop, at('NU0007', 'src/a.service.ts', 'extending `X` of a package is not supported yet')] }), true);
  assert.equal(hasModules({ diagnostics: [at('NU0010', 'src/main.ts', '@nestjs/core 12.4.0 is installed; nest-ultrafast supports >=12.5.0 <13.0.0')] }), false);
  assert.equal(hasModules({ diagnostics: [at('NU0010', 'nest-cli.json', 'the compiler plugin of @nestjs/swagger is not supported: with the tsc builder it adds code that runs while classes are defined')] }), false);
  assert.equal(hasModules({ diagnostics: [at('NU0010', 'src/a.ts', '`registerAs()` of @nestjs/config at the top level of a file is not supported yet')] }), false);
  assert.equal(hasModules({ diagnostics: [at('NU0004', 'src/setup.ts', 'this call is not supported yet')] }), false);
  assert.equal(hasModules({ diagnostics: [] }), false);
});
