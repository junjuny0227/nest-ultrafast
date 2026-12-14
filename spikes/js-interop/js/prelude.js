// Evaluated by every embedded engine before the bundle. The engines provide ECMAScript
// only; this installs the few host functions the bundle needs, each implemented in Rust:
//   __host_random(n)            -> array of n random bytes (for crypto.getRandomValues)
//   __host_set_header(name, v)  -> writes a header of the current response (Rust side)
//   __host_get_header(name)     -> reads it back (undefined when absent)
//   __host_remove_header(name)  -> removes it
// What the engine itself provides, read before anything below is installed (measure.mjs
// reports it through spike.engineGlobals()).
globalThis.__engineGlobals = Object.fromEntries(
  ['setTimeout', 'setInterval', 'setImmediate', 'queueMicrotask', 'structuredClone', 'TextEncoder',
    'TextDecoder', 'URL', 'URLSearchParams', 'AbortController', 'EventTarget', 'fetch', 'crypto',
    'performance', 'console', 'atob', 'btoa', 'Intl', 'WebAssembly', 'WeakRef', 'process', 'Buffer',
    'require', 'global'].map((name) => [name, typeof globalThis[name]]),
);

globalThis.crypto = {
  getRandomValues(array) {
    const bytes = __host_random(array.length);
    for (let i = 0; i < array.length; i++) array[i] = bytes[i];
    return array;
  },
};

// No engine has timers (they are a host API). bcryptjs and the `process` shim reference
// setTimeout at load time and use it as a "next tick". The spike runs them as microtasks,
// ignoring the delay: enough for the packages here, NOT Node's timer semantics.
globalThis.setTimeout = function (fn, _ms, ...args) {
  Promise.resolve().then(() => fn(...args));
  return 0;
};
globalThis.clearTimeout = function () {};

// TextEncoder/TextDecoder are Web APIs, not ECMAScript: zod and jose construct them at
// load time. UTF-8 only.
if (typeof globalThis.TextEncoder !== 'function') {
  globalThis.TextEncoder = class TextEncoder {
    get encoding() { return 'utf-8'; }
    encode(input = '') {
      const s = String(input);
      const out = [];
      for (let i = 0; i < s.length; i++) {
        let c = s.charCodeAt(i);
        if (c >= 0xd800 && c <= 0xdbff && i + 1 < s.length) {
          const d = s.charCodeAt(i + 1);
          if (d >= 0xdc00 && d <= 0xdfff) { c = 0x10000 + ((c - 0xd800) << 10) + (d - 0xdc00); i++; }
          else c = 0xfffd;
        } else if (c >= 0xd800 && c <= 0xdfff) c = 0xfffd;
        if (c < 0x80) out.push(c);
        else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
        else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
        else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
      }
      return new Uint8Array(out);
    }
  };
}
if (typeof globalThis.TextDecoder !== 'function') {
  globalThis.TextDecoder = class TextDecoder {
    get encoding() { return 'utf-8'; }
    decode(input) {
      if (input === undefined) return '';
      const b = input instanceof Uint8Array ? input : new Uint8Array(input.buffer ?? input, input.byteOffset ?? 0, input.byteLength);
      let s = '';
      for (let i = 0; i < b.length; ) {
        const c = b[i++];
        let cp;
        if (c < 0x80) cp = c;
        else if (c >= 0xc2 && c < 0xe0 && i < b.length) cp = ((c & 31) << 6) | (b[i++] & 63);
        else if (c >= 0xe0 && c < 0xf0 && i + 1 < b.length) { cp = ((c & 15) << 12) | ((b[i] & 63) << 6) | (b[i + 1] & 63); i += 2; }
        else if (c >= 0xf0 && c < 0xf5 && i + 2 < b.length) { cp = ((c & 7) << 18) | ((b[i] & 63) << 12) | ((b[i + 1] & 63) << 6) | (b[i + 2] & 63); i += 3; }
        else cp = 0xfffd;
        s += String.fromCodePoint(cp);
      }
      return s;
    }
  };
}

// The response object helmet writes to: every call crosses into Rust.
globalThis.__makeRes = function () {
  return {
    setHeader(name, value) { __host_set_header(String(name), String(value)); },
    getHeader(name) { return __host_get_header(String(name)); },
    removeHeader(name) { __host_remove_header(String(name)); },
  };
};
