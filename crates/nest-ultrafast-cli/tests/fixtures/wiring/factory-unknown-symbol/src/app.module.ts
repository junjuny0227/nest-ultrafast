import { Module } from '@nestjs/common';
import { PREFIX } from './tokens';

@Module({
  providers: [
    { provide: 'NAME', useValue: 'cats' },
    { provide: 'GREETING', useFactory: (name: string, prefix: string) => `${prefix}${name}`, inject: ['NAME', PREFIX] },
  ],
})
export class AppModule {}
