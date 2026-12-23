import {
  BadRequestException,
  Controller,
  Get,
  Header,
  HttpCode,
  HttpException,
  MessageEvent,
  NotFoundException,
  Sse,
} from '@nestjs/common';
import { EMPTY, Observable, filter, from, interval, map, of, take, tap, timer } from 'rxjs';

const shared = { data: 'shared' };

@Controller('events')
export class EventsController {
  private ticks = 0;
  private seen: number[] = [];

  /** Four events 150 ms apart, then the end. */
  @Sse('interval')
  interval(): Observable<MessageEvent> {
    return interval(150).pipe(
      take(4),
      map((i) => ({ data: { i } })),
    );
  }

  /**
   * Every field of a MessageEvent. Numbers and booleans as values or `data` are in
   * difftest/apps/sse-values (they stall Nest's stream before @nestjs/core 12.1.3).
   */
  @Sse('of')
  of(): Observable<MessageEvent> {
    return of(
      { data: 'a' },
      { data: { x: 1, list: [1, 'two'] } },
      { data: 'l1\nl2\r\nl3\rl4', id: 'x\ny', type: 't\r', retry: 5 },
      { comment: 'c\nd' } as unknown as MessageEvent,
      { comment: 'with data', data: 'd' } as unknown as MessageEvent,
      { data: null } as unknown as MessageEvent,
      { type: '', data: 'e' },
      { id: 7, data: 'n' } as unknown as MessageEvent,
      { data: '' },
      { data: [1, 2] },
      { data: 'unicode: 한글 ✓' },
      { retry: 1000 } as unknown as MessageEvent,
      { type: 'only-type' } as unknown as MessageEvent,
    );
  }

  /** An array's elements through `filter` and `map`, with their indexes. */
  @Sse('from')
  fromArray(): Observable<MessageEvent> {
    const words = ['zero', 'one', 'two', 'three', 'four'];
    return from(words).pipe(
      filter((word, i) => i !== 1),
      map((word, i) => ({ data: `${i}:${word}` })),
    );
  }

  @Sse('empty')
  empty(): Observable<MessageEvent> {
    return EMPTY;
  }

  @Sse('take0')
  takeNothing(): Observable<number> {
    return interval(100).pipe(take(0));
  }

  /** One event after 200 ms. */
  @Sse('timer')
  timer(): Observable<MessageEvent> {
    return timer(200).pipe(map((n) => ({ data: `timer ${n}` })));
  }

  /** An HttpException from `map` once the headers are out: an `error` event. */
  @Sse('error-after')
  errorAfter(): Observable<MessageEvent> {
    return interval(150).pipe(
      map((i) => {
        if (i === 2) throw new BadRequestException('bad');
        return { data: String(i) };
      }),
    );
  }

  /** A plain Error once the headers are out. */
  @Sse('error-plain')
  errorPlain(): Observable<MessageEvent> {
    return interval(150).pipe(
      map((i) => {
        if (i === 1) throw new Error('boom');
        return { data: String(i) };
      }),
    );
  }

  /** An HttpException with an object response. */
  @Sse('error-object')
  errorObject(): Observable<MessageEvent> {
    return interval(150).pipe(
      map((i) => {
        if (i === 1) throw new HttpException({ reason: 'teapot' }, 418);
        return { data: String(i) };
      }),
    );
  }

  /** The first value fails, before any header is out: the exception filter answers. */
  @Sse('error-first')
  errorFirst(): Observable<MessageEvent> {
    return of(1).pipe(
      map(() => {
        throw new BadRequestException('first');
      }),
    );
  }

  /** A second value fails while the first is being written. */
  @Sse('error-second')
  errorSecond(): Observable<MessageEvent> {
    return of(1, 2).pipe(
      map((n) => {
        if (n === 2) throw new BadRequestException('second');
        return { data: `n${n}` };
      }),
    );
  }

  /** The handler throws before it returns anything. */
  @Sse('error-before')
  errorBefore(): Observable<MessageEvent> {
    throw new NotFoundException('nope');
  }

  @Sse('header')
  @Header('X-Extra', 'yes')
  @Header('Cache-Control', 'public')
  @HttpCode(201)
  header(): Observable<MessageEvent> {
    return of({ data: 'h' });
  }

  @Sse('async')
  async later(): Promise<Observable<MessageEvent>> {
    await new Promise((resolve) => setTimeout(resolve, 120));
    return of({ data: 'later' }, { data: 'still' });
  }

  /** One object emitted twice: its id goes on a copy (Nest 12.1.3 and later). */
  @Sse('same-object')
  sameObject(): Observable<MessageEvent> {
    return of(shared, shared).pipe(map((event) => event));
  }

  /** Runs until the client goes away; `ticks` counts what it produced. */
  @Sse('forever')
  forever(): Observable<MessageEvent> {
    this.ticks = 0;
    return interval(200).pipe(
      tap(() => {
        this.ticks += 1;
      }),
      map((i) => ({ data: `tick ${i}` })),
    );
  }

  /** What the last `forever` stream produced, read once it should have stopped. */
  @Get('ticks')
  async ticksSoFar() {
    await new Promise((resolve) => setTimeout(resolve, 700));
    return { ticks: this.ticks };
  }

  @Sse('tap')
  tapped(): Observable<MessageEvent> {
    this.seen = [];
    return of(1, 2, 3).pipe(
      tap((n) => {
        this.seen.push(n);
      }),
      filter((n) => n !== 2),
      map((n) => ({ data: `${n} after ${this.seen.join(',')}` })),
    );
  }
}
