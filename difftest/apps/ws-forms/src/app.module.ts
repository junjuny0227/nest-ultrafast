import { Controller, Module, Param, Post } from '@nestjs/common';
import { ClassGateway, RolesGuard } from './class.gateway.js';
import { ErrorsGateway } from './errors.gateway.js';
import { EventsGateway } from './events.gateway.js';
import { DecoratedGateway, RestGateway } from './hooks.gateway.js';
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
  controllers: [TellController],
  providers: [{ provide: 'ROOMS', useClass: RoomsGateway }, RoomsService, ClassGateway, RolesGuard, ErrorsGateway, KindsGateway, RestGateway, DecoratedGateway, EventsGateway],
})
export class AppModule {}
