import { Module } from '@nestjs/common';
import { DefaultsController } from './defaults.controller';
import { DetectController } from './detect.controller';
import { PipesController } from './pipes.controller';
import { LimitedModule } from './limited/limited.module';
import { UploadsModule } from './uploads/uploads.module';

// No MulterModule here: the interceptors of DefaultsController get no module options.
@Module({
  imports: [UploadsModule, LimitedModule],
  controllers: [DefaultsController, PipesController, DetectController],
})
export class AppModule {}
