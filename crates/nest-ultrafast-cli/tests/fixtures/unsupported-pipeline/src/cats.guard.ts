import { CanActivate, ExecutionContext, Injectable } from '@nestjs/common';

@Injectable()
export class TypeGuard implements CanActivate {
  canActivate(context: ExecutionContext): boolean {
    return context.switchToRpc() !== undefined;
  }
}
