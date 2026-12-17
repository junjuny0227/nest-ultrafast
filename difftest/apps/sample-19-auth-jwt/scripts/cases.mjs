// The cases of difftest/cases/sample-19-auth-jwt.json, with the JWTs signed by the
// jsonwebtoken @nestjs/jwt uses and the sample's secret (src/auth/constants.ts). Tokens
// carry fixed `iat`/`exp` claims (valid ones expire in 2100), so writing again gives the
// same file.
//
//   node difftest/apps/sample-19-auth-jwt/scripts/cases.mjs          # check the committed cases
//   node difftest/apps/sample-19-auth-jwt/scripts/cases.mjs --write  # write them
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const casesFile = fileURLToPath(new URL('../../../cases/sample-19-auth-jwt.json', import.meta.url));
const nestJwt = createRequire(import.meta.url).resolve('@nestjs/jwt');
const jwt = createRequire(nestJwt)('jsonwebtoken');

const SECRET = 'DO NOT USE THIS VALUE. INSTEAD, CREATE A COMPLEX SECRET AND KEEP IT SAFE OUTSIDE OF THE SOURCE CODE.';
const IAT = 1700000000;
const FUTURE = 4102444800; // 2100-01-01
const sign = (payload, secret = SECRET, options = {}) => jwt.sign(payload, secret, typeof payload === 'string' ? options : { noTimestamp: true, ...options });
const valid = sign({ username: 'john', sub: 1, iat: IAT, exp: FUTURE });
const json = { 'content-type': 'application/json' };
const auth = (value) => ({ authorization: value });

const cases = [
  { name: 'login: john with his password: 200 and a token (60 s)', method: 'POST', path: '/auth/login', headers: json, body: '{"username":"john","password":"changeme"}', jwt: { secret: SECRET } },
  { name: 'login: maria', method: 'POST', path: '/auth/login', headers: json, body: '{"username":"maria","password":"guess"}', jwt: { secret: SECRET } },
  { name: 'login: a wrong password is 401', method: 'POST', path: '/auth/login', headers: json, body: '{"username":"john","password":"guess"}' },
  { name: 'login: an unknown user is 401', method: 'POST', path: '/auth/login', headers: json, body: '{"username":"nobody","password":"x"}' },
  { name: 'login: no body is 401 (signInDto is {})', method: 'POST', path: '/auth/login' },
  { name: 'login: a urlencoded body', method: 'POST', path: '/auth/login', headers: { 'content-type': 'application/x-www-form-urlencoded' }, body: 'username=maria&password=guess', jwt: { secret: SECRET } },
  { name: 'profile: no Authorization header is 401 (the global guard)', method: 'GET', path: '/auth/profile' },
  { name: 'profile: a valid Bearer token: request.user is its payload', method: 'GET', path: '/auth/profile', headers: auth(`Bearer ${valid}`) },
  { name: 'profile: Basic is no Bearer: 401', method: 'GET', path: '/auth/profile', headers: auth('Basic am9objpjaGFuZ2VtZQ==') },
  { name: 'profile: lower-case bearer: 401', method: 'GET', path: '/auth/profile', headers: auth(`bearer ${valid}`) },
  { name: 'profile: Bearer without a token: 401', method: 'GET', path: '/auth/profile', headers: auth('Bearer') },
  { name: 'profile: two spaces: the token is the empty string: 401', method: 'GET', path: '/auth/profile', headers: auth(`Bearer  ${valid}`) },
  { name: 'profile: a third part after the token is ignored', method: 'GET', path: '/auth/profile', headers: auth(`Bearer ${valid} extra`) },
  { name: 'profile: an empty Authorization header: 401', method: 'GET', path: '/auth/profile', headers: auth('') },
  { name: 'profile: not a JWT: 401', method: 'GET', path: '/auth/profile', headers: auth('Bearer not.a.token') },
  { name: 'profile: another secret: 401', method: 'GET', path: '/auth/profile', headers: auth(`Bearer ${sign({ username: 'john', sub: 1, iat: IAT, exp: FUTURE }, 'other-secret')}`) },
  { name: 'profile: expired: 401', method: 'GET', path: '/auth/profile', headers: auth(`Bearer ${sign({ username: 'john', sub: 1, iat: IAT, exp: IAT + 60 })}`) },
  { name: 'profile: not active yet: 401', method: 'GET', path: '/auth/profile', headers: auth(`Bearer ${sign({ username: 'john', sub: 1, iat: IAT, nbf: FUTURE })}`) },
  { name: 'profile: a token without exp is accepted', method: 'GET', path: '/auth/profile', headers: auth(`Bearer ${sign({ username: 'maria', sub: 2, iat: IAT })}`) },
  { name: 'profile: HS512 is accepted (no algorithms option)', method: 'GET', path: '/auth/profile', headers: auth(`Bearer ${sign({ username: 'john', sub: 1, iat: IAT, exp: FUTURE }, SECRET, { algorithm: 'HS512' })}`) },
  { name: 'profile: a string payload becomes request.user', method: 'GET', path: '/auth/profile', headers: auth(`Bearer ${sign('just text')}`) },
  { name: 'login is @Public(): a bad token does not matter', method: 'POST', path: '/auth/login', headers: { ...json, authorization: 'Bearer nope' }, body: '{"username":"john","password":"changeme"}', jwt: { secret: SECRET } },
  { name: 'an unknown route is 404 (no guard)', method: 'GET', path: '/auth/nope' },
  { name: 'GET /auth/login: 404', method: 'GET', path: '/auth/login' },
];

const text = `${JSON.stringify(cases, null, 1)}\n`;
if (process.argv.includes('--write')) {
  writeFileSync(casesFile, text);
  console.log(`wrote ${cases.length} cases`);
} else {
  const same = readFileSync(casesFile, 'utf8') === text;
  console.log(same ? `ok: ${cases.length} cases reproduced` : 'DIFFERENT: run with --write');
  process.exitCode = same ? 0 : 1;
}
