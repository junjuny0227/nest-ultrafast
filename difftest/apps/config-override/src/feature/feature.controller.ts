import { Controller, Get } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';

@Controller('feature')
export class FeatureController {
  constructor(private readonly config: ConfigService) {}

  @Get()
  read() {
    return { region: this.config.get('region.name'), fromLoad: this.config.get('fromLoad'), shared: this.config.get('SHARED', 'default') };
  }
}
