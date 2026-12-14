// What the spike's host (Rust, or Node for the reference run) calls. Every function takes
// and returns plain values (strings, numbers, booleans, arrays, objects), so the same
// calls run unchanged under Node (unbundled, real Node built-ins) and inside each embedded
// engine (bundled by build.mjs, Node built-ins replaced by the shims in shims/).
import { z } from 'zod';
import { v4 as uuidv4, v5 as uuidv5, validate as uuidValidate, version as uuidVersion } from 'uuid';
import bcrypt from 'bcryptjs';
import jwt from 'jsonwebtoken';
import * as jose from 'jose';
import helmet from 'helmet';

const NAMESPACE = '6ba7b811-9dad-11d1-80b4-00c04fd430c8'; // the URL namespace of RFC 9562
const SECRET = 'spike-secret-0123456789abcdef';
const IAT = 1765000000;

const User = z.object({
  name: z.string().min(2).max(40),
  email: z.email(),
  age: z.number().int().min(0).max(150).optional(),
  tags: z.array(z.string().min(1)).max(3).default([]),
});

const helmetMiddleware = helmet();

// The response object helmet writes to. A host that bridges a real response defines
// globalThis.__makeRes (the engines' prelude does: every call goes to Rust); otherwise
// the headers are recorded here.
function makeRes() {
  if (typeof globalThis.__makeRes === 'function') return globalThis.__makeRes();
  const headers = new Map();
  return {
    setHeader(name, value) { headers.set(name.toLowerCase(), [name, String(value)]); },
    getHeader(name) { const h = headers.get(name.toLowerCase()); return h ? h[1] : undefined; },
    removeHeader(name) { headers.delete(name.toLowerCase()); },
    __headers: () => [...headers.values()],
  };
}

export const spike = {
  echo: (value) => value,
  engineGlobals: () => globalThis.__engineGlobals ?? null,

  zodParse(input) {
    const r = User.safeParse(input);
    return r.success ? { ok: true, data: r.data } : { ok: false, issues: r.error.issues };
  },

  uuidV5: (name) => uuidv5(name, NAMESPACE),
  uuidValidate: (s) => ({ valid: uuidValidate(s), version: uuidValidate(s) ? uuidVersion(s) : null }),
  uuidV4Shape() {
    const id = uuidv4();
    return { length: id.length, valid: uuidValidate(id), version: uuidVersion(id) };
  },

  bcryptHash: (password, salt) => bcrypt.hashSync(password, salt),
  bcryptCompare: (password, hash) => bcrypt.compareSync(password, hash),
  bcryptRoundTrip(password, rounds) {
    const hash = bcrypt.hashSync(password, bcrypt.genSaltSync(rounds));
    return { prefix: hash.slice(0, 7), length: hash.length, matches: bcrypt.compareSync(password, hash) };
  },

  jwtSign: (payload, options) => jwt.sign({ iat: IAT, ...payload }, SECRET, { algorithm: 'HS256', ...options }),
  jwtVerify(token, clockTimestamp) {
    try {
      return { ok: true, payload: jwt.verify(token, SECRET, { algorithms: ['HS256'], clockTimestamp }) };
    } catch (e) {
      return { ok: false, name: e.name, message: e.message };
    }
  },
  jwtSignVerify(payload, options, clockTimestamp) {
    const token = spike.jwtSign(payload, options);
    return { token, verified: spike.jwtVerify(token, clockTimestamp) };
  },
  jwtDecode: (token) => jwt.decode(token, { complete: true }),

  async joseSign(payload) {
    const key = new TextEncoder().encode(SECRET);
    const token = await new jose.SignJWT(payload).setProtectedHeader({ alg: 'HS256' }).setIssuedAt(IAT).sign(key);
    const { payload: back } = await jose.jwtVerify(token, key, { currentDate: new Date(IAT * 1000) });
    return { token, payload: back };
  },

  // helmet() as Express middleware: it sets headers on the response and calls next().
  helmet(req) {
    const res = makeRes();
    let nextCalled = 0;
    let nextError = null;
    helmetMiddleware({ method: 'GET', url: '/', headers: {}, ...req }, res, (err) => {
      nextCalled += 1;
      if (err) nextError = String(err);
    });
    return { nextCalled, nextError, headers: res.__headers ? res.__headers() : null };
  },

  // The two routes of the throughput test, in the shape Nest answers them.
  createUser(body) {
    const r = User.safeParse(body);
    if (!r.success) {
      return {
        status: 400,
        body: {
          message: r.error.issues.map((i) => `${i.path.join('.') || '(root)'}: ${i.message}`),
          error: 'Bad Request',
          statusCode: 400,
        },
      };
    }
    return { status: 201, body: { id: uuidv5(r.data.email, NAMESPACE), ...r.data } };
  },
  token(sub) {
    return { status: 200, body: { token: jwt.sign({ sub, scope: 'read', iat: IAT }, SECRET, { algorithm: 'HS256', expiresIn: '1h' }) } };
  },
};

globalThis.spike = spike;
