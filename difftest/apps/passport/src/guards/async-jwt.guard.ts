import { ExecutionContext, Injectable } from '@nestjs/common';
import { AuthGuard } from '@nestjs/passport';

/** An async `canActivate` that awaits the base class's. */
@Injectable()
export class AsyncJwtGuard extends AuthGuard('jwt') {
  async canActivate(context: ExecutionContext): Promise<boolean> {
    const allowed = await super.canActivate(context);
    const request = context.switchToHttp().getRequest();
    request.user = { ...request.user, allowed };
    return true;
  }
}
