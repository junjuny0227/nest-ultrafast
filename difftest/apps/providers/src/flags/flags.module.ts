import { DynamicModule, Module } from '@nestjs/common';
import { Flags } from '../tokens';

@Module({})
export class FlagsModule {
  static forRoot(flags: Flags): DynamicModule {
    return {
      module: FlagsModule,
      global: true,
      providers: [{ provide: 'FLAGS', useValue: flags }],
      exports: ['FLAGS'],
    };
  }
}
