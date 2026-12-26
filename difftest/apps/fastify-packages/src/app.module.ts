import { Module } from '@nestjs/common';
import { EventEmitterModule } from '@nestjs/event-emitter';
import { JwtModule } from '@nestjs/jwt';
import { ScheduleModule } from '@nestjs/schedule';
import { AuthController } from './auth.controller.js';
import { EventsController } from './events.controller.js';
import { Heard } from './heard.service.js';
import { JobsController } from './jobs.controller.js';
import { PetsController } from './pets.controller.js';
import { SchemasController } from './schemas.controller.js';

@Module({
  imports: [
    EventEmitterModule.forRoot(),
    JwtModule.register({ secret: 'a secret of the difftest', signOptions: { noTimestamp: true } }),
    ScheduleModule.forRoot(),
  ],
  controllers: [AuthController, EventsController, JobsController, PetsController, SchemasController],
  providers: [Heard],
})
export class AppModule {}
