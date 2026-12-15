// The JWTs of difftest/cases/jwt.json, signed with the jsonwebtoken this app's @nestjs/jwt
// uses. Tokens carry fixed `iat`/`exp` claims (valid ones expire in 2100), so signing again
// gives the same text.
//
//   node difftest/apps/jwt/scripts/tokens.mjs          # check: every committed token is reproduced
//   node difftest/apps/jwt/scripts/tokens.mjs --write  # write the tokens into the cases file
//
// Each entry names the first case holding its token; `--write` replaces that case's old
// token everywhere in the file (other cases reuse it), so edit an entry, then run --write.
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const app = new URL('../', import.meta.url);
const casesFile = fileURLToPath(new URL('../../../cases/jwt.json', import.meta.url));
const nestJwt = createRequire(new URL('package.json', app)).resolve('@nestjs/jwt');
const jwt = createRequire(nestJwt)('jsonwebtoken');

// src/secrets.ts, difftest/cases/jwt.env.json (JWT_SECRET) and src/injected/secrets.service.ts.
const TOKENS = 'difftest-tokens-secret';
const OTHER = 'other-secret';
const CALL = 'call-secret';
const ENV = 'env-secret';
const PROVIDER = 'provider-secret';
const FUTURE = 4102444800; // 2100-01-01
const IAT = 1700000000;

const tokens = [
  ['verify: valid token', TOKENS, { iat: IAT, sub: 'u9', exp: FUTURE, iss: 'difftest' }],
  ['verify: expired (TokenExpiredError)', TOKENS, { iat: IAT, sub: 'u9', exp: IAT + 3600, iss: 'difftest' }],
  ['verify: not active yet (NotBeforeError)', TOKENS, { iat: IAT, sub: 'u9', nbf: FUTURE, iss: 'difftest' }],
  ['verify: bad signature', 'wrong-secret', { iat: IAT, sub: 'u9', exp: FUTURE, iss: 'difftest' }],
  ['verify: issuer of the module verifyOptions', TOKENS, { iat: IAT, sub: 'u9', exp: FUTURE, iss: 'other' }],
  // A string payload under a `typ: JWT` header: jws parses it with JSON.parse and fails.
  ["verify: a JWT payload that is no JSON is V8's SyntaxError (500)", TOKENS, '{"sub":"u9",', { header: { typ: 'JWT' } }],
  ['verify: a payload that is plain text', TOKENS, 'just text'],
  ['verify: audience matches', TOKENS, { iat: IAT, sub: 'u9', exp: FUTURE, iss: 'difftest', aud: 'web' }],
  ["verify: algorithms with the token's", TOKENS, { iat: IAT, sub: 'u9', exp: FUTURE, iss: 'difftest' }, { algorithm: 'HS384' }],
  ['verify: a secret per call (issuer undefined overrides)', OTHER, { iat: IAT, sub: 'x', exp: FUTURE }],
  ['guard: a valid token sets request.user', ENV, { iat: IAT, username: 'ann', sub: 7, exp: FUTURE }],
  ['guard: expired token', ENV, { iat: IAT, username: 'ann', sub: 7, exp: IAT + 900 }],
  ['JwtModule by itself: verify with a secret per call', CALL, { iat: IAT, id: 1, exp: FUTURE }],
  ['registerAsync inject ConfigService: verify with its secret', ENV, { sub: 'config', role: 'user', iat: IAT, exp: FUTURE }],
  ['registerAsync inject ConfigService: another secret is a 500', PROVIDER, { sub: 'config', iat: IAT, exp: FUTURE }],
  ['payload.sub and other String.prototype names present', ENV, { sub: 'u-9', big: 7, at: [1, 2], link: { href: '/x' }, anchor: null, flat: false, includes: 'yes', role: 'admin', iat: IAT, exp: FUTURE }],
  ['payload.sub and the others absent are undefined', ENV, { role: 'guest', iat: IAT, exp: FUTURE }],
  ['payload.sub a number', ENV, { sub: 42, iat: IAT, exp: FUTURE }],
];

const write = process.argv.includes('--write');
let text = readFileSync(casesFile, 'utf8');
const cases = JSON.parse(text);
let failures = 0;
for (const [name, secret, payload, options = {}] of tokens) {
  const testCase = cases.find((c) => c.name === name);
  if (!testCase) throw new Error(`no case named ${JSON.stringify(name)} in ${casesFile}`);
  const committed = JSON.stringify(testCase).match(/eyJ[\w-]*\.[\w-]*\.[\w-]*/)?.[0];
  const signed = jwt.sign(payload, secret, options);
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
