// Tests of the difftest's JWT comparison (`compareJwt` in difftest/lib.mjs), including
// the negative controls: a changed claim, a different `exp - iat`, a token another
// secret signed, an `iat` outside the request's seconds, a changed header, a missing
// token and a stale ETag must each be a difference.
//
//   node --test difftest/jwt.test.mjs

import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import test from 'node:test';

import { compare, compareJwt } from './lib.mjs';

const SECRET = 'test-secret';
const NOW = 1_800_000_000;

function token(claims, { secret = SECRET, header = { alg: 'HS256', typ: 'JWT' } } = {}) {
  const secured = `${Buffer.from(JSON.stringify(header)).toString('base64url')}.${Buffer.from(JSON.stringify(claims)).toString('base64url')}`;
  return `${secured}.${crypto.createHmac('sha256', secret).update(secured).digest('base64url')}`;
}

function response(body, { window = [NOW * 1000, NOW * 1000 + 1500], etag = true } = {}) {
  const buffer = Buffer.from(body);
  const headers = new Map([['content-type', 'application/json; charset=utf-8'], ['content-length', String(buffer.length)]]);
  if (etag) headers.set('etag', `W/"${buffer.length.toString(16)}-${crypto.createHash('sha1').update(buffer).digest('base64').substring(0, 27)}"`);
  return { status: 200, headers, body: buffer, window };
}

function differences(expectedBody, actualBody, options = {}) {
  const testCase = { name: 't', jwt: { secret: SECRET } };
  const jwt = compareJwt(testCase, response(expectedBody, options.expected), response(actualBody, options.actual));
  return [...jwt.differences, ...compare(jwt.expected, jwt.actual)];
}

const body = (t) => JSON.stringify({ token: t });

test('tokens signed one second apart compare equal', () => {
  const a = token({ sub: 'u1', iat: NOW, exp: NOW + 3600 });
  const b = token({ sub: 'u1', iat: NOW + 1, exp: NOW + 3601 });
  assert.deepEqual(differences(body(a), body(b)), []);
});

test('a changed claim is a difference', () => {
  const a = token({ sub: 'u1', iat: NOW, exp: NOW + 3600 });
  const b = token({ sub: 'u2', iat: NOW, exp: NOW + 3600 });
  assert.match(differences(body(a), body(b)).join('\n'), /claim sub: nest "u1", nest-ultrafast "u2"/);
});

test('a different exp - iat is a difference', () => {
  const a = token({ sub: 'u1', iat: NOW, exp: NOW + 3600 });
  const b = token({ sub: 'u1', iat: NOW, exp: NOW + 3599 });
  assert.match(differences(body(a), body(b)).join('\n'), /exp - iat: nest 3600, nest-ultrafast 3599/);
});

test('claims in another order are a difference', () => {
  const a = token({ sub: 'u1', iat: NOW, exp: NOW + 60 });
  const b = token({ iat: NOW, sub: 'u1', exp: NOW + 60 });
  assert.match(differences(body(a), body(b)).join('\n'), /claims in order/);
});

test('a token the case secret does not verify is a difference', () => {
  const a = token({ sub: 'u1', iat: NOW });
  const b = token({ sub: 'u1', iat: NOW }, { secret: 'other' });
  assert.match(differences(body(a), body(b)).join('\n'), /nest-ultrafast's .*signature does not verify/);
});

test('an iat outside the request is a difference', () => {
  const a = token({ sub: 'u1', iat: NOW });
  const b = token({ sub: 'u1', iat: NOW - 5 });
  assert.match(differences(body(a), body(b)).join('\n'), /iat 1799999995 is not a second between/);
});

test('another header is a difference', () => {
  const a = token({ sub: 'u1', iat: NOW });
  const b = token({ sub: 'u1', iat: NOW }, { header: { alg: 'HS256', typ: 'JWT', kid: 'k' } });
  assert.match(differences(body(a), body(b)).join('\n'), /header:/);
});

test('a missing token and text around the tokens are compared', () => {
  const a = token({ sub: 'u1', iat: NOW });
  assert.match(differences(body(a), body('none')).join('\n'), /nest answered 1 token\(s\), nest-ultrafast 0/);
  assert.match(differences(JSON.stringify({ token: a, n: 1 }), JSON.stringify({ token: a, n: 2 })).join('\n'), /body:/);
});

test('an ETag that is not the one of its own body is a difference', () => {
  const a = token({ sub: 'u1', iat: NOW });
  const b = token({ sub: 'u1', iat: NOW + 1 });
  const testCase = { name: 't', jwt: { secret: SECRET } };
  const stale = response(body(b));
  stale.headers.set('etag', response(body(a)).headers.get('etag'));
  const jwt = compareJwt(testCase, response(body(a)), stale);
  assert.match(compare(jwt.expected, jwt.actual).join('\n'), /header etag/);
});
