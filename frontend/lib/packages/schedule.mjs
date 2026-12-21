// @nestjs/schedule 12.0.0 to 12.x (M17): `ScheduleModule.forRoot(options?)`, `@Cron()`,
// `@Interval()` and `@Timeout()` on methods of providers and controllers, and the
// `SchedulerRegistry` calls on the jobs the decorators declare (`doesExist()`,
// `getCronJob()` with the job's `start()`, `stop()`, `lastDate()` and `fireOnTick()`,
// `getCronJobs()`, `deleteCronJob()`, `getIntervals()`, `getTimeouts()`,
// `deleteInterval()`, `deleteTimeout()`).
//
// The decorators' arguments are constants (literals, `const`s, `CronExpression.X`,
// folded arithmetic and templates: values.mjs `literal(..., { fold: true })`), recorded
// on the method as the IR's package decorator; the translator lists the scheduled
// methods (crates/nest-ultrafast-translate/src/packages/schedule.rs) and the runtime
// registers, mounts and runs them as the package's explorer and orchestrator do
// (crates/nest-ultrafast-runtime/src/packages/schedule, on a port of cron 4.4.0's
// `CronTime`/`CronJob` and luxon's zone arithmetic).
//
// A `@Cron()` the installed cron rejects ends Node's start with a `CronError`. The build
// asks the application's own cron (the copy @nestjs/schedule loads) the same question
// with the same arguments, `CronJob.from({ cronTime, timeZone, utcOffset, ... })` and
// `sendAt()`, and refuses the decorator quoting cron's message: invalid expressions,
// invalid zones and UTC offsets, both `timeZone` and `utcOffset`, dates that never come
// (`0 0 30 2 *`). Two jobs of one kind under one name (Nest's `... with the given name
// (x) already exists`) are refused too; the runtime still checks the instances it
// finds. A zone ICU knows that the bundled tz database lacks (`PST`, `+09:00`) is refused
// when the job is mounted.
//
// Versions (M17 scope 1.3): every 12.x release pins cron exactly at 4.4.0, and cron 4.4.0
// floats luxon under `~3.7.0` (3.7.0 to 3.7.2 differ only in luxon's `VERSION` string).
// The forms that answer differently below a 12.0.x release are refused there
// (../versions.mjs `FIXED_IN.scheduleInitialDelay`, `scheduleWaitForCompletion` (also a
// job named `__proto__`), and `scheduleAliasedJobs`, which the translator checks).
//
// Not supported (M17b, each refused where it is written): jobs made at run time
// (`new CronJob()`, `CronJob.from()`, `SchedulerRegistry.addCronJob()`,
// `addInterval(name, setInterval(...))`, `addTimeout()`), the `Timeout` objects of
// `getInterval()`/`getTimeout()`, `nextDate()`/`nextDates()` (luxon `DateTime`s), the
// application importing `cron` itself, and `ScheduleModule.forRootAsync()`.

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import ts from 'typescript';

import { Code } from '../diagnostics.mjs';
import { resolveSymbol } from '../symbols.mjs';
import { FIXED_IN, installedBefore, packageDirOf, resolvePackageDir } from '../versions.mjs';
import { Problem, literal, objectEntries } from './values.mjs';

const SPECIFIER = '@nestjs/schedule';
const HELP = 'nest-ultrafast supports `ScheduleModule.forRoot()` (the literal options `cronJobs`, `intervals`, `timeouts`), `@Cron(expression, options)` with a constant expression (a string, `CronExpression.X`) and the constant options `name`, `timeZone`, `utcOffset`, `waitForCompletion`, `disabled`, `threshold`, `initialDelay`, `unrefTimeout`, `@Interval([name,] ms)` and `@Timeout([name,] ms)` with constants, and `SchedulerRegistry` calls on the jobs the decorators declare; jobs made at run time (`new CronJob()`, `addCronJob()`, `addInterval()`, `addTimeout()`) come with M17b';
/** `TIMEOUT_MAX` of Node's timers. */
const TIMEOUT_MAX = 2 ** 31 - 1;
const CRON_OPTIONS = ['name', 'timeZone', 'utcOffset', 'waitForCompletion', 'disabled', 'threshold', 'initialDelay', 'unrefTimeout'];

