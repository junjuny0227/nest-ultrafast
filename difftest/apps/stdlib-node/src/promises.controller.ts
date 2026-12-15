import { BadRequestException, Body, Controller, Post } from '@nestjs/common';

/**
 * `Promise.allSettled` and `Promise.race` over async methods that await and throw:
 * results in order, reasons read as caught errors, and the microtask order of the
 * steps (an event log).
 */
@Controller('promises')
export class PromisesController {
  private async step(events: string[], name: string, ticks: number, fail: string): Promise<string> {
    events.push(`start ${name}`);
    for (let i = 0; i < ticks; i++) {
      await null;
      events.push(`${name} tick ${i}`);
    }
    if (fail === 'http') throw new BadRequestException(`bad ${name}`);
    if (fail === 'error') throw new Error(`broken ${name}`);
    if (fail === 'type') throw new TypeError(`typed ${name}`);
    return `value ${name}`;
  }

  private async sleep(ms: number, value: string): Promise<string> {
    await new Promise((resolve) => setTimeout(resolve, ms));
    return value;
  }

  @Post('settled')
  async settled(@Body() body: { items: { name: string; ticks: number; fail: string }[] }) {
    const events: string[] = [];
    const results = await Promise.allSettled(body.items.map((item) => this.step(events, item.name, item.ticks, item.fail)));
    events.push('settled');
    return {
      events,
      results: results.map((r) =>
        r.status === 'fulfilled'
          ? { status: r.status, value: r.value }
          : { status: r.status, reason: String(r.reason), message: r.reason.message, http: r.reason instanceof BadRequestException },
      ),
      keys: results.map((r) => Object.keys(r).join(',')),
    };
  }

  @Post('race')
  async race(@Body() body: { items: { name: string; ticks: number; fail: string }[] }) {
    const events: string[] = [];
    try {
      const winner = await Promise.race(body.items.map((item) => this.step(events, item.name, item.ticks, item.fail)));
      events.push(`won ${winner}`);
    } catch (e) {
      events.push(`lost ${e instanceof Error ? e.message : 'other'}`);
    }
    await null;
    await null;
    events.push('after');
    return events;
  }

  @Post('race-timeout')
  async raceTimeout(@Body() body: { slow: number; fast: number }) {
    const first = await Promise.race([this.sleep(body.slow, 'slow'), this.sleep(body.fast, 'fast')]);
    const values = await Promise.allSettled([this.sleep(1, 'a'), Promise.resolve('b'), this.sleep(0, 'c')]);
    return { first, values };
  }

  @Post('race-values')
  async raceValues() {
    const settled = await Promise.allSettled([]);
    const first = await Promise.race([Promise.resolve(1), Promise.resolve(2)]);
    return { settled, first };
  }
}
