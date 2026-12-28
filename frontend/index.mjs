#!/usr/bin/env node
// nest-ultrafast frontend.
//
// Reads a NestJS application with the TypeScript type checker and prints one JSON
// document on stdout:
//   {"ok":true,"ir":{...}}            exit 0  (IR: crates/nest-ultrafast-translate/src/ir.rs)
//   {"ok":false,"diagnostics":[...]}  exit 1  (codes: docs/diagnostics.md)
// Anything else (exit 2, message on stderr) is a frontend bug.
//
// The frontend records facts from the TypeScript program; Nest semantics that do not
// need JavaScript evaluation (path joining, status codes, route order) live in the
// Rust translator.

import path from 'node:path';
import { parseArgs } from 'node:util';

import { appGetProviders, checkAppLogger, readBootstrap, resolveContext } from './lib/bootstrap.mjs';
import { collectApp } from './lib/collect.mjs';
import { checkGateways } from './lib/gateways.mjs';
import { checkEnvFileLoads, checkModuleStatements, compileEntities, moduleScope, setAppDirectory } from './lib/handler.mjs';
import { DiagnosticBag } from './lib/diagnostics.mjs';
import { onFastify, readAdapter } from './lib/fastify.mjs';
import { checkFastifyViews } from './lib/packages/fastify-plugins.mjs';
import { checkViews } from './lib/packages/hbs.mjs';
import { checkTopLevelPackageCalls } from './lib/packages/index.mjs';
import { loadProject } from './lib/project.mjs';
import { schemasOf } from './lib/standard-schema.mjs';
import { swaggerIr } from './lib/swagger-capture.mjs';

export const IR_VERSION = 40;

function main() {
  const { values } = parseArgs({ options: { app: { type: 'string', default: '.' } } });
  const appDir = path.resolve(values.app);
  const bag = new DiagnosticBag(appDir);

  const project = loadProject(appDir, bag);
  setAppDirectory(appDir);
  if (project && !bag.hasErrors()) {
    readAdapter(project, bag);
    const bootstrap = readBootstrap(project, bag);
    checkTopLevelPackageCalls(project, bag);
    if (bootstrap) {
      const { globals, modules, controllers, providers, dtos, moduleOf, renders, gateways } = collectApp(project, bootstrap.rootModule, bag, bootstrap.globals);
      const entities = compileEntities(project, bag);
      resolveContext(bootstrap, moduleOf, bag);
      const appGets = appGetProviders(bootstrap, providers, controllers, bag, modules);
      checkAppLogger(bootstrap, modules, bag);
      (onFastify() ? checkFastifyViews : checkViews)(project, bootstrap.views, renders, bag);
      const gatewayReleases = checkGateways(gateways, { program: project.program, adapter: bootstrap.webSocketAdapter, coreDir: bootstrap.coreDir, fastify: onFastify(), usesAdapter: bootstrap.usesWebSocketAdapter }, bag);
      // After the code is compiled: a load the compiler refused is reported once.
      checkEnvFileLoads(project, bag);
      // Then module-level code the binary would leave out, also unread values (NU0004).
      checkModuleStatements(project, bag, { compiled: true });
      // `SwaggerModule.setup()`: the application runs in Node at build time, so only once
      // everything else is supported.
      const swagger = !bag.hasErrors() && entities && bootstrap.swagger ? swaggerIr(project, bootstrap, bag) : null;
      if (!bag.hasErrors() && entities) {
        reply(0, {
          ok: true,
          ir: {
            irVersion: IR_VERSION,
            bootstrap: {
              rootModule: modules[0].name,
              port: bootstrap.port,
              source: bootstrap.source,
              globals,
              afterListen: bootstrap.afterListen,
              globalPrefix: bootstrap.globalPrefix,
              shutdownHooks: bootstrap.shutdownHooks,
              instrument: bootstrap.instrument,
              ...(bootstrap.host ? { host: bootstrap.host } : {}),
              ...(bootstrap.cors ? { cors: bootstrap.cors } : {}),
              ...(bootstrap.startFailure ? { startFailure: bootstrap.startFailure } : {}),
              ...(bootstrap.failureHandler ? { failureHandler: bootstrap.failureHandler } : {}),
              ...(bootstrap.beforeListen ? { beforeListen: bootstrap.beforeListen } : {}),
              ...(appGets.length > 0 ? { providers: appGets } : {}),
              ...(bootstrap.hostValue ? { hostValue: bootstrap.hostValue } : {}),
              ...(bootstrap.logger ? { logger: bootstrap.logger } : {}),
              ...(bootstrap.bufferLogs ? { bufferLogs: true } : {}),
              ...(bootstrap.abortOnError === false ? { abortOnError: false } : {}),
              ...(bootstrap.appLogger ? { appLogger: true } : {}),
              ...(bootstrap.entry ? { entry: bootstrap.entry, sites: bootstrap.sites } : {}),
              ...(bootstrap.rawBody ? { rawBody: true } : {}),
              ...(bootstrap.forceCloseConnections ? { forceCloseConnections: true } : {}),
              ...(bootstrap.bodyParser === false ? { bodyParser: false } : {}),
              ...(bootstrap.staticAssets?.length > 0 ? { staticAssets: bootstrap.staticAssets } : {}),
              ...(bootstrap.serveFiles ? { serveFiles: true } : {}),
              ...(bootstrap.context ? { context: true } : {}),
              ...(bootstrap.fastify ? { fastify: bootstrap.fastify } : {}),
              // The installed Nest's releases (versions.mjs `releasesOf`).
              releases: bootstrap.releases,
              ...(swagger ? { swagger } : {}),
            },
            modules,
            controllers,
            providers,
            dtos,
            entities,
            ...(gatewayReleases ? { gatewayReleases } : {}),
            ...moduleScope(),
            ...(schemasOf(project.program).length > 0 ? { schemas: schemasOf(project.program) } : {}),
          },
        });
        return;
      }
    } else {
      checkEnvFileLoads(project, bag);
      checkModuleStatements(project, bag);
    }
  }
  reply(1, { ok: false, diagnostics: bag.items });
}

function reply(code, document) {
  process.stdout.write(`${JSON.stringify(document)}\n`);
  process.exitCode = code;
}

try {
  main();
} catch (error) {
  console.error(error?.stack ?? String(error));
  process.exitCode = 2;
}
