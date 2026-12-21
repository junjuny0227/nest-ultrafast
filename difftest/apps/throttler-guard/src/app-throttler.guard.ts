import { ExecutionContext, HttpException, HttpStatus, Injectable } from '@nestjs/common';
import { ThrottlerException, ThrottlerGuard, ThrottlerLimitDetail } from '@nestjs/throttler';

@Injectable()
export class AppThrottlerGuard extends ThrottlerGuard {
  private skipped = 0;

  // `x-api-key` callers are not limited; everyone else goes through the package's guard.
  async canActivate(context: ExecutionContext): Promise<boolean> {
    const request = context.switchToHttp().getRequest();
    if (request.headers['x-api-key'] === 'internal') return true;
    return super.canActivate(context);
  }

  // A client header names the tracker; without one, the package's (the IP).
  protected async getTracker(req: Record<string, any>): Promise<string> {
    const client = req.headers['x-client'];
    if (typeof client === 'string' && client !== '') return `client:${client}`;
    return super.getTracker(req);
  }

  // One key per client and throttler, across every route (the default is per route).
  protected generateKey(context: ExecutionContext, suffix: string, name: string): string {
    return `${name}|${suffix}`;
  }

  // Called first on every request (its `ExecutionContext` unused); never skips.
  protected async shouldSkip(context: ExecutionContext): Promise<boolean> {
    this.skipped++;
    return false;
  }

  protected async getErrorMessage(context: ExecutionContext, detail: ThrottlerLimitDetail): Promise<string> {
    return `Too many requests (${detail.totalHits} of ${detail.limit} in ${detail.ttl / 1000} s, retry in ${detail.timeToBlockExpire} s)`;
  }

  protected async throwThrottlingException(context: ExecutionContext, detail: ThrottlerLimitDetail): Promise<void> {
    if (detail.tracker === 'client:teapot') {
      throw new HttpException({ error: 'teapot', tracker: detail.tracker, hits: detail.totalHits }, HttpStatus.I_AM_A_TEAPOT);
    }
    if (detail.tracker === 'client:lenient') {
      // Not thrown: the guard goes on and lets the request through.
      return;
    }
    await super.throwThrottlingException(context, detail);
  }
}
