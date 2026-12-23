import { Injectable, Logger, Module, OnModuleDestroy, OnModuleInit } from '@nestjs/common';

@Injectable()
export class JobsService implements OnModuleInit, OnModuleDestroy {
  private readonly logger = new Logger(JobsService.name);

  onModuleInit() {
    this.logger.log('jobs ready');
    if (process.env.FAIL_INIT) throw new Error('the jobs failed to load');
  }

  onModuleDestroy() {
    console.log('JobsService.onModuleDestroy');
  }

  run(): string {
    return 'ran';
  }
}

@Module({})
export class OtherModule {}

@Module({
  providers: [JobsService],
})
export class AppModule {}
