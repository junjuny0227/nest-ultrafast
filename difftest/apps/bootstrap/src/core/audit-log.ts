import { Injectable } from '@nestjs/common';

/** What ran, in order: the init hooks (read over HTTP) and the shutdown hooks (stdout). */
@Injectable()
export class AuditLog {
  readonly entries: string[] = [];

  list() {
    return this.entries;
  }

  record(entry: string) {
    this.entries.push(entry);
    return this.entries.length;
  }

  onModuleInit() {
    this.record('AuditLog.onModuleInit');
  }

  onModuleDestroy() {
    console.log('AuditLog.onModuleDestroy');
  }

  beforeApplicationShutdown(signal?: string) {
    console.log(`AuditLog.beforeApplicationShutdown ${signal}`);
  }

  onApplicationShutdown(signal?: string) {
    console.log(`AuditLog.onApplicationShutdown ${signal} after ${this.entries.length} entries`);
  }
}
