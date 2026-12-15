import { Module } from '@nestjs/common';
import './roles';
import { CatsController } from './cats.controller';

@Module({
  controllers: [CatsController],
  providers: [{ provide: 'OPTIONS', useValue: options() }],
})
export class AppModule {}

function options() {
  return OPTIONS;
}

const OPTIONS = { size: 1 };
