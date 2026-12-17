import { Module } from '@nestjs/common';
import { CLOCK, ZoneController } from './zone.controller';
import { ZoneService } from './zone.service';

@Module({
  controllers: [ZoneController],
  providers: [
    ZoneService,
    {
      provide: CLOCK,
      // A factory provider that throws inside `NestFactory.create()`.
      useFactory: () => {
        if (process.env.FAIL_CREATE === 'factory') {
          throw new Error('the clock factory failed');
        }
        return 'tick';
      },
    },
  ],
})
export class AppModule {}