export default {
  specifier: SPECIFIER,
  versions: ['>=12.0.0 <13.0.0'],
  runtime: [
    ['cron', '4.4.0', SPECIFIER],
    ['luxon', '>=3.7.0 <4.0.0', 'cron'],
  ],
  help: HELP,
  modules: {
    ScheduleModule: { forRoot: readForRoot },
  },
  injectables: {
    SchedulerRegistry: {
      methods: ['doesExist', 'getCronJob', 'getCronJobs', 'deleteCronJob', 'getIntervals', 'getTimeouts', 'deleteInterval', 'deleteTimeout'],
    },
  },
  decorators: {
    Cron: { method: readCron },
    Interval: { method: (context, args, node) => readTimer(context, args, node, 'Interval') },
    Timeout: { method: (context, args, node) => readTimer(context, args, node, 'Timeout') },
  },
  // The `CronJob`s `getCronJob()` returns (and `getCronJobs()`'s `Map` holds): their
  // methods are the package call `schedule.job(job, method, ...args)`.
  objects: {
    CronJob: { function: 'schedule.job', methods: ['start', 'stop', 'lastDate', 'fireOnTick'] },
  },
  /**
   * cron's declarations (its `CronJob` class is the type `getCronJob()` returns) are this
   * package's: the cron @nestjs/schedule loads, nested in it or beside it.
   */
  declares(fileName) {
    const cronDir = packageDirOf(fileName, 'cron');
    if (!cronDir) return null;
    const parent = path.dirname(cronDir);
    if (path.basename(parent) === 'node_modules' && path.basename(path.dirname(parent)) === 'schedule' && path.basename(path.dirname(path.dirname(parent))) === '@nestjs') {
      return path.dirname(parent);
    }
    const beside = path.join(parent, '@nestjs', 'schedule');
    return fs.existsSync(path.join(beside, 'package.json')) ? beside : null;
  },
  check: checkCronImports,
};

/** `ScheduleModule.forRoot(options?)`: `{ cronJobs?, intervals?, timeouts? }`. */
function readForRoot({ project, report }, call) {
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`ScheduleModule.forRoot()` takes one options object');
  const out = {};
  if (!arg) return out;
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`ScheduleModule.forRoot()\` ${entries.message}`);
    return null;
  }
  for (const { key, keyNode, node } of entries) {
    if (!['cronJobs', 'intervals', 'timeouts'].includes(key)) {
      report(keyNode, `\`${key}\` is not an option of \`ScheduleModule.forRoot()\` that nest-ultrafast supports (\`cronJobs\`, \`intervals\`, \`timeouts\`)`);
      continue;
    }
    const v = literal(project, node, { fold: true });
    if (v instanceof Problem) report(v.node, `\`${key}\`: ${v.message}`);
    else if (v !== undefined && typeof v !== 'boolean') report(node, `\`${key}\` must be \`true\` or \`false\` here`);
    else if (v !== undefined) out[key] = v;
  }
  return out;
}

/** The installed @nestjs/schedule that declares the decorator `node` calls. */
function scheduleDir(project, node) {
  const call = ts.isCallExpression(node.expression) ? node.expression : null;
  const callee = call ? call.expression : node.expression;
  const file = resolveSymbol(project.checker, callee)?.declarations?.[0]?.getSourceFile().fileName;
  return file ? packageDirOf(file, SPECIFIER) : null;
}

/** The forms refused below the release that changed them, as a message, or null. */
function before(dir, fixed, what) {
  const older = installedBefore(dir, fixed.version);
  if (!older) return null;
  return `${what}: ${fixed.specifier} ${older}, before ${fixed.version}, ${fixed.why}, which nest-ultrafast does not reproduce: update ${fixed.specifier} to ${fixed.version} or later`;
}

const WHY = {
  scheduleInitialDelay: 'starts a job whose `initialDelay` ran out even when it was deleted (or replaced under its name) meanwhile',
  scheduleWaitForCompletion: 'does not wait for a running `waitForCompletion` job when the application shuts down (and keeps jobs in an object whose `__proto__` key is its prototype)',
};

function fixedIn(key) {
  return { ...FIXED_IN[key], why: WHY[key] };
}

/** A constant argument, or null after a report. */
function constant(project, report, node, what) {
  const value = literal(project, node, { fold: true });
  if (value instanceof Problem) {
    report(value.node, `${what}: ${value.message}`);
    return null;
  }
  return value;
}

/** A delay in milliseconds as Node's timers take it without a warning: an integer from 0 to 2^31 - 1. */
function milliseconds(value) {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= TIMEOUT_MAX;
}

/**
 * Two jobs of one kind under one name in the application: Nest's start fails (the
 * orchestrator throws `<Kind> with the given name (<name>) already exists. Ignored.`).
 */
function checkName(project, report, kind, name, node) {
  const names = (project.scheduleNames ??= new Map());
  const key = `${kind}\u0000${name}`;
  const first = names.get(key);
  if (first && first !== node) {
    const at = first.getSourceFile();
    const { line } = at.getLineAndCharacterOfPosition(first.getStart());
    report(node, `a second ${kind} named \`${name}\` (the first is at ${path.basename(at.fileName)}:${line + 1}): Nest's start fails with \`Error: ${kind} with the given name (${name}) already exists. Ignored.\``);
    return false;
  }
  names.set(key, node);
  return true;
}

