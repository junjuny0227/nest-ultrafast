import { Module } from '@nestjs/common';
import { MulterModule } from '@nestjs/platform-express';
import { LimitedController } from './limited.controller';
import { LimitsModule } from './limits.module';
import { LimitsService } from './limits.service';

@Module({
  imports: [
    LimitsModule,
    MulterModule.registerAsync({
      imports: [LimitsModule],
      useFactory: async (limits: LimitsService) => ({
        limits: {
          fileSize: limits.get('uploads')?.maxSize,
          parts: limits.get('uploads')?.maxParts,
          fieldNestingDepth: 2,
          fieldArrayIndexLimit: 3,
        },
      }),
      inject: [LimitsService],
    }),
  ],
  controllers: [LimitedController],
})
export class LimitedModule {}
