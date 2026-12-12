import { Module } from '@nestjs/common';
import { RawUsersController, UsersController } from './users.controller';
import { UsersService } from './users.service';

@Module({
  controllers: [UsersController, RawUsersController],
  providers: [UsersService],
})
export class UsersModule {}
