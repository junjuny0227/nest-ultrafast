import { Module } from '@nestjs/common';

@Module({
  providers: [
    { provide: 'CATS', useValue: ['Tom'] },
    { provide: 'ALIAS', useExisting: 'DOGS' },
  ],
})
export class AppModule {}
