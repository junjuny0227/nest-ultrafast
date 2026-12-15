import { Module } from '@nestjs/common';
import { JwtModule } from '@nestjs/jwt';
import { ErrorsController } from './errors.controller';
import { ErrorsService } from './errors.service';

@Module({
  imports: [JwtModule.register({ secret: 'caught-errors-secret' })],
  controllers: [ErrorsController],
  providers: [ErrorsService],
})
export class AppModule {}
