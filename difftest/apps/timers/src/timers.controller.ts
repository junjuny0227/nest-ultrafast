import { Controller, Get, OnModuleInit, Query } from '@nestjs/common';

/**
 * Timers whose callbacks run after the code that made them returned. Each route makes
 * its timers in one synchronous stretch and then awaits a delay longer than all of them,
 * so what it answers depends on the order Node fires timers in, never on how fast the
 * machine is.
 */
@Controller('timers')
export class TimersController implements OnModuleInit {
  private counter = 0;
  private ticks = 0;
  private handle?: NodeJS.Timeout;
  private events: string[] = [];
  private boot?: NodeJS.Timeout;
  private bootTicks = 0;

  private async sleep(ms: number): Promise<void> {
    await new Promise((resolve) => setTimeout(resolve, ms));
  }

  onModuleInit() {
    // An interval made at startup that keeps nothing waiting.
    this.boot = setInterval(() => {
      this.bootTicks += 1;
    }, 20);
    this.boot.unref();
  }

  /** Expiry order, then creation order for equal deadlines; delays Node sets to 1. */
  @Get('order')
  async order() {
    const order: string[] = [];
    setTimeout(() => {
      order.push('a30');
    }, 30);
    setTimeout(() => {
      order.push('b10');
    }, 10);
    this.handle = setInterval(() => {
      order.push('i30');
      clearInterval(this.handle);
    }, 30);
    setTimeout(() => {
      order.push('c30');
    }, 30);
    setTimeout(() => {
      order.push('zero');
    }, 0);
    setTimeout(() => {
      order.push('negative');
    }, -5);
    setTimeout(() => {
      order.push('nan');
    }, NaN);
    setTimeout(() => {
      order.push('none');
    });
    setTimeout(() => {
      order.push('too big');
    }, 2147483648);
    setTimeout(() => {
      order.push('one');
    }, 1);
    setTimeout(() => {
      order.push('string 2');
    }, '2' as unknown as number);
    setTimeout(() => {
      order.push('max');
    }, 2147483647).unref();
    await this.sleep(120);
    return order;
  }

  /**
   * Fractional delays: Node waits the whole milliseconds (`insert()` truncates the delay
   * after coercing it), so a timer of `10.9` fires in creation order with those of `10`,
   * also after `refresh()` and for the promise of a delay.
   */
  @Get('fractions')
  async fractions() {
    const order: string[] = [];
    setTimeout(() => {
      order.push('ten 10.9');
    }, 10.9);
    setTimeout(() => {
      order.push('one 1.9');
    }, 1.9);
    setTimeout(() => {
      order.push('ten 10');
    }, 10);
    setTimeout(() => {
      order.push('half 0.5');
    }, 0.5);
    setTimeout(() => {
      order.push('one 1');
    }, 1);
    setTimeout(() => {
      order.push("string '10.5'");
    }, '10.5' as unknown as number);
    setTimeout(() => {
      order.push('twenty 20.999');
    }, 20.999);
    setTimeout(() => {
      order.push('twenty 20');
    }, 20);
    const refreshed = setTimeout(() => {
      order.push('refreshed 30.9');
    }, 30.9);
    setTimeout(() => {
      order.push('thirty 30');
    }, 30);
    refreshed.refresh();
    setTimeout(() => {
      order.push('thirty 30 after the refresh');
    }, 30);
    setTimeout(async () => {
      await this.sleep(40.5);
      order.push('delay 40.5');
    }, 5);
    setTimeout(() => {
      setTimeout(() => {
        order.push('forty 40');
      }, 40);
    }, 5);
    await this.sleep(120);
    return order;
  }

  /**
   * A timer made in an interval's callback is queued before the interval is re-armed
   * (Node re-arms it after the callback returns, at the end of the list of its delay), so
   * with the same delay it fires first, even when it was made 3 ms into the callback and
   * the interval's own deadline comes earlier.
   */
  @Get('made-in-a-tick')
  async madeInATick() {
    const order: string[] = [];
    this.ticks = 0;
    this.handle = setInterval(() => {
      this.ticks += 1;
      order.push(`tick ${this.ticks}`);
      if (this.ticks === 1) {
        const started = Date.now();
        while (Date.now() - started < 3) {
          // busy
        }
        setTimeout(() => {
          order.push('made in tick 1');
        }, 10);
      }
      if (this.ticks === 2) clearInterval(this.handle);
    }, 10);
    await this.sleep(80);
    return order;
  }

