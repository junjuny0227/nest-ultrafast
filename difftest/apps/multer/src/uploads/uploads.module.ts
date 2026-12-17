import { Module } from '@nestjs/common';
import { MulterModule } from '@nestjs/platform-express';
import { UploadsController } from './uploads.controller';

@Module({
  imports: [
    MulterModule.register({
      limits: { fileSize: 16, files: 3, fields: 4, fieldSize: 12, fieldNameSize: 20 },
    }),
  ],
  controllers: [UploadsController],
})
export class UploadsModule {}
