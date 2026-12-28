import { ConnectedSocket, MessageBody, OnGatewayInit, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';
import { from, interval, map, Observable, of, take, timer } from 'rxjs';
import type { WebSocket } from 'ws';

/** Values of another type than the handler says, given to RxJS and to `client.send()`. */
@WebSocketGateway({ path: '/kinds' })
export class KindsGateway implements OnGatewayInit {
  async afterInit(): Promise<void> {
    await null;
    if (process.env.INIT === 'rejects') throw new Error('afterInit failed');
  }

  @SubscribeMessage('from')
  from(@MessageBody('ids') ids: number[]): Observable<unknown> {
    return from(ids).pipe(map((data) => ({ event: 'value', data })));
  }

  @SubscribeMessage('from-first')
  fromFirst(@MessageBody('ids') ids: number[]): Observable<unknown> {
    return from(ids).pipe(take(1), map((data) => ({ event: 'value', data })));
  }

  @SubscribeMessage('from-made')
  fromMade(@MessageBody() kind: string): Observable<unknown> {
    if (kind === 'set') return from(new Set([1, 1, 2])).pipe(map((data) => ({ event: 'value', data })));
    if (kind === 'map') return from(new Map([['a', 1]])).pipe(map((data) => ({ event: 'value', data })));
    if (kind === 'buffer') return from(Buffer.from('ab')).pipe(map((data) => ({ event: 'value', data })));
    if (kind === 'observable') return from(of(1, 2)).pipe(map((data) => ({ event: 'value', data })));
    return from(this.later(kind)).pipe(map((data) => ({ event: 'value', data })));
  }

  private async later(kind: string): Promise<string> {
    if (kind === 'rejected') throw new Error('no value');
    return kind;
  }

  @SubscribeMessage('interval')
  interval(@MessageBody('ms') ms: number): Observable<unknown> {
    return interval(ms).pipe(take(2), map((data) => ({ event: 'value', data })));
  }

  @SubscribeMessage('timer')
  timer(@MessageBody('ms') ms: number): Observable<unknown> {
    return timer(ms).pipe(map((data) => ({ event: 'value', data })));
  }

  @SubscribeMessage('take')
  take(@MessageBody('count') count: number): Observable<unknown> {
    return of(1, 2, 3).pipe(take(count), map((data) => ({ event: 'value', data })));
  }

  @SubscribeMessage('send')
  send(@ConnectedSocket() client: WebSocket, @MessageBody('data') data: string): string {
    client.send(data);
    return 'after';
  }

  @SubscribeMessage('send-made')
  sendMade(@ConnectedSocket() client: WebSocket, @MessageBody() kind: string): string {
    if (kind === 'nothing') (client as any).send();
    if (kind === 'date') client.send(new Date(0) as unknown as string);
    if (kind === 'map') client.send(new Map([[1, 2]]) as unknown as string);
    if (kind === 'buffer') client.send(Buffer.from('ab'));
    if (kind === 'text') client.send(Buffer.from('ab'), { binary: false });
    if (kind === 'binary') client.send('ab', { binary: true });
    if (kind === 'pieces') {
      client.send('a', { fin: false });
      client.send('b');
    }
    return 'after';
  }

  @SubscribeMessage('client')
  client(@ConnectedSocket() client: WebSocket): unknown[] {
    return [client.url === undefined, client.binaryType];
  }
}
