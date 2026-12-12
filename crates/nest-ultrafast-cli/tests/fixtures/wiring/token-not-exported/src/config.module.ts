import { DynamicModule, Module } from '@nestjs/common';

@Module({})
export class ConfigModule {
  static register(options: { name: string }): DynamicModule {
    return {
      module: ConfigModule,
      providers: [{ provide: 'CONFIG', useValue: options }],
      exports: [],
    };
  }
}
