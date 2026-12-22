import { Injectable } from '@nestjs/common';
import { Cron } from '@nestjs/schedule';
import { ALIAS, CRONS, EMPTY_ZONE, REPORT_CRON, REPORT_ZONE, UNSET_CRON, UNSET_ZONE } from './settings';

/** `@Cron()` jobs whose expression and zone are module-level values (./settings.ts). */
@Injectable()
export class EnvJobs {
  private readonly ran: string[] = [];
  private ticks = 0;

  @Cron(REPORT_CRON, { name: 'env-report', timeZone: REPORT_ZONE, disabled: true })
  report() {
    this.ran.push('report');
  }

  @Cron(ALIAS, { name: 'env-empty-zone', timeZone: EMPTY_ZONE, disabled: true })
  emptyZone() {
    this.ran.push('empty zone');
  }

  @Cron(UNSET_CRON, { name: 'env-unset', timeZone: UNSET_ZONE, disabled: true })
  unset() {
    this.ran.push('unset');
  }

  @Cron(process.env['DYNAMIC_INLINE_CRON'] ?? '0 0 11 1 1 *', { name: 'env-inline', disabled: true })
  inline() {
    this.ran.push('inline');
  }

  @Cron(CRONS.yearly, { name: 'const-object', timeZone: 'Asia/Seoul', disabled: true })
  constant() {
    this.ran.push('constant');
  }

  /** Every second with the environment of the difftest, every new year without it. */
  @Cron(process.env.DYNAMIC_TICKING_CRON || '0 0 0 1 1 *', { name: 'env-ticking' })
  ticking() {
    this.ticks += 1;
  }

  ranSoFar() {
    return [...this.ran];
  }

  ticked() {
    return this.ticks;
  }
}
