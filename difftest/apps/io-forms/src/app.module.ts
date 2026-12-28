import { CallHandler, CanActivate, ExecutionContext, Injectable, Module, NestInterceptor } from '@nestjs/common';
import { APP_GUARD, APP_INTERCEPTOR } from '@nestjs/core';
import { Observable } from 'rxjs';
import { tap } from 'rxjs/operators';
import { GameGateway } from './game.gateway.js';
import { LateGateway } from './late.gateway.js';
import { ReachGateway } from './reach.gateway.js';
import { RoomService } from './room.service.js';

@Injectable()
class GlobalGuard implements CanActivate {
  canActivate(context: ExecutionContext): boolean {
    if (context.getType() !== 'ws') return true;
    const data = context.switchToWs().getData();
    return data?.forbidden !== true;
  }
}

@Injectable()
class GlobalInterceptor implements NestInterceptor {
  intercept(context: ExecutionContext, next: CallHandler): Observable<unknown> {
    const name = `${context.getClass().name}.${context.getHandler().name}`;
    // Written for HTTP: here the "request" is the client.
    const request = context.switchToHttp().getRequest();
    console.log(`${request.method} ${request.url} ${request.ip} ${request.body} ${request.user}`);
    return next.handle().pipe(tap((value) => console.log(`${name}: ${JSON.stringify(value)}`)));
  }
}

@Module({
  providers: [
    GameGateway,
    ReachGateway,
    LateGateway,
    RoomService,
    { provide: APP_GUARD, useClass: GlobalGuard },
    { provide: APP_INTERCEPTOR, useClass: GlobalInterceptor },
  ],
})
export class AppModule {}
