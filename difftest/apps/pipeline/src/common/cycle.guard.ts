import { CanActivate, ExecutionContext, Injectable } from '@nestjs/common';

/** Makes the body contain itself before the global ValidationPipe reads it. */
@Injectable()
export class CycleGuard implements CanActivate {
  canActivate(context: ExecutionContext): boolean {
    const request = context.switchToHttp().getRequest();
    request.body.held = request.body;
    return true;
  }
}
