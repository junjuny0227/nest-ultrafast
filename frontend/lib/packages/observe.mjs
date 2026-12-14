// @nestjs/observe: the wiring the default `nest new` app has, and nothing else.
//
//   export const { ObserveModule, ObserveInstrument } = createObserveModule();
//   @Module({ imports: [ObserveModule.forRoot({ appKey: process.env.OBSERVE_APP_KEY ??
//     'YOUR_APP_KEY', appSecret: process.env.OBSERVE_APP_SECRET ?? 'YOUR_APP_SECRET',
//     serviceId: 'app-default' })] })
//   NestFactory.create(AppModule, { instrument: ObserveInstrument })
//
// The runtime (crates/nest-ultrafast-runtime/src/packages/observe) reproduces what
// Observe does unconnected: its startup notice, the trace id at the end of Nest's log
// lines and, without `instrument`, the "produced no spans" error of each request. It
// never sends telemetry, so whatever would make the agent send (keys in the source,
// `endpoint`, OTLP, ...) fails the build here, and keys from the environment stop the
// binary at startup. Everything else the package exports (`TracerService`,
// `@Objective()`, custom metrics, `forRootAsync()`) is not translated (NU0010 through
// the registry).

import ts from 'typescript';

import { Problem, literal, objectEntries, unwrap } from './values.mjs';

const PLACEHOLDERS = { appKey: 'YOUR_APP_KEY', appSecret: 'YOUR_APP_SECRET' };

/** Options that configure what Observe sends or records for sending. */
const EXPORTING = ['endpoint', 'otlp', 'openTelemetry', 'flushInterval', 'shutdownFlushTimeout', 'maxTracesPerBatch', 'tracesSampleRate', 'runtimeMetrics', 'runtimeMetricsInterval', 'forwardLogs', 'redaction', 'serviceVersion'];

export default {
  specifier: '@nestjs/observe',
  // A tested range rather than one version: Observe releases every few days and
  // `nest new` installs the newest 0.3.x (docs/architecture.md#version-policy).
  versions: ['>=0.3.30 <0.4.0'],
  help: "nest-ultrafast reproduces @nestjs/observe unconnected, as `nest new` wires it: `export const { ObserveModule, ObserveInstrument } = createObserveModule();` without options, `ObserveModule.forRoot()` with `appKey` and `appSecret` the placeholders 'YOUR_APP_KEY' and 'YOUR_APP_SECRET' (directly or as the fallback of `process.env.NAME ?? ...`), a string `serviceId` and a boolean `enabled`, and `instrument: ObserveInstrument` in `NestFactory.create()`; it sends no telemetry",
  factories: {
    createObserveModule: {
      read: readCreate,
      returns: { ObserveModule: 'module', ObserveInstrument: 'instrument' },
    },
  },
  modules: {
    ObserveModule: { forRoot: readForRoot },
  },
};

/** `createObserveModule()`: no options. */
function readCreate({ project, report }, call) {
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`createObserveModule()` takes one options object');
  if (!arg) return {};
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(arg, 'options of `createObserveModule()` are not supported yet');
    return null;
  }
  for (const { key, keyNode } of entries) {
    report(keyNode, `\`${key}\` of \`createObserveModule()\` is not supported yet: nest-ultrafast reproduces its defaults (trace ids from \`x-request-id\` or a random UUIDv7, attached to every log line of a request)`);
  }
  return entries.length === 0 ? {} : null;
}

/** `ObserveModule.forRoot(options)`: `{ appKey, appSecret, serviceId?, enabled? }` */
function readForRoot({ project, report }, call) {
  const [arg, ...extra] = call.arguments;
  for (const node of extra) report(node, '`ObserveModule.forRoot()` takes one options object');
  if (!arg) {
    report(call, '`ObserveModule.forRoot()` needs its options (`appKey` and `appSecret`)');
    return null;
  }
  const entries = objectEntries(project, arg);
  if (entries instanceof Problem) {
    report(entries.node, `the options of \`ObserveModule.forRoot()\` ${entries.message}`);
    return null;
  }
  const out = {};
  for (const { key, keyNode, node } of entries) {
    if (key === 'appKey' || key === 'appSecret') {
      const credential = readCredential(project, node, key, report);
      if (credential) out[key] = credential;
    } else if (key === 'serviceId') {
      const v = literal(project, node);
      if (typeof v !== 'string') report(node, '`serviceId` must be a string literal here');
      else out.serviceId = v;
    } else if (key === 'enabled') {
      const v = literal(project, node);
      if (typeof v !== 'boolean') report(node, '`enabled` must be `true` or `false` here');
      else out.enabled = v;
    } else if (EXPORTING.includes(key)) {
      report(keyNode, `\`${key}\` configures what Observe sends, and nest-ultrafast does not send telemetry: it reproduces Observe unconnected only`);
    } else {
      report(keyNode, `\`${key}\` is not an option of \`ObserveModule.forRoot()\` that nest-ultrafast supports`);
    }
  }
  for (const key of ['appKey', 'appSecret']) {
    if (!entries.some((entry) => entry.key === key)) {
      report(arg, `\`${key}\` must be given, as \`nest new\` writes it (\`process.env.${key === 'appKey' ? 'OBSERVE_APP_KEY' : 'OBSERVE_APP_SECRET'} ?? '${PLACEHOLDERS[key]}'\`)`);
    }
  }
  return out;
}

/**
 * `'YOUR_APP_KEY'` or `process.env.NAME ?? 'YOUR_APP_KEY'` (`||`): `{ env, value }`.
 * Any other key would connect the agent.
 */
function readCredential(project, node, key, report) {
  const placeholder = PLACEHOLDERS[key];
  const expression = unwrap(node);
  let env = null;
  let valueNode = node;
  if (ts.isBinaryExpression(expression)) {
    const operator = expression.operatorToken.kind;
    const name = processEnvName(expression.left);
    if (name && (operator === ts.SyntaxKind.QuestionQuestionToken || operator === ts.SyntaxKind.BarBarToken)) {
      env = { name, fallback: operator === ts.SyntaxKind.QuestionQuestionToken ? 'nullish' : 'falsy' };
      valueNode = expression.right;
    }
  } else if (processEnvName(expression)) {
    report(node, `\`${key}\` from the environment alone connects Observe once the variable is set (\`npx @nestjs/observe link\` writes it so): nest-ultrafast does not send telemetry; use \`${expression.getText()} ?? '${placeholder}'\` to run unconnected, as \`nest new\` does`);
    return null;
  }
  const value = literal(project, valueNode);
  if (typeof value !== 'string') {
    report(valueNode, `\`${key}\` must be '${placeholder}' or \`process.env.NAME ?? '${placeholder}'\` here`);
    return null;
  }
  if (value !== placeholder) {
    report(valueNode, `\`${key}\` is not the placeholder '${placeholder}' of \`nest new\`: with a real key Observe sends telemetry, which nest-ultrafast does not reproduce`);
    return null;
  }
  return { env, value };
}

/** `process.env.NAME` or `process.env['NAME']`: 'NAME'. */
function processEnvName(node) {
  node = unwrap(node);
  const isProcessEnv = (expression) =>
    ts.isPropertyAccessExpression(expression) && ts.isIdentifier(expression.expression) && expression.expression.text === 'process' && expression.name.text === 'env';
  if (ts.isPropertyAccessExpression(node) && isProcessEnv(node.expression)) return node.name.text;
  if (ts.isElementAccessExpression(node) && isProcessEnv(node.expression) && ts.isStringLiteral(node.argumentExpression)) {
    return node.argumentExpression.text;
  }
  return null;
}
