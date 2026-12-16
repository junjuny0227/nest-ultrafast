import { Controller, Get, Logger, Param, Post } from '@nestjs/common';
import { ItemsService } from './items.service';

@Controller('items')
export class ItemsController {
  private readonly logger = new Logger(ItemsController.name);

  constructor(private readonly items: ItemsService) {}

  @Get()
  list(): string[] {
    this.logger.log('listing');
    this.logger.debug('a debug line', 'Extra');
    Logger.warn('a static warning', 'Static');
    Logger.log('a static line without context');
    this.logger.error('an error line');
    this.logger.fatal('a fatal line');
    return this.items.all();
  }

  @Get(':id')
  one(@Param('id') id: string): { id: string } {
    this.logger.log(`item ${id}`, 'Override');
    this.logger.error('with a stack', 'the stack text');
    this.logger.warn(42);
    return { id };
  }

  @Post()
  create(): { created: boolean } {
    this.logger.log('creating', 'one', 'two');
    return { created: true };
  }
}
