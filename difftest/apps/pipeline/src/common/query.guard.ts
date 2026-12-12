import { CanActivate, ExecutionContext, Injectable } from '@nestjs/common';

/** A method guard instance: `request.query` is Express's getter. */
@Injectable()
export class QueryGuard implements CanActivate {
  canActivate(context: ExecutionContext): boolean {
    const request = context.switchToHttp().getRequest();
    return request.query.block !== 'yes';
  }
}
