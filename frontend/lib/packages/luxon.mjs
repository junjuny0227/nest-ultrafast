// luxon 3.7 (M17b): the `DateTime`s cron hands out (`job.nextDate()`, `nextDates(n)`, a
// time's `sendAt()` and `getNextDateFrom()`), with the methods `toISO()`, `toJSDate()`,
// `toMillis()`, `valueOf()`, `toJSON()` and `toString()` (no arguments): the package call
// `luxon.dateTime(dt, method)` (crates/nest-ultrafast-runtime/src/packages/schedule/
// datetime.rs). A `DateTime` in a template literal or `JSON.stringify()` is its ISO text,
// and its `valueOf()` its time value, as in luxon; printing one (`util.inspect`, which names
// the host's locale) is refused at build where the types show it (handler.mjs `printable`,
// one level down too), at run time otherwise. luxon's own functions (`DateTime.now()`,
// `DateTime.fromISO()`) and every other method stay refused: only cron's `DateTime`s are
// reproduced.
//
// Its declarations are `@types/luxon`'s, the package cron depends on for them.

import fs from 'node:fs';
import path from 'node:path';

import { packageDirOf, resolvePackageDir } from '../versions.mjs';

const SPECIFIER = 'luxon';
const METHODS = ['toISO', 'toJSDate', 'toMillis', 'valueOf', 'toJSON', 'toString'];

export default {
  specifier: SPECIFIER,
  versions: ['>=3.7.0 <4.0.0'],
  help: `nest-ultrafast supports the luxon \`DateTime\`s cron returns (luxon >=3.7.0 <4.0.0), with ${METHODS.map((m) => `\`${m}()\``).join(', ')}`,
  objects: {
    DateTime: { function: 'luxon.dateTime', methods: METHODS, arguments: {}, properties: [] },
  },
  /** `@types/luxon`'s declarations are luxon's: the luxon Node loads from beside them. */
  declares(fileName) {
    const types = packageDirOf(fileName, '@types/luxon');
    if (!types) return null;
    let real = types;
    try {
      real = fs.realpathSync(types);
    } catch {}
    return resolvePackageDir(path.dirname(path.dirname(real)), SPECIFIER);
  },
};
