import { Module } from '@nestjs/common';
import { BodyController } from './body.controller';
import { ErrorsController } from './errors.controller';
import { HeadersController } from './headers.controller';
import { LogicController } from './logic.controller';
import { QueryController } from './query.controller';
import { ReplyController } from './reply.controller';
import { UsersController } from './users.controller';
import { UuidController } from './uuid.controller';

@Module({
  controllers: [
    UsersController,
    QueryController,
    BodyController,
    HeadersController,
    ErrorsController,
    ReplyController,
    LogicController,
    UuidController,
  ],
})
export class AppModule {}
