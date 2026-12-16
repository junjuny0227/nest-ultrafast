import { Controller, Delete, Get, Logger, Param, Put } from '@nestjs/common';

@Controller('cats')
export class CatsController {
  private readonly logger = new Logger(CatsController.name);

  @Get()
  all(): string[] {
    this.logger.log('all cats');
    return ['tom'];
  }

  @Put(':id')
  update(@Param('id') id: string): { id: string } {
    return { id };
  }

  @Delete(':id')
  remove(@Param('id') id: string): { removed: string } {
    this.logger.warn(`removing ${id}`);
    return { removed: id };
  }
}
