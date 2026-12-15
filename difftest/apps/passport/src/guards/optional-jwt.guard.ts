import { Injectable } from '@nestjs/common';
import { AuthGuard } from '@nestjs/passport';

/** Optional authentication: no user instead of a 401, but errors of `validate` stay. */
@Injectable()
export class OptionalJwtGuard extends AuthGuard('jwt') {
  handleRequest(err: any, user: any) {
    if (err) {
      throw err;
    }
    return user || null;
  }
}
