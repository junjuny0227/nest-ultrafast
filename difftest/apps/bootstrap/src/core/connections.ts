import { Injectable } from '@nestjs/common';
import { AuditLog } from './audit-log';

/** A provider one hierarchy level above `AuditLog`, with async shutdown hooks. */
@Injectable()
export class Connections {
  private open = 2;

  constructor(private readonly audit: AuditLog) {}

  onModuleInit() {
    this.audit.record('Connections.onModuleInit');
  }

  async onModuleDestroy() {
    console.log('Connections.onModuleDestroy start');
    await Promise.resolve();
    this.open = 0;
    console.log('Connections.onModuleDestroy done');
  }

  async beforeApplicationShutdown(signal?: string) {
    console.log(`Connections.beforeApplicationShutdown ${signal} open=${this.open}`);
  }

  onApplicationShutdown() {
    console.log('Connections.onApplicationShutdown');
  }
}
