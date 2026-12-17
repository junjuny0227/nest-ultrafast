import { Body, Controller, Get, Inject, Param, Post } from '@nestjs/common';
import { ZoneService } from './zone.service';

export const CLOCK = 'CLOCK';

@Controller('zone')
export class ZoneController {
  constructor(
    private readonly zone: ZoneService,
    @Inject(CLOCK) private readonly clock: string,
  ) {}

  @Get(':name')
  greet(@Param('name') name: string) {
    return { greeting: this.zone.greet(name), clock: this.clock };
  }

  @Post()
  echo(@Body() body: Record<string, unknown>) {
    return { received: body };
  }
}
