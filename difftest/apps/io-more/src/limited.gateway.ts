import { ArgumentsHost, CallHandler, Catch, ExceptionFilter, ExecutionContext, Injectable, NestInterceptor, UseFilters, UseInterceptors } from '@nestjs/common';
import { SkipThrottle } from '@nestjs/throttler';
import { BaseWsExceptionFilter, MessageBody, SubscribeMessage, WebSocketGateway, WsException } from '@nestjs/websockets';
import type { GatewayMetadata } from '@nestjs/websockets';
import { Observable } from 'rxjs';
import { tap } from 'rxjs/operators';

/** Written for HTTP: here the "response" is the message, and there may be none. */
@Injectable()
export class StatusInterceptor implements NestInterceptor {
  intercept(context: ExecutionContext, next: CallHandler): Observable<unknown> {
    const response = context.switchToHttp().getResponse();
    return next.handle().pipe(tap(() => console.log(`status ${response.statusCode}`)));
  }
}

@Catch(WsException)
export class OwnFilter implements ExceptionFilter {
  catch(exception: WsException, host: ArgumentsHost) {
    host.switchToWs().getClient().emit('own', exception.message);
  }
}

// An option that is not here is not one that is set.
const options: GatewayMetadata = { namespace: 'limited' };

/** The guard of every route counts requests: this gateway is not for it. */
@SkipThrottle()
@UseFilters(BaseWsExceptionFilter)
@WebSocketGateway(options)
export class LimitedGateway {
  @SubscribeMessage('free')
  free(@MessageBody() data: unknown) {
    return data ?? 'nothing';
  }

  @UseInterceptors(StatusInterceptor)
  @SubscribeMessage('status')
  status(@MessageBody() data: unknown) {
    return data;
  }

  @SubscribeMessage('refused')
  refused(@MessageBody() text: string) {
    if (!text) throw new Error('no text');
    throw new WsException(text);
  }

  @UseFilters(new BaseWsExceptionFilter(), new OwnFilter())
  @SubscribeMessage('own-first')
  ownFirst() {
    throw new WsException('own first');
  }

  @UseFilters(new OwnFilter(), new BaseWsExceptionFilter())
  @SubscribeMessage('base-first')
  baseFirst() {
    throw new WsException('base first');
  }
}
