import { CanActivate, ExecutionContext, Injectable, UnauthorizedException } from '@nestjs/common';
import { Reflector } from '@nestjs/core';
import { TraceService } from './trace.service';

/** An APP_GUARD: async, reads `@Public()` metadata, records every request. */
@Injectable()
export class AppGuard implements CanActivate {
  constructor(
    private readonly trace: TraceService,
    private readonly reflector: Reflector,
  ) {}

  async canActivate(context: ExecutionContext): Promise<boolean> {
    const request = context.switchToHttp().getRequest();
    const isPublic = this.reflector.get('isPublic', context.getHandler());
    if (isPublic) {
      return true;
    }
    this.trace.add(`guard:app ${request.method} ${request.url}`);
    const deny = request.headers['x-deny'];
    if (deny === 'app-throw') {
      throw new UnauthorizedException('app guard says no');
    }
    await Promise.resolve(null);
    return deny !== 'app';
  }
}
