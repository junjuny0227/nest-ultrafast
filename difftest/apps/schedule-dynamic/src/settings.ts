// Module-level values Node computes from the environment while this file loads (M17b):
// `@Cron()` reads them where its class is defined (difftest/cases/schedule-dynamic.env.json
// sets DYNAMIC_REPORT_CRON, an empty DYNAMIC_REPORT_ZONE and DYNAMIC_EMPTY_ZONE,
// DYNAMIC_INLINE_CRON and DYNAMIC_TICKING_CRON; the others stay unset).
export const REPORT_CRON = process.env.DYNAMIC_REPORT_CRON ?? '0 0 6 1 1 *';
/** Empty: `||` takes the fallback. */
export const REPORT_ZONE = process.env.DYNAMIC_REPORT_ZONE || 'Europe/London';
/** Empty: `??` keeps `''`, which cron runs in UTC. */
export const EMPTY_ZONE = process.env.DYNAMIC_EMPTY_ZONE ?? 'Asia/Tokyo';
export const UNSET_CRON = process.env.DYNAMIC_UNSET_CRON || '0 15 7 1 1 *';
export const UNSET_ZONE = process.env['DYNAMIC_UNSET_ZONE'] ?? 'America/New_York';
export const ALIAS = REPORT_CRON;
export const CRONS = { yearly: '0 45 8 1 1 *' };
