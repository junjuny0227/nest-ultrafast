import { Controller, Module, Param, Post } from '@nestjs/common';
import { EventEmitterModule } from '@nestjs/event-emitter';
import { ScheduleModule } from '@nestjs/schedule';
import { FirstGateway, SecondGateway, SharedController, SharedService } from './base.gateway.js';
import { ClassGateway, RolesGuard } from './class.gateway.js';
import { ErrorsGateway } from './errors.gateway.js';
import { EventsGateway } from './events.gateway.js';
import { DecoratedGateway, RestGateway } from './hooks.gateway.js';
import { JobsGateway } from './jobs.gateway.js';
import { KindsGateway } from './kinds.gateway.js';
import { RoomsGateway, RoomsService } from './rooms.gateway.js';

@Controller('tell')
class TellController {
  constructor(private readonly rooms: RoomsService) {}

  @Post(':text')
  tell(@Param('text') text: string): void {
    this.rooms.tell(text);
  }
}

@Module({
  imports: [EventEmitterModule.forRoot(), ScheduleModule.forRoot()],
  controllers: [TellController, SharedController],
  providers: [{ provide: 'ROOMS', useClass: RoomsGateway }, RoomsService, ClassGateway, RolesGuard, ErrorsGateway, KindsGateway, RestGateway, DecoratedGateway, EventsGateway, JobsGateway, SharedService, FirstGateway, SecondGateway],
})
export class AppModule {}
