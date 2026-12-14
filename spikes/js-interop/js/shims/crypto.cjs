// The part of Node's `crypto` the spike's packages reach, written over pure-JS npm
// implementations. Embedded engines have no `crypto` module: every Node built-in a package
// requires has to be supplied like this, by a shim or by the host.
//
// jsonwebtoken 9 needs KeyObject/createSecretKey (it wraps every secret in one) and
// createHmac that accepts a KeyObject; createPrivateKey/createPublicKey must exist and throw
// for a plain secret (that is how jsonwebtoken tells a secret from a key). Asymmetric keys
// (RS*/ES*/PS*) are not available here.
const createHash = require('create-hash');
const createHmacImpl = require('create-hmac');
const randomBytes = require('randombytes');
const { Buffer } = require('buffer');

class KeyObject {
  constructor(type, key) {
    this.type = type;
    this._key = key;
  }
  get symmetricKeySize() {
    return this._key.length;
  }
  export() {
    return Buffer.from(this._key);
  }
}

function createSecretKey(key, encoding) {
  return new KeyObject('secret', typeof key === 'string' ? Buffer.from(key, encoding) : Buffer.from(key));
}

function unsupported(name) {
  return function () {
    throw new Error(`crypto.${name} is not available in this engine`);
  };
}

// With SPIKE_HOST_CRYPTO=1 the host provides __host_hmac (Rust), otherwise sha.js computes
// the HMAC in JavaScript.
function createHmac(algorithm, key) {
  const k = key instanceof KeyObject ? key.export() : key;
  if (typeof globalThis.__host_hmac !== 'function') return createHmacImpl(algorithm, k);
  const keyHex = Buffer.from(k).toString('hex');
  const chunks = [];
  const hmac = {
    update(data, encoding) {
      chunks.push(typeof data === 'string' ? Buffer.from(data, encoding) : Buffer.from(data));
      return hmac;
    },
    digest(encoding) {
      const hex = globalThis.__host_hmac(String(algorithm).toLowerCase(), keyHex, Buffer.concat(chunks).toString('hex'));
      if (hex === '') throw new Error(`Invalid digest: ${algorithm}`);
      const out = Buffer.from(hex, 'hex');
      return encoding ? out.toString(encoding) : out;
    },
  };
  return hmac;
}

function timingSafeEqual(a, b) {
  if (a.length !== b.length) throw new RangeError('Input buffers must have the same byte length');
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a[i] ^ b[i];
  return diff === 0;
}

function randomFillSync(buffer) {
  return globalThis.crypto.getRandomValues(buffer);
}

module.exports = {
  createHash,
  createHmac,
  randomBytes,
  randomFillSync,
  getRandomValues: (array) => globalThis.crypto.getRandomValues(array),
  timingSafeEqual,
  KeyObject,
  createSecretKey,
  createPrivateKey: unsupported('createPrivateKey'),
  createPublicKey: unsupported('createPublicKey'),
  createSign: unsupported('createSign'),
  createVerify: unsupported('createVerify'),
  webcrypto: globalThis.crypto,
};
