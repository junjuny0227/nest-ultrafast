import { Injectable, Module } from '@nestjs/common';

@Injectable()
export class CatsService {
  constructor(private readonly logger: LoggerService) {}
}

@Injectable()
export class LoggerService {}

@Module({
  providers: [CatsService, LoggerService],
})
export class AppModule {}