/** More than one of `@Cron()`, `@Interval()`, `@Timeout()` on one method. */
function secondScheduleDecorator(project, node) {
  const method = node.parent;
  const ours = (ts.canHaveDecorators(method) ? ts.getDecorators(method) ?? [] : []).filter((d) => {
    const call = ts.isCallExpression(d.expression) ? d.expression : null;
    const symbol = resolveSymbol(project.checker, call ? call.expression : d.expression);
    const file = symbol?.declarations?.[0]?.getSourceFile().fileName;
    return file && packageDirOf(file, SPECIFIER) && ['Cron', 'Interval', 'Timeout'].includes(symbol.name);
  });
  return ours.length > 1 && ours[0] !== node;
}

/** The app's cron (`CronJob`), as @nestjs/schedule loads it. */
function cronOf(dir) {
  const cronDir = resolvePackageDir(fs.realpathSync(dir), 'cron');
  return cronDir ? createRequire(path.join(cronDir, 'package.json'))(cronDir) : null;
}

/** What cron throws for these arguments when Nest mounts the job, or null. */
function cronProblem(dir, source, options) {
  const cron = cronOf(dir);
  if (!cron) return null;
  try {
    const job = cron.CronJob.from({ cronTime: source, onTick() {}, start: false, timeZone: options.timeZone, utcOffset: options.utcOffset });
    job.cronTime.sendAt();
    return null;
  } catch (error) {
    let message = String(error?.message ?? error);
    // `Something went wrong. No execution date was found in the next 8 years. ...`
    // names the current date: its first sentences are the stable part.
    const cut = message.indexOf(' years.');
    if (message.includes('No execution date') && cut !== -1) message = `${message.slice(0, cut + ' years.'.length)} ...`;
    // cron's `CronError` sets no `name`: its stack starts with `Error:`; the class says more.
    return `${error?.constructor?.name ?? 'Error'}: ${message}`;
  }
}

/**
 * `@Cron(cronTime, options?)`: `{ source, timeZone?, utcOffset?, name?, waitForCompletion?,
 * threshold?, disabled?, initialDelay?, unrefTimeout? }`.
 */
function readCron({ project, report }, args, node) {
  if (secondScheduleDecorator(project, node)) {
    report(node, 'a method with more than one of `@Cron()`, `@Interval()` and `@Timeout()` is not supported: Nest schedules it by the topmost one only');
    return null;
  }
  const [sourceNode, optionsNode, ...extra] = args;
  for (const arg of extra) report(arg, '`@Cron()` takes an expression and options');
  if (!sourceNode) {
    report(node, '`@Cron()` needs a cron expression');
    return null;
  }
  const source = constant(project, report, sourceNode, 'the expression of `@Cron()`');
  if (source === null) return null;
  if (typeof source !== 'string') {
    report(sourceNode, '`@Cron()` takes a constant cron expression (a string or `CronExpression.X`) here; a `Date` (a job that runs once) is not supported yet');
    return null;
  }
  const out = { source };
  const dir = scheduleDir(project, node);
  if (optionsNode) {
    const entries = objectEntries(project, optionsNode);
    if (entries instanceof Problem) {
      report(entries.node, `the options of \`@Cron()\` ${entries.message}`);
      return null;
    }
    for (const { key, keyNode, node: valueNode } of entries) {
      if (!CRON_OPTIONS.includes(key)) {
        report(keyNode, `\`${key}\` is not an option of \`@Cron()\` (it reads ${CRON_OPTIONS.map((k) => `\`${k}\``).join(', ')}): the package passes it to cron's \`CronJob.from()\` as it is`);
        return null;
      }
      const v = constant(project, report, valueNode, `\`${key}\` of \`@Cron()\``);
      if (v === null) return null;
      if (v === undefined) continue;
      const kinds = { name: 'string', timeZone: 'string', utcOffset: 'number', waitForCompletion: 'boolean', disabled: 'boolean', threshold: 'number', initialDelay: 'number', unrefTimeout: 'boolean' };
      if (typeof v !== kinds[key] || (kinds[key] === 'number' && !Number.isFinite(v))) {
        report(valueNode, `\`${key}\` of \`@Cron()\` must be a ${kinds[key] === 'number' ? 'finite number' : kinds[key]} here`);
        return null;
      }
      if ((key === 'threshold' || key === 'initialDelay') && !milliseconds(v)) {
        report(valueNode, `\`${key}\` of \`@Cron()\` must be a whole number of milliseconds from 0 to 2^31 - 1 here`);
        return null;
      }
      const problem =
        key === 'initialDelay' ? before(dir, fixedIn('scheduleInitialDelay'), '`initialDelay`')
        : key === 'waitForCompletion' && v ? before(dir, fixedIn('scheduleWaitForCompletion'), '`waitForCompletion`')
        : key === 'name' && v === '__proto__' ? before(dir, fixedIn('scheduleWaitForCompletion'), 'a job named `__proto__`')
        : null;
      if (problem) {
        report(valueNode, problem);
        return null;
      }
      out[key] = v;
    }
  }
  if (Object.hasOwn(out, 'timeZone') && Object.hasOwn(out, 'utcOffset')) {
    report(optionsNode, '`@Cron()` with both `timeZone` and `utcOffset`: cron throws `ExclusiveParametersError` when Nest mounts the job');
    return null;
  }
  const problem = dir ? cronProblem(dir, source, out) : null;
  if (problem) {
    report(sourceNode, `\`@Cron(${JSON.stringify(source)})\` fails when Nest mounts the job, which ends its start: ${problem}`);
    return null;
  }
  if (out.name && !checkName(project, report, 'Cron Job', out.name, node)) return null;
  return out;
}

