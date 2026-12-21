// @nestjs/serve-static: `ServeStaticModule.forRoot(...options)` on Express.
//
// Reads each options object at build time. What the runtime reproduces
// (crates/nest-ultrafast-runtime/src/packages/serve_static) is accepted, as literals;
// everything else fails the build with a diagnostic naming the option.

import { FsPathValue, Problem, fsPath, literal, objectEntries } from './values.mjs';

const BOOLEAN_STATIC_OPTIONS = ['fallthrough', 'redirect', 'acceptRanges', 'cacheControl', 'etag', 'immutable', 'lastModified'];
const PLAIN_PATH = /^(?:\/[A-Za-z0-9._~-]+)+$/;

export default {
  specifier: '@nestjs/serve-static',
  versions: ['>=12.1.1 <13.0.0'],
  // ExpressLoader loads `express` from the package; `express.static` is serve-static
  // over send, whose Content-Type comes from mime-types and mime-db. mime-types and
  // mime-db stay exact: the runtime's Content-Type table is generated from them, and a
  // newer mime-db changes types the difftest never requests
  // (docs/architecture.md#version-policy).
  runtime: [
    ['express', '>=5.2.1 <6.0.0'],
    ['serve-static', '>=2.2.1 <3.0.0'],
    ['send', '>=1.2.1 <2.0.0'],
    ['mime-types', '3.0.2'],
    ['mime-db', '1.54.0'],
  ],
  help: 'nest-ultrafast reads `ServeStaticModule.forRoot()` options that are literals: `rootPath` (a string, or a path built with `join`/`resolve`/`dirname` from `__dirname`, `import.meta.url` or `process.cwd()`), `serveRoot`, `useGlobalPrefix`, `exclude` (paths) and `serveStaticOptions` (`fallthrough`, `redirect`, `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge` in milliseconds, `immutable`, `acceptRanges`)',
  modules: {
    ServeStaticModule: { forRoot: readForRoot },
  },
};

/** `forRoot(...options)`: one options object per argument. */
function readForRoot(context, call) {
  const all = [];
  for (const arg of call.arguments) {
    const options = readOptions(context, arg);
    if (options) all.push(options);
  }
  return all;
}

function readOptions({ project, report }, node) {
  const entries = objectEntries(project, node);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`ServeStaticModule.forRoot()\` ${entries.message}`);
    return null;
  }
  const out = {};
  const value = (entry, label) => {
    const v = literal(project, entry.node);
    if (v instanceof Problem) {
      report(v.node, `\`${label}\`: ${v.message}`);
      return Problem;
    }
    return v;
  };
  for (const entry of entries) {
    const { key, keyNode } = entry;
    switch (key) {
      case 'rootPath': {
        const v = value(entry, key);
        if (v === Problem || v === undefined) break;
        if (!(typeof v === 'string' || v instanceof FsPathValue) || v === '') {
          report(entry.node, '`rootPath` must be a non-empty string or path here');
          break;
        }
        out.rootPath = fsPath(project, v);
        break;
      }
      case 'serveRoot': {
        const v = value(entry, key);
        if (v === Problem || v === undefined || v === '') break;
        if (typeof v !== 'string' || !PLAIN_PATH.test(v)) {
          report(entry.node, '`serveRoot` must be a plain path such as `\'/assets\'` here (no trailing slash or path-to-regexp syntax)');
          break;
        }
        out.serveRoot = v;
        break;
      }
      case 'useGlobalPrefix': {
        const v = value(entry, key);
        if (v === Problem || v === undefined) break;
        if (typeof v !== 'boolean') report(entry.node, '`useGlobalPrefix` must be `true` or `false` here');
        else out.useGlobalPrefix = v;
        break;
      }
      case 'exclude': {
        const v = value(entry, key);
        if (v === Problem || v === undefined) break;
        if (!Array.isArray(v) || v.some((p) => typeof p !== 'string')) {
          report(entry.node, '`exclude` must be an array of path strings here');
          break;
        }
        out.exclude = v;
        break;
      }
      case 'serveStaticOptions': {
        const nested = readStaticOptions({ project, report }, entry.node);
        if (nested) out.serveStaticOptions = nested;
        break;
      }
      case 'renderPath':
        report(keyNode, '`renderPath` is not supported yet: the fallback serves every path (`{*any}`)');
        break;
      case 'transformIndexHtml':
        report(keyNode, '`transformIndexHtml` is not supported yet');
        break;
      default:
        report(keyNode, `\`${key}\` is not an option of \`ServeStaticModule.forRoot()\` that nest-ultrafast supports`);
    }
  }
  return out;
}

export function readStaticOptions({ project, report }, node, { skip = [], label: prefix = 'serveStaticOptions' } = {}) {
  const entries = objectEntries(project, node);
  if (entries instanceof Problem) {
    report(entries.node, `\`${prefix}\` ${entries.message}`);
    return null;
  }
  const out = {};
  for (const { key, keyNode, node: valueNode } of entries) {
    if (skip.includes(key)) continue;
    const label = `${prefix}.${key}`;
    if (key === 'setHeaders') {
      report(keyNode, `\`${label}\` is not supported yet`);
      continue;
    }
    if (key === 'preCompressed' || key === 'decorateReply') {
      report(keyNode, `\`${label}\` is an option of the Fastify loader, which nest-ultrafast does not translate`);
      continue;
    }
    const known = BOOLEAN_STATIC_OPTIONS.includes(key) || ['dotfiles', 'extensions', 'index', 'maxAge'].includes(key);
    if (!known) {
      report(keyNode, `\`${label}\` is not an option nest-ultrafast supports`);
      continue;
    }
    const v = literal(project, valueNode);
    if (v instanceof Problem) {
      report(v.node, `\`${label}\`: ${v.message}`);
      continue;
    }
    if (v === undefined) continue;
    if (BOOLEAN_STATIC_OPTIONS.includes(key)) {
      if (typeof v !== 'boolean') report(valueNode, `\`${label}\` must be \`true\` or \`false\` here`);
      else out[key] = v;
    } else if (key === 'dotfiles') {
      if (!['allow', 'deny', 'ignore'].includes(v)) report(valueNode, `\`${label}\` must be 'allow', 'deny' or 'ignore'`);
      else out.dotfiles = v;
    } else if (key === 'maxAge') {
      if (typeof v !== 'number' || !Number.isFinite(v)) report(valueNode, `\`${label}\` must be a number of milliseconds here (strings such as '1d' are not supported yet)`);
      else out.maxAge = v;
    } else {
      // `index` and `extensions`: send's `normalizeList`: `false`, a string or strings.
      const list = !v ? [] : typeof v === 'string' ? [v] : v;
      if (!Array.isArray(list) || list.some((item) => typeof item !== 'string')) {
        report(valueNode, `\`${label}\` must be \`false\`, a string or an array of strings`);
      } else {
        out[key] = list;
      }
    }
  }
  return out;
}
