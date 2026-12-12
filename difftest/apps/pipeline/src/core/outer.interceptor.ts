import { CallHandler, ExecutionContext, Injectable, NestInterceptor } from '@nestjs/common';
import { Observable } from 'rxjs';
import { map, tap } from 'rxjs/operators';
import { TraceService } from './trace.service';

/** An APP_INTERCEPTOR, registered before the `useGlobalInterceptors()` one. */
@Injectable()
export class OuterInterceptor implements NestInterceptor {
  constructor(private readonly trace: TraceService) {}

  intercept(context: ExecutionContext, next: CallHandler): Observable<unknown> {
    const request = context.switchToHttp().getRequest();
    const name = context.getHandler().name;
    if (name !== 'take') {
      this.trace.add(`interceptor:app:before ${name}`);
    }
    return next.handle().pipe(
      map((body) => (request.headers['x-wrap'] === 'on' ? { app: body } : body)),
      tap(() => {
        if (name !== 'take') {
          this.trace.add(`interceptor:app:after ${name}`);
        }
      }),
    );
  }
}
