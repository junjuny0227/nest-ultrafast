import { Injectable, InternalServerErrorException, OnModuleInit } from '@nestjs/common';

@Injectable()
export class StartupService implements OnModuleInit {
  onModuleInit() {
    console.log('StartupService.onModuleInit');
    // A failed start (difftest/startup.mjs): `app.listen()` rejects, and so does
    // `bootstrap()`, whose `.catch()` handler decides the exit status.
    if (process.env.FAIL_INIT === '1') {
      throw new InternalServerErrorException('the start failed on purpose');
    }
  }
}
