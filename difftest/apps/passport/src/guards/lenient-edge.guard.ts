import { Injectable } from '@nestjs/common';
import { AuthGuard } from '@nestjs/passport';

/** A `handleRequest` that never throws: what reaches it answers 200. */
@Injectable()
export class AnyRawGuard extends AuthGuard('raw') {
  handleRequest(err: any, user: any) {
    return user || { anonymous: true };
  }
}

/** The same for passport-local's `a[b]` fields. */
@Injectable()
export class AnyNestedGuard extends AuthGuard('nested-local') {
  handleRequest(err: any, user: any) {
    return user || { anonymous: true };
  }
}
