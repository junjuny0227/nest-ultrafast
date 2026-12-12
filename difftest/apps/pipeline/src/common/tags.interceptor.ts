import { CallHandler, ExecutionContext, Injectable, NestInterceptor } from '@nestjs/common';
import { Reflector } from '@nestjs/core';
import { Observable } from 'rxjs';
import { map } from 'rxjs/operators';

/** A controller interceptor: merges `@Tags()` of the handler and the class. */
@Injectable()
export class TagsInterceptor implements NestInterceptor {
  constructor(private readonly reflector: Reflector) {}

  intercept(context: ExecutionContext, next: CallHandler): Observable<unknown> {
    const tags = this.reflector.getAllAndMerge('tags', [context.getHandler(), context.getClass()]);
    const note = this.reflector.getAllAndOverride('note', [context.getHandler(), context.getClass()]);
    return next.handle().pipe(map((value) => ({ value, tags, note })));
  }
}
