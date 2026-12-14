// @nestjs/cache-manager: `CacheModule.register(options)`, `CacheInterceptor`, the
// `CACHE_MANAGER` cache, and the `@CacheTTL()`/`@CacheKey()` metadata.
//
// `register()` without `stores` makes cache-manager's own in-memory Keyv store, which
// the runtime reproduces (crates/nest-ultrafast-runtime/src/packages/cache_manager).
// Its options are read here as literals; anything that would need another store, a
// function or an option whose effect is not reproduced fails the build, naming it.

import { Problem, literal, objectEntries } from './values.mjs';

const CACHE_METHODS = ['get', 'set', 'del', 'clear'];

export default {
  specifier: '@nestjs/cache-manager',
  versions: ['>=12.0.5 <13.0.0'],
  // The package creates its cache with cache-manager's `createCache()`, which stores
  // entries in a Keyv instance (keyv decides expiry and stores values by reference).
  runtime: [['cache-manager', '>=7.2.9 <8.0.0'], ['keyv', '>=5.6.0 <6.0.0']],
  help: 'nest-ultrafast reads `CacheModule.register()` with literal options `ttl` (milliseconds) and `isGlobal`, `CacheInterceptor` by class, `@CacheTTL(ms)` and `@CacheKey(key)` with literals, and `get`, `set`, `del` and `clear` of the `CACHE_MANAGER` cache',
  modules: {
    CacheModule: { register: readRegister },
  },
  injectables: {
    // `@Inject(CACHE_MANAGER) cache: Cache` (CACHE_MANAGER is a string token) or
    // `cache: Cache` (an alias of it).
    Cache: { methods: CACHE_METHODS },
  },
  enhancers: { CacheInterceptor: 'interceptor' },
  decorators: {
    CacheTTL: { metadata: (context, args, node) => readMetadata(context, args, node, 'CacheTTL', 'cache_module:cache_ttl', 'number') },
    CacheKey: { metadata: (context, args, node) => readMetadata(context, args, node, 'CacheKey', 'cache_module:cache_key', 'string') },
  },
};

/** `CacheModule.register(options = {})` */
function readRegister({ project, report }, call) {
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`CacheModule.register()` takes one options object');
  const out = {};
  if (!arg) return out;
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`CacheModule.register()\` ${entries.message}`);
    return null;
  }
  for (const { key, keyNode, node } of entries) {
    if (key === 'ttl' || key === 'isGlobal') {
      const v = literal(project, node);
      if (v instanceof Problem) {
        report(v.node, `\`${key}\`: ${v.message}`);
      } else if (v === undefined) {
        // `{ ttl: undefined }` is no option.
      } else if (key === 'ttl' && (typeof v !== 'number' || !Number.isFinite(v))) {
        report(node, '`ttl` must be a number of milliseconds here');
      } else if (key === 'isGlobal' && typeof v !== 'boolean') {
        report(node, '`isGlobal` must be `true` or `false` here');
      } else {
        out[key] = v;
      }
    } else if (key === 'stores') {
      report(keyNode, '`stores` is not supported yet: nest-ultrafast reproduces the in-memory store of `register()` without stores');
    } else {
      report(keyNode, `\`${key}\` is not an option of \`CacheModule.register()\` that nest-ultrafast supports`);
    }
  }
  return out;
}

/** `@CacheTTL(ms)` or `@CacheKey(key)`: `SetMetadata(key, value)` with a literal. */
function readMetadata({ project, report }, args, node, name, key, type) {
  if (args.length !== 1) {
    report(node, `\`@${name}()\` takes one ${type === 'number' ? 'number of milliseconds' : 'string'} here`);
    return null;
  }
  const value = literal(project, args[0]);
  if (value instanceof Problem) {
    report(value.node, `\`@${name}()\`: ${value.message}`);
    return null;
  }
  if (typeof value !== type || (type === 'number' && !Number.isFinite(value))) {
    report(args[0], `\`@${name}()\` takes a ${type === 'number' ? 'number of milliseconds' : 'string'} here (a factory function is not supported yet)`);
    return null;
  }
  return { key, value };
}
