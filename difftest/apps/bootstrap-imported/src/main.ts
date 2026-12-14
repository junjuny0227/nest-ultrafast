// The entry file only starts the application: the bootstrap function is imported from
// server.ts, which declares it with the `const`s it reads (difftest/startup.mjs and
// difftest/cases/bootstrap-imported.json compare it with real Nest).
import { bootstrap } from './server';

bootstrap();
