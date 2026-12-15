import { Body, Controller, Delete, Get, Param, Post, Put } from '@nestjs/common';
import { DataSource } from 'typeorm';

interface NewItem {
  name: string;
  price: number;
  qty: number;
  tags: string[];
  meta: object;
  created: string;
}

@Controller('items')
export class ItemsController {
  constructor(private readonly dataSource: DataSource) {}

  @Get()
  list() {
    return this.dataSource.query('SELECT id, name, price, qty, active, tags, meta, created FROM item ORDER BY id');
  }

  @Get('count')
  async count() {
    const rows = await this.dataSource.query('SELECT count(*) AS n, sum(qty) AS total FROM item');
    return rows[0];
  }

  @Get('by-name/:name')
  async byName(@Param('name') name: string) {
    const rows = await this.dataSource.query('SELECT * FROM item WHERE name = $1', [name]);
    return rows.length > 0 ? rows[0] : { missing: name };
  }

  @Get(':id')
  async one(@Param('id') id: string) {
    const rows = await this.dataSource.query('SELECT id, name, price FROM item WHERE id = $1', [id]);
    return { found: rows.length, rows };
  }

  @Post()
  create(@Body() body: NewItem) {
    return this.dataSource.query(
      'INSERT INTO item (name, price, qty, tags, meta, created) VALUES ($1, $2, $3, $4, $5, $6) RETURNING *',
      [body.name, body.price, body.qty, body.tags, body.meta, new Date(body.created)],
    );
  }

  @Put(':id/qty/:qty')
  setQty(@Param('id') id: string, @Param('qty') qty: string) {
    return this.dataSource.query('UPDATE item SET qty = $2 WHERE id = $1 RETURNING id, qty', [id, Number(qty)]);
  }

  @Put('deactivate')
  async deactivate() {
    const result = await this.dataSource.query('UPDATE item SET active = false WHERE qty = 0');
    return { result };
  }

  @Delete(':id')
  remove(@Param('id') id: string) {
    return this.dataSource.query('DELETE FROM item WHERE id = $1', [id]);
  }

  @Get('error/missing-table')
  missingTable() {
    return this.dataSource.query('SELECT * FROM no_such_table');
  }

  @Get('error/caught')
  async caught() {
    try {
      await this.dataSource.query('INSERT INTO item (name) VALUES ($1)', ['apple']);
      return { inserted: true };
    } catch (e) {
      return { error: (e as Error).message, name: (e as Error).name };
    }
  }
}
