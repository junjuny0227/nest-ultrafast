import { BadRequestException } from '@nestjs/common';
import { ConnectedSocket, MessageBody, OnGatewayConnection, OnGatewayDisconnect, OnGatewayInit, SubscribeMessage, WebSocketGateway, WebSocketServer, WsException } from '@nestjs/websockets';
import type { WsResponse } from '@nestjs/websockets';
import type { IncomingMessage } from 'node:http';
import { from, interval, map, Observable, of, take } from 'rxjs';
import type { Server, WebSocket } from 'ws';

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** What handlers return, throw and send. */
@WebSocketGateway({ path: '/ws' })
export class ResultsGateway implements OnGatewayInit, OnGatewayConnection, OnGatewayDisconnect {
  @WebSocketServer()
  server: Server;

  afterInit(server: Server): void {
    console.log(`afterInit ${server === this.server}`);
  }

  handleConnection(client: WebSocket, request: IncomingMessage): void {
    console.log(`connected ${request.url} ${client.readyState}`);
  }

  handleDisconnect(client: WebSocket, reason?: string): void {
    console.log(`disconnected ${reason} ${client.readyState}`);
  }

  @SubscribeMessage('events')
  events(): Observable<WsResponse<number>> {
    return from([1, 2, 3]).pipe(map((item) => ({ event: 'events', data: item })));
  }

  @SubscribeMessage('text')
  text(): string {
    return 'hello';
  }

  @SubscribeMessage('empty')
  empty(): string {
    return '';
  }

  @SubscribeMessage('echo')
  echo(@MessageBody() data: any): WsResponse<any> {
    return { event: 'echo', data };
  }

  @SubscribeMessage('object')
  object(): { a: number; b?: string } {
    return { a: 1, b: undefined };
  }

  @SubscribeMessage('nothing')
  nothing(): void {
    console.log('nothing ran');
  }

  @SubscribeMessage('null')
  none(): null {
    return null;
  }

  @SubscribeMessage('zero')
  zero(): number {
    return 0;
  }

  @SubscribeMessage('false')
  no(): boolean {
    return false;
  }

  @SubscribeMessage('later')
  async later(@MessageBody() data: any): Promise<any> {
    return data;
  }

  @SubscribeMessage('awaited')
  async awaited(@MessageBody() data: any): Promise<WsResponse<any>> {
    await sleep(1);
    return { event: 'awaited', data };
  }

  @SubscribeMessage('later-events')
  async laterEvents(): Promise<Observable<number>> {
    return of(1, 2);
  }

  @SubscribeMessage('slow')
  async slow(@MessageBody() ms: number): Promise<WsResponse<number>> {
    await sleep(ms);
    return { event: 'slow', data: ms };
  }

  @SubscribeMessage('ticks')
  ticks(): Observable<WsResponse<number>> {
    return interval(30).pipe(
      take(3),
      map((tick) => ({ event: 'tick', data: tick })),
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

  @SubscribeMessage('events-failed')
  eventsFailed(): Observable<number> {
    return of(1).pipe(
      map(() => {
        throw new Error('in the stream');
      }),
    );
  }

  @SubscribeMessage('name')
  name(@MessageBody('name') name: string): WsResponse<string> {
    return { event: 'name', data: name === undefined ? 'no name' : name };
  }

  // As sample 16's: no decorators, the client first and the data second.
  @SubscribeMessage('plain')
  plain(client: WebSocket, data: any): WsResponse<any> {
    return { event: 'plain', data: [client.readyState, data === undefined ? 'no data' : data] };
  }

  @SubscribeMessage('send')
  send(@ConnectedSocket() client: WebSocket): string {
    client.send('text');
    client.send(Buffer.from('bytes'));
    return 'returned';
  }

  @SubscribeMessage('others')
  others(@MessageBody() data: string, @ConnectedSocket() client: WebSocket): number {
    let others = 0;
    for (const other of this.server.clients) {
      if (other !== client) {
        other.send(data);
        others += 1;
      }
    }
    return others;
  }

  @SubscribeMessage('close')
  close(@ConnectedSocket() client: WebSocket): string {
    client.close(4000, 'the application closed it');
    console.log(`closing ${client.readyState}`);
    return 'too late';
  }

  @SubscribeMessage('close-plain')
  closePlain(@ConnectedSocket() client: WebSocket): void {
    client.close();
  }

  @SubscribeMessage('terminate')
  terminate(@ConnectedSocket() client: WebSocket): void {
    client.terminate();
  }

  @SubscribeMessage('twice')
  first(): string {
    return 'first';
  }

  @SubscribeMessage('twice')
  second(): string {
    return 'second';
  }

  @SubscribeMessage('5')
  five(): string {
    return 'five';
  }
}
