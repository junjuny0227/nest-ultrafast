import { CanActivate, ExecutionContext, Injectable } from '@nestjs/common';

/** Sets `request.user` from the headers, as a passport guard would. */
@Injectable()
export class AuthGuard implements CanActivate {
  canActivate(context: ExecutionContext): boolean {
    const request = context.switchToHttp().getRequest();
    const email = request.headers['x-email'];
    if (email === 'blocked@example.com') {
      return false;
    }
    if (email) {
      request.user = { email, name: request.headers['x-name'] ?? 'anonymous', id: request.headers['x-id'] };
    }
    request.trace = 'guard';
    return true;
  }
}
