import { Module } from '@nestjs/common';
import { CodesController } from './codes.controller';
import { ErrorsController } from './errors.controller';
import { ExceptionsService } from './exceptions.service';
import { TryController } from './try.controller';

@Module({
  controllers: [TryController, ErrorsController, CodesController],
  providers: [ExceptionsService],
})
export class AppModule {}
