import { ArgumentMetadata, ArgumentsHost, BadRequestException, CallHandler, CanActivate, Catch, ExceptionFilter, ExecutionContext, Injectable, NestInterceptor, PipeTransform } from '@nestjs/common';
import { BaseWsExceptionFilter, WsException } from '@nestjs/websockets';
import type { WsResponse } from '@nestjs/websockets';
import { map, Observable, of, tap } from 'rxjs';
import type { WebSocket } from 'ws';

@Injectable()
export class AdminGuard implements CanActivate {
  canActivate(context: ExecutionContext): boolean {
    const socket = context.switchToWs();
    console.log(`guard ${context.getType()} ${socket.getPattern()} ${JSON.stringify(socket.getData())}`);
    return socket.getData()?.role === 'admin';
  }
}

@Injectable()
export class SlowGuard implements CanActivate {
  async canActivate(context: ExecutionContext): Promise<boolean> {
    await new Promise((resolve) => setTimeout(resolve, 1));
    return context.switchToWs().getData() !== 'no';
  }
}

@Injectable()
export class RefusingGuard implements CanActivate {
  canActivate(): boolean {
    throw new WsException('the guard refused');
  }
}

@Injectable()
export class TrimPipe implements PipeTransform<string, string> {
  transform(value: string, metadata: ArgumentMetadata): string {
    console.log(`pipe ${metadata.type} ${metadata.data}`);
    if (typeof value !== 'string') throw new WsException('not a text');
    return value.trim();
  }
}

@Injectable()
export class LoggingInterceptor implements NestInterceptor {
  intercept(context: ExecutionContext, next: CallHandler): Observable<any> {
    console.log(`before ${context.getHandler().name}`);
    return next.handle().pipe(tap((value) => console.log(`value ${JSON.stringify(value)}`)));
  }
}

@Injectable()
export class EnvelopeInterceptor implements NestInterceptor {
  intercept(_context: ExecutionContext, next: CallHandler): Observable<WsResponse<any>> {
    return next.handle().pipe(map((data) => ({ event: 'envelope', data })));
  }
}

@Injectable()
export class CachedInterceptor implements NestInterceptor {
  intercept(_context: ExecutionContext, _next: CallHandler): Observable<string> {
    return of('from the cache');
  }
}

@Catch(BadRequestException)
export class BadRequestFilter implements ExceptionFilter {
  catch(exception: BadRequestException, host: ArgumentsHost): void {
    const client = host.switchToWs().getClient<WebSocket>();
    client.send(JSON.stringify({ event: 'invalid', data: exception.getResponse() }));
  }
}

@Catch()
export class LoggingFilter extends BaseWsExceptionFilter {
  catch(exception: any, host: ArgumentsHost): void {
    console.log(`filter ${host.switchToWs().getPattern()}`);
    super.catch(exception, host);
  }
}
