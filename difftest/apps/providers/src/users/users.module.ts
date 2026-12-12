import { Module } from '@nestjs/common';
import { CounterModule } from '../counter/counter.module';
import { UsersController } from './users.controller';
import { UsersService } from './users.service';

@Module({
  imports: [CounterModule.register({ name: 'users', start: 100 })],
  controllers: [UsersController],
  providers: [UsersService],
})
export class UsersModule {}
