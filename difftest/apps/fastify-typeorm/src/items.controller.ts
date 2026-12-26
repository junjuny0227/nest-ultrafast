import { Body, Controller, Delete, Get, HttpCode, Param, ParseIntPipe, Post, Put, Query } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { type Repository } from 'typeorm';
import { Item } from './item.entity.js';

/** What Fastify gives a handler (the body, `params` and the query string) handed on to the client as it is. */
@Controller('items')
export class ItemsController {
  constructor(@InjectRepository(Item) private readonly items: Repository<Item>) {}

  @Get()
  all(@Query('name') name?: string) {
    return this.items.find({ where: { name }, order: { id: 'ASC' } });
  }

  @Get('where')
  where(@Query() query: any) {
    return this.items.findBy(query);
  }

  @Get(':id')
  one(@Param('id', ParseIntPipe) id: number) {
    return this.items.findOneByOrFail({ id });
  }

  @Get('params/:id')
  params(@Param() params: any) {
    return this.items.findOneBy(params);
  }

  @Post()
  create(@Body() body: any) {
    return this.items.save(this.items.create(body));
  }

  @Post('insert')
  async insert(@Body() body: any) {
    return (await this.items.insert(body)).identifiers;
  }

  @Put(':id')
  async update(@Param('id', ParseIntPipe) id: number, @Body() body: any) {
    const { affected } = await this.items.update(id, body);
    return { affected, item: await this.items.findOneBy({ id }) };
  }

  @HttpCode(204)
  @Delete(':id')
  async remove(@Param('id') id: string) {
    await this.items.delete(id);
  }
}
