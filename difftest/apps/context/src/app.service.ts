import {
  BeforeApplicationShutdown,
  Inject,
  Injectable,
  OnApplicationBootstrap,
  OnApplicationShutdown,
  OnModuleDestroy,
  OnModuleInit,
} from '@nestjs/common';
import { ItemsService } from './items/items.service';

@Injectable()
export class AppService implements OnModuleInit, OnApplicationBootstrap, OnModuleDestroy, BeforeApplicationShutdown, OnApplicationShutdown {
  constructor(
    @Inject('SETTINGS_LABEL') private readonly label: string,
    private readonly items: ItemsService,
  ) {}

  greet(name: string): string {
    return `${this.label}: hello ${name}, ${this.items.count()} items`;
  }

  onModuleInit() {
    console.log('AppService.onModuleInit');
  }

  onApplicationBootstrap() {
    console.log('AppService.onApplicationBootstrap');
  }

  async onModuleDestroy() {
    await Promise.resolve();
    console.log('AppService.onModuleDestroy');
    if (process.env.FAIL_HOOK === 'destroy') throw new Error('AppService could not be destroyed');
  }

  beforeApplicationShutdown(signal?: string) {
    console.log('AppService.beforeApplicationShutdown', signal);
  }

  onApplicationShutdown(signal?: string) {
    console.log('AppService.onApplicationShutdown', signal);
    if (process.env.FAIL_HOOK === 'shutdown') throw new TypeError('AppService could not shut down');
  }
}

// A class no module provides: `app.get()` of it throws.
@Injectable()
export class UnprovidedService {}
