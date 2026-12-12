import { CanActivate, ExecutionContext, Injectable } from '@nestjs/common';

/** A global guard instance (`app.useGlobalGuards(new UserGuard())`): sets `request.user`. */
@Injectable()
export class UserGuard implements CanActivate {
  canActivate(context: ExecutionContext): boolean {
    const request = context.switchToHttp().getRequest();
    const name = request.headers['x-user'];
    if (name === 'nobody') {
      return false;
    }
    request.user = name ? { name, roles: [request.headers['x-role']] } : undefined;
    return true;
  }
}
