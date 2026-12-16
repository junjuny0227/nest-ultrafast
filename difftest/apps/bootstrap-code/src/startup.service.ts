import { Injectable, OnModuleInit } from '@nestjs/common';

@Injectable()
export class StartupService implements OnModuleInit {
  onModuleInit(): void {
    console.log('onModuleInit');
    if (process.env.FAIL_INIT === '1') {
      throw new Error('init failed');
    }
  }
}
