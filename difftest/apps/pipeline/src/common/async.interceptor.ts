import { CallHandler, ExecutionContext, Injectable, NestInterceptor } from '@nestjs/common';
import { Observable } from 'rxjs';
import { map } from 'rxjs/operators';
import { TraceService } from '../core/trace.service';

/** A method interceptor with an async `intercept()`. */
@Injectable()
export class AsyncInterceptor implements NestInterceptor {
  constructor(private readonly trace: TraceService) {}

  async intercept(context: ExecutionContext, next: CallHandler): Promise<Observable<unknown>> {
    await Promise.resolve(null);
    this.trace.add('interceptor:async');
    return next.handle().pipe(map((value) => ({ async: value })));
  }
}
