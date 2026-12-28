import {
  ArgumentMetadata,
  ArgumentsHost,
  CallHandler,
  CanActivate,
  Catch,
  ExecutionContext,
  Injectable,
  NestInterceptor,
  PipeTransform,
  SetMetadata,
  UseFilters,
  UseGuards,
  UseInterceptors,
  UsePipes,
  ValidationPipe,
} from '@nestjs/common';
import { Reflector } from '@nestjs/core';
import { Ack, BaseWsExceptionFilter, ConnectedSocket, MessageBody, SubscribeMessage, WebSocketGateway, WsException } from '@nestjs/websockets';
import { IsInt, IsString, Min } from 'class-validator';
import { Observable, of } from 'rxjs';
import { map, tap } from 'rxjs/operators';
import { Socket } from 'socket.io';

class OrderDto {
  @IsString()
  item: string;

  @IsInt()
  @Min(1)
  count: number;
}

@Injectable()
class RoleGuard implements CanActivate {
  constructor(private readonly reflector: Reflector) {}

  canActivate(context: ExecutionContext): boolean {
    const role = this.reflector.get<string>('role', context.getHandler());
    const client = context.switchToWs().getClient<Socket>();
    console.log(`guard: ${context.getType()} ${context.getHandler().name} ${role} for ${client.handshake.auth.role ?? 'nobody'}`);
    return !role || client.handshake.auth.role === role;
  }
}

@Injectable()
class WrapInterceptor implements NestInterceptor {
  intercept(context: ExecutionContext, next: CallHandler): Observable<any> {
    console.log(`before ${context.switchToWs().getPattern()}`);
    return next.handle().pipe(
      map((value) => ({ wrapped: value })),
      tap(() => console.log('after')),
    );
  }
}

@Injectable()
class AnswerInterceptor implements NestInterceptor {
  intercept(): Observable<string> {
    return of('from the interceptor');
  }
}

@Injectable()
export class StampPipe implements PipeTransform {
  transform(value: any, metadata: ArgumentMetadata): any {
    if (metadata.type !== 'body') return value;
    if (value === 'bad') throw new WsException('the pipe refuses');
    return `${value} (${metadata.type})`;
  }
}

@Catch(WsException)
class TellFilter extends BaseWsExceptionFilter {
  catch(exception: WsException, host: ArgumentsHost): void {
    const client = host.switchToWs().getClient<Socket>();
    client.emit('told', { error: exception.getError(), data: host.switchToWs().getData() });
  }
}

@Catch()
class AllFilter extends BaseWsExceptionFilter {
  catch(exception: any, host: ArgumentsHost): void {
    console.log('the filter for all');
    super.catch(exception, host);
  }
}

@WebSocketGateway({ namespace: 'around' })
export class AroundGateway {
  @UseGuards(RoleGuard)
  @SetMetadata('role', 'admin')
  @SubscribeMessage('guarded')
  guarded(@MessageBody() data: any): string {
    return `for an admin: ${data}`;
  }

  @UseInterceptors(WrapInterceptor)
  @SubscribeMessage('wrapped')
  wrapped(@MessageBody() data: any): any {
    return data;
  }

  @UseInterceptors(AnswerInterceptor)
  @SubscribeMessage('answered')
  answered(): string {
    return 'never';
  }

  @UsePipes(StampPipe)
  @SubscribeMessage('stamped')
  stamped(@MessageBody() data: string, @ConnectedSocket() client: Socket, @Ack() ack: (value: string) => void): void {
    ack(`${data}, ${client.connected}`);
  }

  @UsePipes(new ValidationPipe({ transform: true, exceptionFactory: (errors) => new WsException(errors.map((error) => error.property)) }))
  @SubscribeMessage('order')
  order(@MessageBody() order: OrderDto): string {
    return `${order.count} of ${order.item}, ${order instanceof OrderDto}`;
  }

  @UseFilters(TellFilter)
  @SubscribeMessage('told')
  told(@MessageBody() data: any): void {
    throw new WsException(`told: ${data}`);
  }

  @UseFilters(TellFilter)
  @SubscribeMessage('not-told')
  notTold(): void {
    throw new Error('not for this filter');
  }

  @UseFilters(AllFilter)
  @SubscribeMessage('all')
  all(): void {
    throw new WsException('for all');
  }

  @UseGuards(RoleGuard)
  @UseInterceptors(WrapInterceptor)
  @SetMetadata('role', 'admin')
  @SubscribeMessage('all-of-it')
  allOfIt(@MessageBody() data: any): any {
    return data;
  }
}
