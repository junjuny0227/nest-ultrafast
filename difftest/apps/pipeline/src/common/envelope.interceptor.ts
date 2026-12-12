import { CallHandler, ExecutionContext, Injectable, NestInterceptor } from '@nestjs/common';
import { Observable } from 'rxjs';
import { map, tap } from 'rxjs/operators';

/** A global interceptor instance, inside the APP_INTERCEPTOR one. */
@Injectable()
export class EnvelopeInterceptor implements NestInterceptor {
  intercept(context: ExecutionContext, next: CallHandler): Observable<unknown> {
    const request = context.switchToHttp().getRequest();
    const started = Date.now();
    return next.handle().pipe(
      tap(() => console.log(`${context.getClass().name}.${context.getHandler().name} took ${Date.now() - started}ms`)),
      map((body) => (request.headers['x-envelope'] === 'on' ? { envelope: body } : body)),
    );
  }
}
