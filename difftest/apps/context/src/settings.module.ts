import { DynamicModule, Module } from '@nestjs/common';

// A dynamic module the application imports through a `const` (app.module.ts), as the
// official sample 18-context does: `app.select(SETTINGS)` finds it by that object.
@Module({})
export class SettingsModule {
  static register(label: string, size: number): DynamicModule {
    return {
      module: SettingsModule,
      providers: [
        { provide: 'SETTINGS_LABEL', useValue: label },
        { provide: 'SETTINGS_SIZE', useFactory: () => size * 2 },
      ],
      exports: ['SETTINGS_LABEL', 'SETTINGS_SIZE'],
    };
  }
}
