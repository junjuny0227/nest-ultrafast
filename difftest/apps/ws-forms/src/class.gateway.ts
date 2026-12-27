import { ArgumentMetadata, CallHandler, CanActivate, createParamDecorator, ExecutionContext, Injectable, NestInterceptor, ParseIntPipe, PipeTransform, SetMetadata, UseGuards, UseInterceptors, UsePipes } from '@nestjs/common';
import { Reflector } from '@nestjs/core';
import { MessageBody, SubscribeMessage, WebSocketGateway, WsException } from '@nestjs/websockets';
import { EMPTY, filter, from, interval, map, Observable, of, take, tap } from 'rxjs';
import type { WebSocket } from 'ws';

const Roles = (...roles: string[]) => SetMetadata('roles', roles);

const Event = createParamDecorator((prefix: string, context: ExecutionContext) => `${prefix}${context.switchToWs().getPattern()}`);

@Injectable()
export class RolesGuard implements CanActivate {
  constructor(private readonly reflector: Reflector) {}

  canActivate(context: ExecutionContext): boolean {
    const roles = this.reflector.getAllAndOverride<string[]>('roles', [context.getHandler(), context.getClass()]);
    const client = context.switchToWs().getClient<WebSocket & { role?: string }>();
    client.role = client.role ?? 'guest';
    console.log(context.getType() === 'ws', context.getClass().name, context.getHandler().name, roles.join('|'));
    return roles.includes(client.role);
  }
}

@Injectable()
class SeenPipe implements PipeTransform {
  // It gets the client of a handler without decorators, too.
  transform(value: any, metadata: ArgumentMetadata): any {
    console.log(`class pipe ${metadata.type} ${metadata.data} ${metadata.type === 'body' ? JSON.stringify(value) : typeof value}`);
    return value;
  }
}

@Injectable()
class EvenInterceptor implements NestInterceptor {
  async intercept(_context: ExecutionContext, next: CallHandler): Promise<Observable<any>> {
    await null;
    return next.handle().pipe(filter((value) => value % 2 === 0), take(2));
  }
}

@Injectable()
class NothingInterceptor implements NestInterceptor {
  intercept(): Observable<any> {
    return EMPTY;
  }
}

@Injectable()
class TimedInterceptor implements NestInterceptor {
  intercept(context: ExecutionContext, next: CallHandler): Observable<any> {
    console.log(`in ${context.switchToWs().getPattern()}`);
    return next.handle().pipe(tap(() => console.log('out')));
  }
}

@UseGuards(RolesGuard)
@UsePipes(SeenPipe)
@UseInterceptors(TimedInterceptor)
@Roles('guest')
@WebSocketGateway({ path: '/class' })
export class ClassGateway {
  @SubscribeMessage('plain')
  plain(_client: WebSocket, data: string): string {
    return `plain ${data}`;
  }

  @Roles('admin')
  @SubscribeMessage('admin')
  admin(): string {
    return 'admin';
  }

  @SubscribeMessage('number')
  number(@MessageBody('n', ParseIntPipe) n: number, @Event('event ') event: string): (string | number)[] {
    return [n, event];
  }

  @UseInterceptors(EvenInterceptor)
  @SubscribeMessage('even')
  even(@MessageBody() values: number[]): Observable<number> {
    return from(values);
  }

  @UseInterceptors(NothingInterceptor)
  @SubscribeMessage('empty')
  empty(): string {
    return 'not reached';
  }

  @UseInterceptors(EvenInterceptor)
  @SubscribeMessage('ticks')
  ticks(): Observable<number> {
    return interval(20);
  }

  @SubscribeMessage('nothing')
  nothing(): Observable<any> {
    return of(null, undefined, 0, false, '').pipe(map((value) => value));
  }

  @SubscribeMessage('late')
  late(@MessageBody() text: string): Promise<string> {
    return this.answer(text);
  }

  private async answer(text: string): Promise<string> {
    if (text === 'no') throw new WsException({ message: 'said no', code: 3 });
    return text;
  }
}
