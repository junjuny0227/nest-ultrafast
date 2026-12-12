import { CanActivate, ExecutionContext, Injectable } from '@nestjs/common';
import { Reflector } from '@nestjs/core';
import { TraceService } from '../core/trace.service';
import { Roles } from './metadata';

/** The cats sample's RolesGuard, with `getAllAndOverride` and a trace. */
@Injectable()
export class RolesGuard implements CanActivate {
  constructor(
    private readonly reflector: Reflector,
    private readonly trace: TraceService,
  ) {}

  canActivate(context: ExecutionContext): boolean {
    const roles = this.reflector.getAllAndOverride(Roles, [context.getHandler(), context.getClass()]);
    this.trace.add(`guard:roles ${context.getClass().name}.${context.getHandler().name}`);
    if (!roles) {
      return true;
    }
    const request = context.switchToHttp().getRequest();
    const user = request.user;
    const hasRole = () => user.roles.some((role: string) => !!roles.find((item) => item === role));
    return user && user.roles && hasRole();
  }
}
