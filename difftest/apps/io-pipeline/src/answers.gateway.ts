import { BadRequestException } from '@nestjs/common';
import { Ack, ConnectedSocket, MessageBody, SubscribeMessage, WebSocketGateway, WsException, type WsResponse } from '@nestjs/websockets';
import { from, interval, Observable, of } from 'rxjs';
import { map, take } from 'rxjs/operators';
import { Socket } from 'socket.io';

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** What a handler may return, and what it may throw. */
@WebSocketGateway({ namespace: 'answers' })
export class AnswersGateway {
  @SubscribeMessage('echo')
  echo(@MessageBody() data: any): any {
    return data;
  }

  @SubscribeMessage('nothing')
  nothing(): void {}

  @SubscribeMessage('null')
  null(): null {
    return null;
  }

  @SubscribeMessage('zero')
  zero(): number {
    return 0;
  }

  @SubscribeMessage('false')
  false(): boolean {
    return false;
  }

  @SubscribeMessage('empty')
  empty(): string {
    return '';
  }

  @SubscribeMessage('event')
  event(@MessageBody() data: any): WsResponse<any> {
    return { event: 'answer', data };
  }

  @SubscribeMessage('event-empty')
  eventEmpty(): { event: string; data: number } {
    return { event: '', data: 1 };
  }

  @SubscribeMessage('event-reserved')
  eventReserved(): WsResponse<number> {
    return { event: 'disconnect', data: 1 };
  }

  @SubscribeMessage('later')
  async later(@MessageBody() ms: number): Promise<string> {
    await sleep(ms);
    return `after ${ms}`;
  }

  @SubscribeMessage('events')
  events(): Observable<WsResponse<number>> {
    return from([1, 2, 3]).pipe(map((data) => ({ event: 'events', data })));
  }

  // Each of them would acknowledge: the first does.
  @SubscribeMessage('values')
  values(): Observable<number> {
    return of(7, 8, 9);
  }

  @SubscribeMessage('ticks')
  ticks(): Observable<WsResponse<number>> {
    return interval(30).pipe(
      take(3),
      map((tick) => ({ event: 'tick', data: tick })),
    );
  }

  @SubscribeMessage('ticks-forever')
  forever(): Observable<WsResponse<number>> {
    return interval(20).pipe(
      map((tick) => {
        console.log(`tick ${tick}`);
        return { event: 'tick', data: tick };
      }),
    );
  }

  @SubscribeMessage('refused')
  refused(): void {
    throw new WsException('no such thing');
  }

  @SubscribeMessage('refused-object')
  refusedObject(): void {
    throw new WsException({ code: 7, reason: 'closed' });
  }

  @SubscribeMessage('refused-later')
  async refusedLater(): Promise<void> {
    await sleep(1);
    throw new WsException('no such thing, later');
  }

  @SubscribeMessage('failed')
  failed(): void {
    throw new Error('secret');
  }

  @SubscribeMessage('bad-request')
  badRequest(): void {
    throw new BadRequestException('an answer for HTTP');
  }

  @SubscribeMessage('events-refused')
  eventsRefused(): Observable<number> {
    return from([1, 2, 3]).pipe(
      map((item) => {
        if (item === 3) throw new WsException('three is refused');
        return item;
      }),
    );
  }

  @SubscribeMessage('plain')
  plain(client: Socket, data: any): any {
    return [client.connected, data === undefined ? 'no data' : data];
  }

  @SubscribeMessage('plain-ack')
  plainAck(client: Socket, data: any, ack: (value: string) => void): string {
    ack('by the third parameter');
    return 'returned';
  }

  @SubscribeMessage('ack-type')
  ackType(@Ack() ack: any): WsResponse<string> {
    return { event: 'ack-type', data: typeof ack };
  }

  @SubscribeMessage('two-emits')
  twoEmits(@ConnectedSocket() client: Socket): string {
    client.emit('first', 1);
    client.emit('second', 2);
    return 'third';
  }

  // Both listen.
  @SubscribeMessage('twice')
  twiceOne(): WsResponse<number> {
    return { event: 'twice', data: 1 };
  }

  @SubscribeMessage('twice')
  twiceTwo(): WsResponse<number> {
    return { event: 'twice', data: 2 };
  }

  @SubscribeMessage(5)
  number(): string {
    return 'a number is its text';
  }

  @SubscribeMessage('leaving')
  leaving(@ConnectedSocket() client: Socket): string {
    client.disconnect();
    return 'nobody hears this';
  }

  @SubscribeMessage('disconnecting')
  disconnecting(@ConnectedSocket() client: Socket, @MessageBody() reason: string): void {
    console.log(`disconnecting: ${reason}, ${client.rooms.size} room, connected: ${client.connected}`);
  }

  @SubscribeMessage('disconnect')
  disconnect(): void {
    console.log('this is never heard');
  }

  @SubscribeMessage('error')
  error(@MessageBody() error: Error): void {
    console.log(`error: ${error.message}`);
  }
}
