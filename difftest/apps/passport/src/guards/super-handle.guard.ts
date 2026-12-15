import { ExecutionContext, Injectable } from '@nestjs/common';
import { AuthGuard } from '@nestjs/passport';

/** Calls the default `handleRequest` and adds to the user. */
@Injectable()
export class SuperHandleGuard extends AuthGuard('jwt') {
  handleRequest(err: any, user: any, info: any, context: ExecutionContext, status: any) {
    const checked = super.handleRequest(err, user, info, context, status);
    return { ...checked, checked: true };
  }
}
