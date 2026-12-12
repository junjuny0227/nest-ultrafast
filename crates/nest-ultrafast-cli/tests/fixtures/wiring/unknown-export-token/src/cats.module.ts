import { Module } from '@nestjs/common';

@Module({
  providers: [{ provide: 'CATS', useValue: ['Tom'] }],
  exports: ['CATS', 'DOGS'],
})
export class CatsModule {}
