import { Module } from '@nestjs/common';
import { APP_GUARD, APP_INTERCEPTOR } from '@nestjs/core';
import { AppGuard } from './app.guard';
import { OuterInterceptor } from './outer.interceptor';
import { TraceController } from './trace.controller';
import { TraceService } from './trace.service';

@Module({
  controllers: [TraceController],
  providers: [
    TraceService,
    { provide: APP_GUARD, useClass: AppGuard },
    { provide: APP_INTERCEPTOR, useClass: OuterInterceptor },
  ],
  exports: [TraceService],
})
export class CoreModule {}
