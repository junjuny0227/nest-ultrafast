import { Module } from '@nestjs/common';
import { ErrorsController } from './errors.controller';
import { ExceptionsService } from './exceptions.service';
import { TryController } from './try.controller';

@Module({
  controllers: [TryController, ErrorsController],
  providers: [ExceptionsService],
})
export class AppModule {}
