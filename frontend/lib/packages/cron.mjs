// cron 4.4.0, 4.4.1 and 4.4.2 (M17b): the jobs and times an application makes at run time
// with its own `import { CronJob, CronTime } from 'cron'` (or gets from
// `SchedulerRegistry`): `new CronJob(cronTime, onTick, onComplete, start, timeZone,
// context, runOnInit, utcOffset, unrefTimeout, waitForCompletion, errorHandler, name,
// threshold)`, `CronJob.from({ ... })`, `new CronTime(source, timeZone, utcOffset)`, a
// job's `start()`, `stop()`, `lastDate()`, `fireOnTick()`, `nextDate()`, `nextDates(n)`,
// `setTime(time)` and its getters `isActive` and `isCallbackRunning`, a time's
// `sendAt(n)`, `getNextDateFrom(start, timeZone)` and `getTimeout()`. Their `DateTime`s
// are luxon's (./luxon.mjs).
//
// Each object is the package call `cron.job`, `cron.from` or `cron.time` (the runtime's
// crates/nest-ultrafast-runtime/src/packages/schedule/job.rs, a port of cron's
// `dist/job.js` and `dist/time.js`) whose first two arguments are the switches of the
// installed release (../versions.mjs `cronReleaseOf`): the three releases differ in how
// a job runs around DST changes. Other releases are refused with the version message.
//
// `onTick` is an arrow function written in place, compiled as a function value (the
// runtime's timer calls it later, on a copy of the variables it reads, taken when it is
// made; handler.mjs `functionValue`). Refused, each where it is written: `onComplete`,
// `context` and `errorHandler` other than `null` or `undefined`, a command as `onTick`
// (cron spawns it as a child process), a `Date` or `DateTime` as the time (a job that runs
// once), and a `CronJob` or `CronTime` used as a string (cron's `toString()`/`toJSON()`
// of a time is not reproduced).

import fs from 'node:fs';
import ts from 'typescript';

import { CRON_VERSIONS, cronReleaseOf } from '../versions.mjs';

const SPECIFIER = 'cron';
const HELP = `nest-ultrafast supports cron ${CRON_VERSIONS.join(', ')}: \`new CronJob(...)\` and \`CronJob.from({ ... })\` with an arrow function as \`onTick\` (\`onComplete\`, \`context\` and \`errorHandler\` only \`null\` or \`undefined\`), \`new CronTime(source, timeZone, utcOffset)\` of a cron expression, a job's \`start()\`, \`stop()\`, \`lastDate()\`, \`fireOnTick()\`, \`nextDate()\`, \`nextDates(n)\`, \`setTime(time)\`, \`isActive\`, \`isCallbackRunning\`, and a time's \`sendAt()\`, \`getNextDateFrom()\`, \`getTimeout()\``;

/** The positional parameters of `new CronJob(...)`, which `CronJob.from()` reads by name. */
const PARAMETERS = ['cronTime', 'onTick', 'onComplete', 'start', 'timeZone', 'context', 'runOnInit', 'utcOffset', 'unrefTimeout', 'waitForCompletion', 'errorHandler', 'name', 'threshold'];

export default {
  specifier: SPECIFIER,
  versions: CRON_VERSIONS,
  runtime: [['luxon', '>=3.7.0 <4.0.0']],
  help: HELP,
  newables: {
    CronJob: (context, node) => readJob(context, node),
    CronTime: (context, node) => readTime(context, node),
  },
  statics: {
    CronJob: { from: (context, node) => readFrom(context, node) },
  },
  objects: {
    CronJob: {
      function: 'schedule.job',
      methods: ['start', 'stop', 'lastDate', 'fireOnTick', 'nextDate', 'nextDates', 'setTime'],
      arguments: { nextDates: 1, setTime: 1 },
      properties: ['isActive', 'isCallbackRunning'],
    },
    CronTime: {
      function: 'schedule.job',
      methods: ['sendAt', 'getNextDateFrom', 'getTimeout'],
      arguments: { sendAt: 1, getNextDateFrom: 2 },
      properties: [],
    },
  },
};

/** The two switches of the installed release, as the package call's first arguments. */
function release(dir) {
  let real = dir;
  try {
    real = fs.realpathSync(dir);
  } catch {}
  const { repeatedHourFix, southernJumpFix } = cronReleaseOf(real);
  return [{ kind: 'bool', value: repeatedHourFix }, { kind: 'bool', value: southernJumpFix }];
}

