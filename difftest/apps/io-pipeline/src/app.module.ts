import { Module } from '@nestjs/common';
import { AnswersGateway } from './answers.gateway.js';
import { AroundGateway, StampPipe } from './around.gateway.js';
import { FirstGateway, HooksGateway, SecondGateway } from './hooks.gateway.js';
import { AnyGateway } from './any.gateway.js';

@Module({
  providers: [AnswersGateway, AroundGateway, StampPipe, FirstGateway, SecondGateway, HooksGateway, AnyGateway],
})
export class AppModule {}
