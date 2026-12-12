import { Global, Module } from '@nestjs/common';
import { AuditLog } from './audit-log';
import { Connections } from './connections';

@Global()
@Module({
  providers: [AuditLog, Connections],
  exports: [AuditLog],
})
export class CoreModule {}
