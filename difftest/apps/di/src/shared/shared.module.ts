import { Module } from '@nestjs/common';
import { CoreModule } from '../core/core.module';

/** Re-exports CoreModule: whoever imports SharedModule sees LoggerService. */
@Module({
  imports: [CoreModule],
  exports: [CoreModule],
})
export class SharedModule {}
