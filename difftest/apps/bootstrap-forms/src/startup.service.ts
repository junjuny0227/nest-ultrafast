import { Injectable, InternalServerErrorException, OnApplicationBootstrap, OnModuleInit } from '@nestjs/common';

@Injectable()
export class StartupService implements OnModuleInit, OnApplicationBootstrap {
  readonly events: string[] = [];

  snapshot() {
    return this.events.map((event) => event);
  }

  onModuleInit() {
    this.events.push('init');
    console.log('StartupService.onModuleInit');
    // A failed start: Nest rejects `app.listen()`, so `bootstrap()` rejects and the
    // process ends with status 1 before it listens.
    if (process.env.FAIL_INIT === '1') {
      throw new InternalServerErrorException('the start failed on purpose');
    }
  }

  onApplicationBootstrap() {
    this.events.push('bootstrap');
    console.log('StartupService.onApplicationBootstrap');
  }
}
