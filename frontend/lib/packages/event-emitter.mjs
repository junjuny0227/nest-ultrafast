// @nestjs/event-emitter: `EventEmitterModule.forRoot(options)`, the injected
// `EventEmitter2` (`emit`, `emitAsync`) and `@OnEvent(event, options)` listeners.
//
// The runtime (crates/nest-ultrafast-runtime/src/packages/event_emitter) reproduces
// eventemitter2's plain (non-wildcard) emitter and the package's listener loader.
// Options that change how events are matched or when listeners run (wildcards,
// `async`, `nextTick`, `promisify`) are not reproduced and fail the build here.

import { Problem, literal, objectEntries } from './values.mjs';

export default {
  specifier: '@nestjs/event-emitter',
  versions: ['>=12.0.3 <13.0.0'],
  // `EventEmitter2` is eventemitter2's class (the package pins it).
  runtime: [['eventemitter2', '>=6.4.9 <7.0.0']],
  help: 'nest-ultrafast reads `EventEmitterModule.forRoot()` with the literal option `global`, `emit` and `emitAsync` of an injected `EventEmitter2`, and `@OnEvent(event)` with a string event and the literal options `prependListener`, `priority` and `suppressErrors: true`',
  modules: {
    EventEmitterModule: { forRoot: readForRoot },
  },
  injectables: {
    EventEmitter2: { methods: ['emit', 'emitAsync'] },
  },
  decorators: {
    OnEvent: { method: readOnEvent },
  },
};

/** `EventEmitterModule.forRoot(options?)` */
function readForRoot({ project, report }, call) {
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`EventEmitterModule.forRoot()` takes one options object');
  const out = {};
  if (!arg) return out;
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`EventEmitterModule.forRoot()\` ${entries.message}`);
    return null;
  }
  for (const { key, keyNode, node } of entries) {
    if (key !== 'global') {
      report(keyNode, `\`${key}\` is not an option of \`EventEmitterModule.forRoot()\` that nest-ultrafast supports`);
      continue;
    }
    const v = literal(project, node);
    if (v instanceof Problem) report(v.node, `\`global\`: ${v.message}`);
    else if (v !== undefined && typeof v !== 'boolean') report(node, '`global` must be `true` or `false` here');
    else if (v !== undefined) out.global = v;
  }
  return out;
}

/** `@OnEvent(event, options?)` on a method: `{ event, prependListener?, priority?, suppressErrors? }` */
function readOnEvent({ project, report }, args, node) {
  const [eventNode, optionsNode, ...extra] = args;
  if (!eventNode || extra.length > 0) {
    report(node, '`@OnEvent()` takes an event name and optional options');
    return null;
  }
  const event = literal(project, eventNode);
  if (event instanceof Problem || typeof event !== 'string') {
    report(eventNode, '`@OnEvent()` takes a string event name here (symbols and arrays are not supported yet)');
    return null;
  }
  const out = { event };
  if (!optionsNode) return out;
  const entries = objectEntries(project, optionsNode);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`@OnEvent()\` ${entries.message}`);
    return null;
  }
  for (const { key, keyNode, node: valueNode } of entries) {
    const v = literal(project, valueNode);
    if (v instanceof Problem) {
      report(v.node, `\`${key}\`: ${v.message}`);
      continue;
    }
    if (v === undefined) continue;
    if (key === 'prependListener') {
      if (typeof v !== 'boolean') report(valueNode, '`prependListener` must be `true` or `false` here');
      else out.prependListener = v;
    } else if (key === 'priority') {
      if (typeof v !== 'number' || !Number.isFinite(v)) report(valueNode, '`priority` must be a finite number here');
      else out.priority = v;
    } else if (key === 'suppressErrors') {
      // `false` rethrows from the listener: with `emit()`, an unhandled rejection that
      // ends the Node process.
      if (v !== true) report(valueNode, '`suppressErrors` is supported as `true` (the default) only');
      else out.suppressErrors = v;
    } else if (['async', 'nextTick', 'promisify', 'objectify'].includes(key)) {
      report(keyNode, `\`${key}\` is not supported yet: nest-ultrafast calls listeners synchronously, as eventemitter2 does without it`);
    } else {
      report(keyNode, `\`${key}\` is not an option of \`@OnEvent()\` that nest-ultrafast supports`);
    }
  }
  return out;
}
