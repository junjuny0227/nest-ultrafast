import { Body, Controller, Get, Post } from '@nestjs/common';
import { InjectDataSource, InjectRepository } from '@nestjs/typeorm';
import { DataSource, type Repository } from 'typeorm';
import { Item } from './item.entity';

@Controller()
export class ItemsController {
  constructor(
    @InjectRepository(Item) private readonly items: Repository<Item>,
    @InjectDataSource() private readonly dataSource: DataSource,
  ) {}

  @Get('items')
  all() {
    return this.items.find({ order: { id: 'ASC' } });
  }

  @Post('items')
  add(@Body() body: { name: string }) {
    return this.items.save(this.items.create({ name: body.name }));
  }

  @Get('migrations')
  migrations() {
    return this.dataSource.query('SELECT * FROM "migrations" ORDER BY "id"');
  }
}