  /** What callbacks read: consts, loop consts, callback parameters, fields and shared objects. */
  @Get('closures')
  async closures(@Query('tag') tag: string) {
    const out: string[] = [];
    const label = 'const';
    for (const name of ['x', 'y', 'z']) {
      setTimeout(() => {
        out.push(`${label}:${name}`);
      }, 5);
    }
    [1, 2].forEach((n) => {
      setTimeout(() => {
        out.push(`each:${n}:${tag}`);
      }, 6);
    });
    this.counter = 1;
    setTimeout(() => {
      this.counter += 10;
      out.push(`field:${this.counter}`);
    }, 7);
    const box = { value: 1 };
    setTimeout(() => {
      out.push(`box:${box.value}`);
    }, 8);
    box.value = 2;
    setTimeout(async () => {
      out.push('async before');
      await this.sleep(1);
      out.push('async after');
    }, 9);
    setTimeout(() => {
      setTimeout(() => {
        out.push(`nested:${label}`);
      }, 30);
      out.push('outer');
    }, 40);
    setTimeout((nothing) => {
      out.push(`parameter:${typeof nothing}`);
    }, 60);
    this.counter = 2;
    await this.sleep(150);
    return { out, counter: this.counter };
  }

  /** An interval that clears itself on its third tick, and one cleared from outside. */
  @Get('interval')
  async interval() {
    this.ticks = 0;
    this.handle = setInterval(() => {
      this.ticks += 1;
      if (this.ticks === 3) clearInterval(this.handle);
    }, 10);
    const outside = setInterval(() => {
      this.counter += 1;
    }, 10);
    this.counter = 0;
    await this.sleep(35);
    clearInterval(outside);
    const stopped = this.counter;
    await this.sleep(150);
    return { ticks: this.ticks, atLeastOne: stopped >= 1, frozen: this.counter === stopped };
  }

  /** `clearTimeout`/`clearInterval` of either kind, of `undefined`, and `close()`. */
  @Get('clear')
  async clear() {
    const fired: string[] = [];
    const a = setTimeout(() => {
      fired.push('a');
    }, 10);
    setTimeout(() => {
      fired.push('b');
    }, 10);
    clearTimeout(a);
    clearTimeout(a);
    clearTimeout(undefined);
    clearInterval(undefined);
    const i = setInterval(() => {
      fired.push('i');
    }, 10);
    clearTimeout(i);
    const t = setTimeout(() => {
      fired.push('t');
    }, 10);
    clearInterval(t);
    const closed = setTimeout(() => {
      fired.push('closed');
    }, 10);
    const same = closed.close() === closed;
    await this.sleep(60);
    return { fired, same };
  }

  /** `hasRef()` through `unref()`, `ref()` and `clearTimeout()`. */
  @Get('refs')
  refs() {
    const flags: boolean[] = [];
    const t = setTimeout(() => {
      flags.push(false);
    }, 1000);
    flags.push(t.hasRef());
    const u = t.unref();
    flags.push(u === t, t.hasRef());
    t.unref();
    flags.push(t.hasRef());
    flags.push(t.ref() === t, t.hasRef());
    clearTimeout(t);
    flags.push(t.hasRef());
    const v = setTimeout(() => {
      flags.push(false);
    }, 1000).unref();
    flags.push(v.hasRef());
    clearTimeout(v);
    flags.push(v.hasRef(), v.ref().hasRef());
    return { flags, boot: this.boot?.hasRef() };
  }

  /** `refresh()`: restarts a pending timer, runs a fired one again, leaves a cleared one. */
  @Get('refresh')
  async refresh() {
    const order: string[] = [];
    const t = setTimeout(() => {
      order.push('t');
    }, 200);
    setTimeout(() => {
      order.push('u');
    }, 250);
    const f = setTimeout(() => {
      order.push('f');
    }, 5);
    const g = setTimeout(() => {
      order.push('g');
    }, 5);
    clearTimeout(g);
    const h = setTimeout(() => {
      order.push('h');
    }, 5);
    await this.sleep(100);
    const same = t.refresh() === t;
    f.refresh();
    g.refresh();
    clearTimeout(h);
    h.refresh();
    await this.sleep(300);
    return { order, same, refs: [f.hasRef(), g.hasRef(), h.hasRef()] };
  }

  /** A timer made by one request, read by a later one. */
  @Get('later/start')
  startLater() {
    this.events = [];
    setTimeout(() => {
      this.events.push('later');
    }, 30);
    this.events.push('started');
    return this.events;
  }

  @Get('later/read')
  async readLater() {
    await this.sleep(100);
    return this.events;
  }

  /** The unref()ed interval of `onModuleInit` ticks all the same. */
  @Get('boot')
  async bootTimer() {
    await this.sleep(60);
    return { ticking: this.bootTicks > 0, ref: this.boot?.hasRef() };
  }
}
