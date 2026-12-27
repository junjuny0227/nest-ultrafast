import { Injectable, Module, OnApplicationShutdown } from '@nestjs/common';
import { WireController } from './wire.controller.js';

@Injectable()
class Last implements OnApplicationShutdown {
  onApplicationShutdown(signal?: string): void {
    console.log(`SHUTDOWN ${signal}`);
  }
}

@Module({ controllers: [WireController], providers: [Last] })
export class AppModule {}
