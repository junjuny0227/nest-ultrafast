import { BadGatewayException, CallHandler, ExecutionContext, Injectable, NestInterceptor } from '@nestjs/common';
import { Observable } from 'rxjs';
import { map } from 'rxjs/operators';

/** Fails before `handle()` or in its `map`, as `?mode=` says. */
@Injectable()
export class BreakInterceptor implements NestInterceptor {
  intercept(context: ExecutionContext, next: CallHandler): Observable<unknown> {
    const request = context.switchToHttp().getRequest();
    if (request.query.mode === 'before') {
      throw new BadGatewayException('broken before the handler');
    }
    return next.handle().pipe(map((value) => (request.query.mode === 'after' ? value.missing.deeper : value)));
  }
}
