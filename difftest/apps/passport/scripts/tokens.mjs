// The JWTs of difftest/cases/passport.json, signed with the jsonwebtoken this app's
// @nestjs/jwt uses. Tokens carry fixed `iat`/`exp` claims (valid ones expire in 2100), so
// signing again gives the same text.
//
//   node difftest/apps/passport/scripts/tokens.mjs          # check: every committed token is reproduced
//   node difftest/apps/passport/scripts/tokens.mjs --write  # write the tokens into the cases file
//
// Each entry names the first case holding its token; `--write` replaces that case's old
// token everywhere in the file (other cases reuse it), so edit an entry, then run --write.
import { createHmac } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const app = new URL('../', import.meta.url);
const casesFile = fileURLToPath(new URL('../../../cases/passport.json', import.meta.url));
const nestJwt = createRequire(new URL('package.json', app)).resolve('@nestjs/jwt');
const jwt = createRequire(nestJwt)('jsonwebtoken');

// difftest/cases/passport.env.json (JwtStrategy, ExtractStrategy) and src/auth/lenient.strategy.ts.
const ENV = 'passport-env-secret';
const LENIENT = 'lenient-secret';
const FUTURE = 4102444800; // 2100-01-01
const IAT = 1797319200;

const tokens = [
  ['jwt: a valid token sets req.user', ENV, { exp: FUTURE, sub: 'u1', username: 'ann', roles: ['admin'], iat: IAT }],
  ['jwt: an expired token (401)', ENV, { sub: 'u1', iat: 1600000000, exp: 1600000600 }],
  ['jwt: a token of another secret (401)', 'another-secret', { exp: FUTURE, sub: 'u1', iat: IAT }],
  ['jwt: validate throws UnauthorizedException(message)', ENV, { exp: FUTURE, sub: 'blocked', iat: IAT }],
  ['jwt: validate throws ForbiddenException (403)', ENV, { exp: FUTURE, sub: 'forbidden', iat: IAT }],
  ['jwt: validate returns null (401)', ENV, { exp: FUTURE, sub: 'nobody', iat: IAT }],
  ['jwt: validate returns [user, info]', ENV, { exp: FUTURE, sub: 'pair', iat: IAT }],
  ['jwt: a token that is not active yet (401)', ENV, { sub: 'u1', exp: FUTURE, nbf: FUTURE - 10, iat: IAT }],
  ['jwt: an HS512 token passes the default algorithms', ENV, { exp: FUTURE, sub: 'u512', iat: IAT }, { algorithm: 'HS512' }],
  // A string payload under a `typ: JWT` header: jws parses it with JSON.parse and fails.
  ['jwt: a payload that is not JSON (401)', ENV, 'not json', { header: { typ: 'JWT' } }],
  ['jwt: an unsigned token (401)', null, { sub: 'u1', exp: FUTURE }, { algorithm: 'none', noTimestamp: true }],
  ['jwt: a token without exp', ENV, { sub: 'noexp', iat: IAT }],
  ['jwt: a numeric sub', ENV, { exp: FUTURE, sub: 42, iat: IAT }],
  ['named strategy: an expired token passes ignoreExpiration', LENIENT, { sub: 'old', iss: 'passport-difftest', iat: 1600000000, exp: 1600000600 }],
  ['named strategy: the issuer must match (401)', LENIENT, { exp: FUTURE, sub: 'x', iss: 'someone-else', iat: IAT }],
  ['named strategy: no issuer (401)', LENIENT, { exp: FUTURE, sub: 'x', iat: IAT }],
  ['named strategy: algorithms HS256 refuses HS384 (401)', LENIENT, { exp: FUTURE, sub: 'x', iss: 'passport-difftest', iat: IAT }, { algorithm: 'HS384' }],
  ['subclass canActivate + super: valid token', ENV, { exp: FUTURE, sub: 'u1', username: 'ann', iat: IAT }],
  ['extractors: a header', ENV, { exp: FUTURE, sub: 'x1', iat: IAT }],
  // Payloads and headers that make jsonwebtoken throw past its callback, or not.
  ["thrown: a JSON null payload (jsonwebtoken throws at payload.nbf: 500)", ENV, 'null', { header: { typ: 'JWT' } }],
  ["thrown: a JSON null payload, named strategy with ignoreExpiration and issuer (500)", LENIENT, 'null', { header: { typ: 'JWT' } }],
  ["thrown: a header alg that is no string passes string algorithms, then header.alg.startsWith throws (500)", ENV, null, { raw: { header: { alg: 256, typ: 'JWT' }, payload: '{"sub":"x"}' } }],
  ["callback: string algorithms find HS2 in HS256, jwa rejects it inside jws.verify's try (401)", ENV, null, { raw: { header: { alg: 'HS2', typ: 'JWT' }, payload: '{"sub":"x"}' } }],
  ["callback: string algorithms do not find null in HS256 (401)", ENV, null, { raw: { header: { alg: null, typ: 'JWT' }, payload: '{"sub":"x"}' } }],
  ["callback: string algorithms accept HS256", ENV, { exp: FUTURE, sub: 'str-alg', iat: IAT }, {}],
  ["callback: string algorithms reject HS384 (401)", ENV, { exp: FUTURE, sub: 'str-alg', iat: IAT }, { algorithm: 'HS384' }],
  ["callback: a JSON number payload reaches validate", ENV, '5', { header: { typ: 'JWT' } }],
  ["callback: a JSON 0 payload reaches validate", ENV, '0', { header: { typ: 'JWT' } }],
  ["callback: a JSON false payload reaches validate", ENV, 'false', { header: { typ: 'JWT' } }],
  ["callback: a JSON array payload reaches validate", ENV, '[1,"two"]', { header: { typ: 'JWT' } }],
  ["callback: a JSON string payload reaches validate", ENV, '"str"', { header: { typ: 'JWT' } }],
  ["callback: a JSON string holding an object is parsed again by decode", ENV, '"{\\"sub\\":\\"inner\\"}"', { header: { typ: 'JWT' } }],
  ["callback: null without typ JWT stays the text null", ENV, 'null', {}],
];

/**
 * A token jsonwebtoken's `sign()` refuses to write (a header `alg` that is no algorithm),
 * signed by hand with HS256: `{ header, payload }` (the payload as text).
 */
function rawToken({ header, payload }, secret) {
  const part = (text) => Buffer.from(text).toString('base64url');
  const input = `${part(JSON.stringify(header))}.${part(payload)}`;
  return `${input}.${createHmac('sha256', secret).update(input).digest('base64url')}`;
}

const write = process.argv.includes('--write');
let text = readFileSync(casesFile, 'utf8');
const cases = JSON.parse(text);
let failures = 0;
for (const [name, secret, payload, options = {}] of tokens) {
  const testCase = cases.find((c) => c.name === name);
  if (!testCase) throw new Error(`no case named ${JSON.stringify(name)} in ${casesFile}`);
  const committed = JSON.stringify(testCase).match(/eyJ[\w-]*\.[\w-]*\.[\w-]*/)?.[0];
  const signed = options.raw ? rawToken(options.raw, secret) : jwt.sign(payload, secret, options);
  if (signed === committed) continue;
  if (write && committed) text = text.split(committed).join(signed);
  else {
    failures++;
    console.log(`differs: ${name}`);
  }
}
if (write) writeFileSync(casesFile, text);
console.log(failures ? `${failures} of ${tokens.length} tokens differ` : `${tokens.length} tokens ${write ? 'written' : 'reproduced'}`);
process.exitCode = failures ? 1 : 0;
