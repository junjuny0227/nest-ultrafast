// The bootstrap as application code (M15): a `Logger` created before
// `NestFactory.create()`, a call before `bootstrap()`, `let app` assigned in a `try`
// from `createApp()` of another file, a helper that takes the application, a
// destructured port and host, a listen callback, `require.main === module` and a
// `.then()` handler. difftest/startup.mjs compares what it prints, and
// difftest/cases/bootstrap-code.json what it answers.
import { INestApplication, Logger } from '@nestjs/common';
import { createApp } from './create-app';
import { setupApp } from './setup';

const logger = new Logger('Bootstrap');
const NAME = 'bootstrap-code';

checkEnvironment();

function checkEnvironment(): void {
  if (process.env.MODE === 'loud') {
    console.log(`${NAME}: loud mode`);
  }
}

async function bootstrap(): Promise<void> {
  logger.log('creating the application');
  let app: INestApplication;
  try {
    app = await createApp();
  } catch (error) {
    console.error('the application could not be created');
    throw error;
  }
  setupApp(app);
  const { port, host } = { port: Number.parseInt(process.env.PORT ?? '0', 10), host: process.env.HOST ?? '127.0.0.1' };
  await app.listen(port, host, () => {
    console.log('listening (callback)');
  });
  console.log(`after listen: ${NAME}`);
  if (process.env.FAIL_AFTER === '1') {
    throw new Error('failed after listen');
  }
}

if (require.main === module) {
  bootstrap().then(() => {
    console.log('bootstrap resolved');
  });
}
