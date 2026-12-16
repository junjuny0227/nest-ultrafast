import { Injectable, Logger } from '@nestjs/common';

@Injectable()
export class ItemsService {
  private readonly logger = new Logger(ItemsService.name);
  private readonly items = ['a', 'b'];

  constructor() {
    this.logger.log('created');
  }

  onModuleInit(): void {
    console.log('ItemsService.onModuleInit');
    this.logger.log('module init');
  }

  all(): string[] {
    this.logger.verbose(`all: ${this.items.length}`);
    return this.items;
  }
}
