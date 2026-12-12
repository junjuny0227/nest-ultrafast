import {
  Body,
  Controller,
  Delete,
  Get,
  Header,
  HttpCode,
  Param,
  ParseIntPipe,
  Post,
  Query,
} from '@nestjs/common';
import { EventsService } from './events.service';
import { LedgerService } from './ledger.service';
import { TasksService } from './tasks.service';

@Controller('async')
export class AsyncController {
  constructor(
    private readonly tasks: TasksService,
    private readonly ledger: LedgerService,
    private readonly events: EventsService,
  ) {}

  @Get('plain')
  async plain() {
    return 'plain';
  }

  @Get('object')
  async object() {
    return { ok: true, n: 1 };
  }

  @Get('undefined')
  async nothing() {
    await null;
  }

  @Get('null')
  async nullValue() {
    return await Promise.resolve(null);
  }

  @Get('number')
  async number() {
    return await 42;
  }

  @Get('awaited')
  async awaited() {
    const v = await this.tasks.slowValue(5);
    return { v, text: `twice is ${await this.tasks.slowValue(2)}` };
  }

  @Get('resolve')
  resolve() {
    return Promise.resolve({ via: 'Promise.resolve' });
  }

  @Get('resolve-nested')
  async resolveNested() {
    const inner = await Promise.resolve(Promise.resolve(3));
    return { inner };
  }

  @Get('conditional')
  async conditional(@Query('fast') fast: string) {
    const value = fast === 'yes' ? await Promise.resolve('fast') : await this.tasks.slowValue(10);
    return { value, also: (await this.tasks.slowValue(1)) + 1 };
  }

  @Get('all')
  async all() {
    return Promise.all([this.tasks.slowValue(1), 2, Promise.resolve(3), 'four']);
  }

  @Get('all-empty')
  async allEmpty() {
    return await Promise.all([]);
  }

  @Get('all-map')
  async allMap() {
    const ids = [1, 2, 3];
    return Promise.all(ids.map((id) => this.tasks.slowValue(id)));
  }

  @Get('deep')
  async deep() {
    return this.tasks.deep(1);
  }

  @Get('interleave')
  async interleave() {
    this.ledger.reset();
    const names = await Promise.all([this.ledger.step('a'), this.ledger.step('b'), this.ledger.step('c')]);
    return { names, log: this.ledger.log() };
  }

  @Get('return-vs-await')
  async returnVsAwait() {
    this.ledger.reset();
    const results = await Promise.all([this.ledger.afterReturn(), this.ledger.afterAwait(), this.ledger.ticks('x')]);
    return { results, log: this.ledger.log() };
  }

  @Get('lost-update')
  async lostUpdate() {
    this.ledger.reset();
    const seen = await Promise.all([this.ledger.increment(), this.ledger.increment(), this.ledger.increment()]);
    return { seen, n: this.ledger.count() };
  }

  @Get('reject-in-all')
  async rejectInAll() {
    this.ledger.reset();
    await Promise.all([this.ledger.late('slow'), this.ledger.failEarly('bad')]);
    return 'unreachable';
  }

  @Get('ledger')
  ledgerLog() {
    return this.ledger.log();
  }

  @Post('add/:amount')
  async add(@Param('amount', ParseIntPipe) amount: number) {
    return this.ledger.add(amount);
  }

  @Get('teapot')
  teapot() {
    return this.tasks.failing();
  }

  @Get('teapot-resolve')
  async teapotResolve() {
    return await Promise.resolve(this.tasks.failing());
  }

  @Get('broken')
  async broken() {
    return this.tasks.broken();
  }

  @Get('events')
  bootEvents() {
    return this.events.all();
  }

  @Get('log')
  async log(@Query() query: Record<string, string>) {
    console.log('query', query, [1, 2, 3], 'done');
    console.error('to stderr: %s=%d', 'answer', 42);
    await null;
    return 'logged';
  }

  @Post('tasks')
  async create(@Body('title') title: unknown) {
    return await this.tasks.create(title);
  }

  @Get('tasks')
  list() {
    return this.tasks.list();
  }

  @Get('tasks/:id')
  async findTask(@Param('id', ParseIntPipe) id: number) {
    return this.tasks.find(id);
  }

  @Post('tasks/:id/done')
  @HttpCode(200)
  @Header('X-Async', 'done')
  async complete(@Param('id', ParseIntPipe) id: number) {
    const task = await this.tasks.complete(id);
    return { id: task.id, done: task.done };
  }

  @Delete('tasks/:id')
  @HttpCode(204)
  @Header('X-Async', 'removed')
  async remove(@Param('id', ParseIntPipe) id: number) {
    await this.tasks.remove(id);
    return { removed: id };
  }
}
