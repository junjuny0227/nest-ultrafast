import {
  BeforeApplicationShutdown,
  Injectable,
  Logger,
  OnApplicationBootstrap,
  OnApplicationShutdown,
  OnModuleDestroy,
  OnModuleInit,
} from '@nestjs/common';

@Injectable()
export class ItemsService implements OnModuleInit, OnApplicationBootstrap, OnModuleDestroy, BeforeApplicationShutdown, OnApplicationShutdown {
  private readonly logger = new Logger(ItemsService.name);
  private readonly items: string[] = ['a', 'b'];

  count(): number {
    return this.items.length;
  }

  onModuleInit() {
    console.log('ItemsService.onModuleInit');
    this.logger.log('items ready');
    if (process.env.FAIL_INIT) throw new Error('the items failed to load');
  }

  async onApplicationBootstrap() {
    await Promise.resolve();
    console.log('ItemsService.onApplicationBootstrap');
  }

  onModuleDestroy() {
    console.log('ItemsService.onModuleDestroy');
  }

  async beforeApplicationShutdown(signal?: string) {
    console.log('ItemsService.beforeApplicationShutdown', signal);
    await Promise.resolve();
    if (process.env.FAIL_HOOK === 'before') throw new Error('the items could not be saved');
  }

  onApplicationShutdown(signal?: string) {
    console.log('ItemsService.onApplicationShutdown', signal);
  }
}