/** `@Interval([name,] ms)` / `@Timeout([name,] ms)`: `{ name?, ms }`. */
function readTimer({ project, report }, args, node, kind) {
  if (secondScheduleDecorator(project, node)) {
    report(node, 'a method with more than one of `@Cron()`, `@Interval()` and `@Timeout()` is not supported: Nest schedules it by the topmost one only');
    return null;
  }
  const [first, second, ...extra] = args;
  for (const arg of extra) report(arg, `\`@${kind}()\` takes an optional name and milliseconds`);
  if (!first) {
    report(node, `\`@${kind}()\` needs the milliseconds`);
    return null;
  }
  const head = constant(project, report, first, `the first argument of \`@${kind}()\``);
  if (head === null) return null;
  const named = typeof head === 'string';
  if (!named && second) report(second, `\`@${kind}(ms)\` takes no second argument`);
  const msNode = named ? second : first;
  if (!msNode) {
    report(node, `\`@${kind}(name, ms)\` needs the milliseconds`);
    return null;
  }
  const ms = named ? constant(project, report, msNode, `the milliseconds of \`@${kind}()\``) : head;
  if (ms === null) return null;
  if (!milliseconds(ms)) {
    report(msNode, `\`@${kind}()\` takes a whole number of milliseconds from 0 to 2^31 - 1 here (Node's timers take other values with a warning or as 1 ms)`);
    return null;
  }
  const out = { ms };
  if (named) {
    if (head === '__proto__') {
      const problem = before(scheduleDir(project, node), fixedIn('scheduleWaitForCompletion'), `\`@${kind}()\` named \`__proto__\``);
      if (problem) {
        report(first, problem);
        return null;
      }
    }
    if (!checkName(project, report, kind, head, node)) return null;
    out.name = head;
  }
  return out;
}

/**
 * The application's own imports of `cron` (`CronJob`, `CronTime`): jobs made at run time
 * and cron's objects are M17b.
 */
function checkCronImports(project, bag, loaded) {
  for (const file of project.program.getSourceFiles()) {
    if (file.isDeclarationFile || file.fileName.split(path.sep).join('/').includes('/node_modules/')) continue;
    if (!loaded(file)) continue;
    for (const statement of file.statements) {
      if (!ts.isImportDeclaration(statement) || !ts.isStringLiteral(statement.moduleSpecifier)) continue;
      if (statement.moduleSpecifier.text !== 'cron') continue;
      const clause = statement.importClause;
      if (!clause || clause.isTypeOnly) continue;
      const names = [
        ...(clause.name ? [clause.name.text] : []),
        ...(clause.namedBindings && ts.isNamedImports(clause.namedBindings) ? clause.namedBindings.elements.filter((e) => !e.isTypeOnly).map((e) => e.name.text) : []),
        ...(clause.namedBindings && ts.isNamespaceImport(clause.namedBindings) ? [`* as ${clause.namedBindings.name.text}`] : []),
      ];
      if (names.length === 0) continue;
      bag.at(statement.moduleSpecifier, Code.PACKAGE, `importing \`cron\` (${names.map((n) => `\`${n}\``).join(', ')}) is not supported yet: jobs made at run time (\`new CronJob()\`, \`CronJob.from()\` with \`SchedulerRegistry.addCronJob()\`) and cron's own objects come with M17b; declare the job with \`@Cron()\` instead`, { help: HELP });
    }
  }
}
