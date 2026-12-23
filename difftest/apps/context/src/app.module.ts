import { Module } from '@nestjs/common';
import { AppService } from './app.service';
import { ItemsModule } from './items/items.module';
import { SettingsModule } from './settings.module';

export const SETTINGS = SettingsModule.register('ctx', 21);

@Module({
  imports: [ItemsModule, SETTINGS],
  providers: [AppService],
})
export class AppModule {}
