// The oracle of tests/fastify.rs: generated requests through the installed
// @nestjs/platform-fastify (bodies, by `inject()` into a Nest application), find-my-way
// (routes and URLs) and fast-querystring. Prints one JSON object.
//
//   node oracle.mjs <directory whose node_modules is read>

import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const root = createRequire(path.join(path.resolve(process.argv[2]), 'package.json'));
const load = (from, name) => import(pathToFileURL(from.resolve(name)));
await load(root, 'reflect-metadata');
const { Controller, HttpCode, Module, Post, Body } = await load(root, '@nestjs/common');
const { NestFactory } = await load(root, '@nestjs/core');
const { FastifyAdapter } = await load(root, '@nestjs/platform-fastify');
const adapterRequire = createRequire(root.resolve('@nestjs/platform-fastify'));
const fastifyRequire = createRequire(adapterRequire.resolve('fastify'));
const FindMyWay = fastifyRequire('find-my-way');
const { parse } = adapterRequire('fast-querystring');

// mulberry32: the same inputs in every run.
let seed = 20261227;
const random = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const below = (n) => Math.floor(random() * n);
const pick = (list) => list[below(list.length)];
const many = (max, make) => Array.from({ length: below(max + 1) }, make);

const PIECES = ['a', 'b', 'a', '&', '&', '=', '=', '+', '%20', '%', '%2', '%zz', '%26', '%3D', '%C3%A9', '%C3', '%FF', '%ED%A0%80', '%F0%9F%A6%8A', '%F4%90%80%80', '%00', 'é', '🦊', '[', ']', '__proto__', '1', '#', '?', ';', '%25'];
const queries = Array.from({ length: 4000 }, () => {
  const text = many(9, () => pick(PIECES)).join('');
  return [text, Object.entries(parse(text))];
});

const routers = Array.from({ length: 1500 }, () => {
  const LITERALS = ['a', 'ab', 'abc', 'b', 'A', 'é', 'a b', 'a%20b', '%', 'a+b', 'a;b', '~'];
  let found;
  const router = FindMyWay({
    defaultRoute: () => (found = { none: true }),
    onBadUrl: () => (found = { badUrl: true }),
    onMaxParamLength: (text) => (found = { tooLong: text }),
  });
  const routes = [];
  for (let i = 0; i < 1 + below(6); i++) {
    let names = 0;
    // One in five is the route of a static mount: `/a/b/*`, whose match is not kept.
    const mount = random() < 0.2;
    const segments = many(mount ? 2 : 4, () => (!mount && random() < 0.4 ? `:p${names++}${pick(['', 'x'])}` : pick(LITERALS.slice(0, mount ? 5 : undefined))));
    const text = '/' + [...segments, ...(mount ? ['*'] : [])].join('/');
    try {
      router.on('GET', text, {}, (_req, _res, params) => (found = { index: i, params: mount ? [] : Object.entries(params) }));
      routes.push([i, text]);
    } catch (error) {
      if (!/already declared/.test(error.message)) throw error;
    }
  }
  const SEGMENTS = [...LITERALS, '%61', '%41', 'a%2Fb', 'a%252Fb', '%25', '%2520', 'a%20b', '%C3%A9', '%C3', '%FF', '%2', '', '', '%3A', ':p', 'x'.repeat(100), 'x'.repeat(101), '%78'.repeat(100), '%2F'.repeat(101), '🦊'.repeat(50), '🦊'.repeat(51), '.', '..'];
  const finds = Array.from({ length: 12 }, () => {
    let url;
    if (random() < 0.7) {
      // Near a route: its literals kept most of the time.
      url = pick(routes)[1].split('/').map((segment, i) => (i === 0 ? '' : segment.startsWith(':') || segment === '*' || random() < 0.15 ? pick(SEGMENTS) : segment)).join('/');
    } else url = '/' + many(4, () => pick(SEGMENTS)).join('/');
    url += pick(['', '', '', '/', '?q=1&%FF', '#h', '?', '%', '%2F']);
    found = undefined;
    router.lookup({ method: 'GET', url, headers: {} }, {});
    return [url, found];
  });
  return { routes, finds };
});

class BodyController {
  echo(body) {
    return { type: typeof body, body };
  }
}
Body()(BodyController.prototype, 'echo', 0);
for (const decorate of [Post('body'), HttpCode(200)]) decorate(BodyController.prototype, 'echo', Object.getOwnPropertyDescriptor(BodyController.prototype, 'echo'));
Controller()(BodyController);
class AppModule {}
Module({ controllers: [BodyController] })(AppModule);
const app = await NestFactory.create(AppModule, new FastifyAdapter(), { logger: false });
await app.init();
await app.getHttpAdapter().getInstance().ready();

const TYPES = ['application/json', 'application/json', 'APPLICATION/Json', 'text/plain', 'application/x-www-form-urlencoded', 'text/html', 'application/', '/json', 'json', 'application /json', 'application/json ', ' application/json', 'a/b/c', 'multipart/form-data'];
const PARAMETERS = [';', ' ;', '; ', 'charset=utf-8', 'charset="utf-8"', 'a', 'a=', 'a=b', '=b', 'a="', 'a="b\\"c"', 'a="b\\\\"', 'a=b c', 'A=B', 'a = b', '\t', ',', 'a="b" c', 'a=b;a=c', 'é=1', 'a="é"'];
const JSON_PIECES = ['{', '}', '[', ']', ':', ',', '"a"', '"__proto__"', '"\\u005f_proto__"', '"constructor"', '"prototype"', '1', 'null', 'true', '-0', '1e999', '"é"', ' ', '\ufeff'];
const jsonValue = (depth) => {
  const kind = below(depth > 3 ? 4 : 8);
  if (kind === 0) return pick(['1', '-0', '1.5e3', '1e999', '0.1']);
  if (kind === 1) return pick(['null', 'true', 'false']);
  if (kind < 4) return pick(['"x"', '""', '"\\ud800"', '"é🦊"', '"__proto__"']);
  if (kind < 6) return `[${many(3, () => jsonValue(depth + 1)).join(',')}]`;
  return `{${many(3, () => `${pick(['"a"', '"b"', '"2"', '"1"', '"a"', '"__proto__"', '"constructor"', '"prototype"', '"\\u0063onstructor"'])}: ${jsonValue(depth + 1)}`).join(',')}}`;
};
const bodies = [];
for (let i = 0; i < 5000; i++) {
  const type = i % 5 === 0 ? undefined : pick(TYPES) + (random() < 0.5 ? '' : ';' + many(4, () => pick(PARAMETERS)).join(pick(['', ';', '; '])));
  const payload = Buffer.from(pick([
    () => jsonValue(0),
    () => jsonValue(0),
    () => many(7, () => pick(JSON_PIECES)).join(''),
    () => many(7, () => pick(PIECES)).join(''),
    () => '',
  ])());
  // A header line reaches both as Latin-1 text without the white space around it.
  const header = type && Buffer.from(type).toString('latin1').replace(/^[ \t]+|[ \t]+$/g, '');
  const url = random() < 0.8 ? '/body' : '/nope';
  const headers = header === undefined ? {} : { 'content-type': header };
  const answer = await app.inject({ method: 'POST', url, headers: { ...headers, 'content-length': String(payload.length) }, payload });
  bodies.push({ header: header ?? null, payload: payload.toString('base64'), found: url === '/body', status: answer.statusCode, answer: answer.payload });
}
await app.close();
const { version } = fastifyRequire('./package.json');
process.stdout.write(JSON.stringify({ version, queries, routers, bodies }));
