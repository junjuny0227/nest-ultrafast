import { ArgumentsHost, Catch, UseFilters } from '@nestjs/common';
import { SkipThrottle } from '@nestjs/throttler';
import { Ack, BaseWsExceptionFilter, ConnectedSocket, MessageBody, SubscribeMessage, WebSocketGateway, WebSocketServer, WsException } from '@nestjs/websockets';
import type { Namespace, Socket } from 'socket.io';
import { NotYours, Refusal, TooLate } from './refusals.js';

/** Answers the client that waits, which Nest leaves without an answer. */
@Catch()
export class AckFilter extends BaseWsExceptionFilter {
  catch(exception: any, host: ArgumentsHost) {
    const [client, data, ack] = host.getArgs();
    if (typeof ack === 'function') ack({ error: exception.message, data, of: host.getArgs().length });
    else super.catch(exception, host);
    client.emit('caught', host.getArgByIndex(1) ?? null, typeof host.getArgByIndex(2), host.getArgByIndex(9) === undefined);
  }
}

@SkipThrottle()
@WebSocketGateway({ namespace: 'forms' })
export class FormsGateway {
  @WebSocketServer() server: Namespace;

  @SubscribeMessage('request')
  request(@ConnectedSocket() client: Socket) {
    const { headers, method } = client.request;
    return [headers['x-token'] ?? null, method, client.request.url === client.handshake.url, headers === client.handshake.headers];
  }

  @SubscribeMessage('conn')
  conn(client: any) {
    const { transport } = client.conn;
    return [transport.name, client.conn.transport.name, client.conn.remoteAddress === client.handshake.address, client.conn.readyState, client.conn.protocol];
  }

  @SubscribeMessage('sids')
  async sids(@ConnectedSocket() client: Socket) {
    client.join('r');
    const all = await this.server.allSockets();
    const inRoom = await this.server.in('r').allSockets();
    return [all.size, all.has(client.id), inRoom.size, (await client.to('r').allSockets()).size, client.nsp.adapter.rooms.get('r')?.size, client.nsp.adapter.rooms.has('none')];
  }

  @SubscribeMessage('list')
  list(@ConnectedSocket() client: Socket, @MessageBody() list: any) {
    client.emit('list', ...list);
    client.emit('list', 0, ...list, 9);
    this.server.emit('list', ...list);
  }

  @SubscribeMessage('data')
  data(client: any, key: string) {
    client.data[key] = (client.data[key] ?? 0) + 1;
    return [client.data[key], client.data[`no ${key}`] ?? null, client.data];
  }

  @SubscribeMessage('join')
  join(client: any, room: string) {
    client.join(room)?.then(() => client.emit('never'));
    return client.rooms.size;
  }

  @SubscribeMessage('own')
  own(@MessageBody() which: number) {
    if (which === 0) throw new Refusal('no');
    if (which === 1) throw new Refusal('no', 409);
    if (which === 2) throw new NotYours('it');
    if (which === 3) throw new TooLate({ a: 1 });
    throw new TooLate('too late');
  }

  @SubscribeMessage('own-caught')
  ownCaught(@MessageBody() which: number) {
    try {
      this.own(which);
    } catch (error) {
      return error instanceof WsException ? [error.message, error.name, String(error)] : 'another';
    }
  }

  @UseFilters(new AckFilter())
  @SubscribeMessage('answered')
  answered(@MessageBody() data: unknown) {
    throw new WsException(`refused ${typeof data}`);
  }

  @UseFilters(AckFilter)
  @SubscribeMessage('answered-by-hand')
  byHand(@MessageBody() data: unknown, @Ack() ack: (answer: unknown) => void) {
    throw new NotYours(typeof ack);
  }

  /** The function itself: nothing in JSON, and Node's text in the log. */
  @SubscribeMessage('ack-itself')
  ackItself(@ConnectedSocket() client: Socket, @Ack() ack: any) {
    console.log(ack, [ack], { ack });
    client.emit('ack-itself', { ack }, [ack], typeof ack, ack?.length, ack?.name, JSON.stringify({ ack, a: 1 }));
  }
}
