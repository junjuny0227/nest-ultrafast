import { Controller, Get, Post } from '@nestjs/common';
import { AuditLog } from '../core/audit-log';

/** `@Controller()`: `/api/v1` under the prefix. */
@Controller()
export class RootController {
  constructor(private readonly audit: AuditLog) {}

  @Get()
  index() {
    return { root: true };
  }

  @Get('log')
  log() {
    return this.audit.list();
  }
}

/** Excluded as `'health'` (every method): `/health`, but not `/health/deep`. */
@Controller('health')
export class HealthController {
  @Get()
  check() {
    return 'ok';
  }

  @Post()
  ping() {
    return { pong: true };
  }

  @Get('deep')
  deep() {
    return 'deep';
  }
}

/** Excluded as `'legacy/*'` (converted to `legacy/{*path}`): sub-paths, not `/legacy` itself. */
@Controller('legacy')
export class LegacyController {
  @Get()
  index() {
    return 'legacy index';
  }

  @Get('a/b')
  nested() {
    return 'legacy nested';
  }
}

/** Excluded as `'Mixed/Case/'`: matched without case and trailing slash. */
@Controller('mixed')
export class MixedController {
  @Get('case')
  get() {
    return 'mixed case';
  }

  @Get('case/more')
  more() {
    return 'mixed case more';
  }
}