function isNullLiteral(checker, node) {
  let inner = node;
  while (ts.isParenthesizedExpression(inner) || ts.isAsExpression(inner) || ts.isNonNullExpression(inner)) inner = inner.expression;
  if (inner.kind === ts.SyntaxKind.NullKeyword) return true;
  if (ts.isVoidExpression(inner) && ts.isNumericLiteral(inner.expression)) return true;
  return ts.isIdentifier(inner) && inner.text === 'undefined' && !(checker.getSymbolAtLocation(inner)?.declarations ?? []).some((d) => !d.getSourceFile().isDeclarationFile);
}

function isString(checker, node) {
  const type = checker.getTypeAtLocation(node);
  const parts = type.isUnion() ? type.types : [type];
  return parts.every((t) => t.flags & ts.TypeFlags.StringLike);
}

/** One argument of a job (by its parameter's name), compiled. */
function argument(context, key, node, what) {
  const { checker, fail } = context;
  switch (key) {
    case 'cronTime':
      if (!isString(checker, node)) {
        fail(node, `the time of ${what} must be a cron expression (a string) here: a \`Date\` or luxon \`DateTime\` (a job that runs once) is not supported yet`);
      }
      return context.expression(node);
    case 'onTick':
      if (checker.getTypeAtLocation(node).flags & ts.TypeFlags.StringLike || ts.isObjectLiteralExpression(node)) {
        fail(node, `a command as \`onTick\` of ${what} (cron spawns it as a child process) is not supported`);
      }
      return context.functionValue(node, { maxParams: 1, what: `\`onTick\` of ${what}` });
    case 'onComplete':
    case 'context':
    case 'errorHandler':
      if (!isNullLiteral(checker, node)) {
        fail(node, `\`${key}\` of ${what} is not supported yet: write \`null\` or \`undefined\` there, or leave it out`);
      }
      return context.expression(node);
    default:
      return context.expression(node);
  }
}

/** `new CronJob(cronTime, onTick, ...)` */
function readJob(context, node) {
  const args = [...(node.arguments ?? [])];
  if (args.length > PARAMETERS.length) context.fail(args[PARAMETERS.length], `\`new CronJob()\` takes at most ${PARAMETERS.length} arguments`);
  if (args.length < 2) context.fail(node, '`new CronJob()` needs a cron time and an `onTick` function here');
  const compiled = args.map((arg, i) => argument(context, PARAMETERS[i], arg, '`new CronJob()`'));
  return { kind: 'package', function: 'cron.job', args: [...release(context.dir), ...compiled] };
}

/** `CronJob.from({ cronTime, onTick, ... })`: the object literal, in its own order. */
function readFrom(context, node) {
  const [params, ...extra] = node.arguments;
  if (extra.length > 0) context.fail(extra[0], '`CronJob.from()` takes one options object');
  let literal = params;
  while (literal && (ts.isParenthesizedExpression(literal) || ts.isAsExpression(literal) || ts.isSatisfiesExpression(literal))) literal = literal.expression;
  if (!literal || !ts.isObjectLiteralExpression(literal)) {
    context.fail(params ?? node, '`CronJob.from()` takes an object literal (`{ cronTime, onTick, ... }`) here');
  }
  const properties = [];
  const seen = new Set();
  for (const property of literal.properties) {
    if (!ts.isPropertyAssignment(property) || !(ts.isIdentifier(property.name) || ts.isStringLiteral(property.name))) {
      context.fail(property, 'only `key: value` properties are supported in the options of `CronJob.from()`');
    }
    const key = property.name.text;
    if (!PARAMETERS.includes(key)) context.fail(property.name, `\`${key}\` is not an option of \`CronJob.from()\` (it reads ${PARAMETERS.map((p) => `\`${p}\``).join(', ')})`);
    if (seen.has(key)) context.fail(property.name, `\`${key}\` is given twice`);
    seen.add(key);
    properties.push({ kind: 'property', key, value: argument(context, key, property.initializer, '`CronJob.from()`') });
  }
  for (const key of ['cronTime', 'onTick']) {
    if (!seen.has(key)) context.fail(literal, `\`CronJob.from()\` needs \`${key}\` here`);
  }
  return { kind: 'package', function: 'cron.from', args: [...release(context.dir), { kind: 'object', properties }] };
}

/** `new CronTime(source, timeZone, utcOffset)` */
function readTime(context, node) {
  const args = [...(node.arguments ?? [])];
  if (args.length > 3) context.fail(args[3], '`new CronTime()` takes a source, a time zone and a UTC offset');
  if (args.length === 0) context.fail(node, '`new CronTime()` needs a cron expression');
  const compiled = args.map((arg, i) => (i === 0 ? argument(context, 'cronTime', arg, '`new CronTime()`') : context.expression(arg)));
  return { kind: 'package', function: 'cron.time', args: [...release(context.dir), ...compiled] };
}
