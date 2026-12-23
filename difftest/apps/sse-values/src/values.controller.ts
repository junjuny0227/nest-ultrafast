import { BadRequestException, Controller, MessageEvent, Sse } from '@nestjs/common';
import { Observable, map, of } from 'rxjs';

@Controller('values')
export class ValuesController {
  /** Values that are no MessageEvent become `{ data: value }`; `data` that is no string is JSON. */
  @Sse('of')
  values(): Observable<unknown> {
    return of('a', 7, true, { data: 5 }, { data: false }, { data: 1.5e-7 }, { data: 'text' }, { data: { n: 1 } });
  }

  /** A plain Error once the headers are out: `Internal server error`, and Nest logs it. */
  @Sse('error-plain')
  errorPlain(): Observable<MessageEvent> {
    return of(1, 2).pipe(
      map((n) => {
        if (n === 2) throw new Error('boom');
        return { data: `n${n}` };
      }),
    );
  }

  /** A TypeError once the headers are out. */
  @Sse('error-type')
  errorType(): Observable<MessageEvent> {
    return of(1, 2).pipe(
      map((n) => {
        if (n === 2) throw new TypeError('not a thing');
        return { data: `n${n}` };
      }),
    );
  }

  /** An HttpException once the headers are out: its message, no log line. */
  @Sse('error-http')
  errorHttp(): Observable<MessageEvent> {
    return of(1, 2).pipe(
      map((n) => {
        if (n === 2) throw new BadRequestException(['first', 'second']);
        return { data: `n${n}` };
      }),
    );
  }
}
