import { ParseIntPipe, UseFilters, UseGuards, UseInterceptors, UsePipes, ValidationPipe } from '@nestjs/common';
import { MessageBody, SubscribeMessage, WebSocketGateway, WsException } from '@nestjs/websockets';
import type { WsResponse } from '@nestjs/websockets';
import { IsInt, IsString } from 'class-validator';
import { from, Observable } from 'rxjs';
import { AdminGuard, BadRequestFilter, CachedInterceptor, EnvelopeInterceptor, LoggingFilter, LoggingInterceptor, RefusingGuard, SlowGuard, TrimPipe } from './enhancers.js';

export class CreateCatDto {
  @IsString()
  name: string;

  @IsInt()
  age: number;
}

/** Guards, pipes, interceptors and filters of message handlers. */
@WebSocketGateway({ path: '/enhanced' })
export class EnhancedGateway {
  @SubscribeMessage('bare')
  bare(): string {
    return 'bare';
  }

  @UseGuards(AdminGuard)
  @SubscribeMessage('guarded')
  guarded(): string {
    return 'guarded';
  }

  @UseGuards(SlowGuard)
  @SubscribeMessage('guarded-slowly')
  guardedSlowly(): string {
    return 'guarded slowly';
  }

  @UseGuards(RefusingGuard)
  @SubscribeMessage('guard-refuses')
  guardRefuses(): string {
    return 'not reached';
  }

  @SubscribeMessage('int')
  int(@MessageBody('id', ParseIntPipe) id: number): WsResponse<number> {
    return { event: 'int', data: id };
  }

  @SubscribeMessage('trimmed')
  trimmed(@MessageBody(TrimPipe) text: string): string {
    return text;
  }

  @UsePipes(new ValidationPipe({ transform: true }))
  @SubscribeMessage('create')
  create(@MessageBody() cat: CreateCatDto): WsResponse<any> {
    return { event: 'created', data: { cat, isDto: cat instanceof CreateCatDto } };
  }

  @UsePipes(new ValidationPipe({ exceptionFactory: (errors) => new WsException(errors.map((error) => error.property).join(', ')) }))
  @SubscribeMessage('create-checked')
  createChecked(@MessageBody() cat: CreateCatDto): string {
    return cat.name;
  }

  @UseFilters(BadRequestFilter)
  @SubscribeMessage('create-filtered')
  createFiltered(@MessageBody(new ValidationPipe()) cat: CreateCatDto): string {
    return cat.name;
  }

  @UseInterceptors(LoggingInterceptor)
  @SubscribeMessage('logged')
  logged(): string {
    console.log('handler');
    return 'logged';
  }

  @UseInterceptors(EnvelopeInterceptor)
  @SubscribeMessage('enveloped')
  enveloped(@MessageBody() data: any): any {
    return data;
  }

  @UseInterceptors(LoggingInterceptor, EnvelopeInterceptor)
  @SubscribeMessage('enveloped-events')
  envelopedEvents(): Observable<number> {
    return from([1, 2, 3]);
  }

  @UseInterceptors(CachedInterceptor)
  @SubscribeMessage('cached')
  cached(): string {
    console.log('not reached');
    return 'not reached';
  }

  @UseFilters(LoggingFilter)
  @SubscribeMessage('filtered')
  filtered(): string {
    throw new WsException('refused, and logged by a filter');
  }

  @UseFilters(LoggingFilter)
  @SubscribeMessage('filtered-events')
  filteredEvents(@MessageBody() limit: number): Observable<number> {
    return this.upTo(limit);
  }

  @UseGuards(AdminGuard)
  @UseInterceptors(LoggingInterceptor, EnvelopeInterceptor)
  @UseFilters(LoggingFilter)
  @SubscribeMessage('all')
  all(@MessageBody('name', TrimPipe) name: string): string {
    console.log('handler');
    return name;
  }

  private upTo(limit: number): Observable<number> {
    if (limit > 3) throw new WsException('too many');
    return from([1, 2, 3]);
  }
}
