import {
  BadRequestException,
  CanActivate,
  Controller,
  ExecutionContext,
  Get,
  Header,
  HttpCode,
  Injectable,
  MessageEvent,
  NotFoundException,
  Param,
  ParseIntPipe,
  Sse,
  UseGuards,
} from '@nestjs/common';
import { Throttle, ThrottlerGuard } from '@nestjs/throttler';
import { EMPTY, Observable, interval, map, of, take } from 'rxjs';

@Injectable()
export class PassGuard implements CanActivate {
  async canActivate(context: ExecutionContext) {
    await new Promise((resolve) => setTimeout(resolve, 20));
    return context.switchToHttp().getRequest().headers['x-refuse'] !== 'yes';
  }
}

/** The same routes under every mount of main.ts (`none` has no middleware). */
@Controller(':mount')
export class EventsController {
  /** Emits while Nest subscribes: the head goes out from a microtask. */
  @Sse('of')
  of(): Observable<MessageEvent> {
    return of({ data: 'a' }, { data: 'b' });
  }

  /** The head goes out from the 0 ms timer, before the first event. */
  @Sse('later')
  later(): Observable<MessageEvent> {
    return interval(100).pipe(
      take(2),
      map((i) => ({ data: String(i) })),
    );
  }

  @Sse('empty')
  empty(): Observable<MessageEvent> {
    return EMPTY;
  }

  @Sse('async')
  async async(): Promise<Observable<MessageEvent>> {
    await new Promise((resolve) => setTimeout(resolve, 100));
    return of({ data: 'late' });
  }

  @Sse('header')
  @Header('X-Route', 'route')
  @Header('X-Fn', 'from the route')
  @Header('Referrer-Policy', 'origin')
  @Header('Cache-Control', 'public')
  @HttpCode(201)
  header(): Observable<MessageEvent> {
    return of({ data: 'h' });
  }

  /** Errors before the head: the exception filter answers. */
  @Sse('error-first')
  errorFirst(): Observable<MessageEvent> {
    return of(1).pipe(
      map(() => {
        throw new BadRequestException('first');
      }),
    );
  }

  @Sse('error-throw')
  @Header('X-Route', 'route')
  errorThrow(): Observable<MessageEvent> {
    throw new NotFoundException('nope');
  }

  @Sse('error-async')
  async errorAsync(): Promise<Observable<MessageEvent>> {
    await new Promise((resolve) => setTimeout(resolve, 100));
    throw new Error('late');
  }

  @Sse('error-after')
  errorAfter(): Observable<MessageEvent> {
    return interval(100).pipe(
      map((i) => {
        if (i === 1) throw new BadRequestException('after');
        return { data: String(i) };
      }),
    );
  }

  @Sse('guarded')
  @Header('X-Route', 'route')
  @UseGuards(PassGuard)
  guarded(): Observable<MessageEvent> {
    return of({ data: 'in' });
  }

  /**
   * A guard that sets headers: before the route's, which replace one of the same name.
   * (Each is requested once, so that `X-RateLimit-Reset` is the same on both sides.)
   */
  @Sse('throttled')
  @Header('X-Route', 'route')
  @Header('X-RateLimit-Limit', 'route')
  @UseGuards(ThrottlerGuard)
  throttled(): Observable<MessageEvent> {
    return of({ data: 't' });
  }

  @Sse('throttled-out')
  @Header('X-Route', 'route')
  @Throttle({ default: { limit: 0, ttl: 60_000 } })
  @UseGuards(ThrottlerGuard)
  throttledOut(): Observable<MessageEvent> {
    return of({ data: 't' });
  }

  @Get('throttled-plain')
  @Header('X-RateLimit-Limit', 'route')
  @UseGuards(ThrottlerGuard)
  throttledPlain() {
    return { plain: true };
  }

  @Sse('pipe/:n')
  piped(@Param('n', ParseIntPipe) n: number): Observable<MessageEvent> {
    return of({ data: String(n) });
  }

  /** An ordinary route beside them. */
  @Get('plain')
  plain() {
    return { plain: true };
  }
}
