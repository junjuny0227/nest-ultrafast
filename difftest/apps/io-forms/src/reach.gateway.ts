import { MessageBody, SubscribeMessage, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';
import { Server, Socket } from 'socket.io';

const position = (ids: string[], id: string) => ids.indexOf(id);

/** The ways to a client, on the main namespace. */
@WebSocketGateway({ cors: { origin: '*' } })
export class ReachGateway {
  @WebSocketServer()
  server: Server;

  @SubscribeMessage('ids')
  async ids(client: Socket): Promise<unknown> {
    const { sockets } = this.server.sockets;
    const ids = Array.from(sockets.keys());
    const all = await this.server.fetchSockets();
    const seen: boolean[] = [];
    sockets.forEach((socket, id) => {
      seen.push(socket.id === id);
    });
    for (const [id, socket] of sockets) seen.push(id === socket.id);
    return [position(ids, client.id), ids.length, all.length, all[0].id === ids[0], sockets.has(client.id), sockets.size, seen];
  }

  @SubscribeMessage('by-id')
  byId(client: Socket, message: { index: number; text: string }): boolean {
    const target = [...this.server.sockets.sockets.values()][message.index];
    if (!target) return false;
    // A client's id is a room of its own.
    this.server.to(target.id).emit('by-room', message.text);
    this.server.sockets.sockets.get(target.id)?.emit('by-socket', message.text);
    return target === client;
  }

  @SubscribeMessage('rooms')
  rooms(client: Socket): unknown {
    client.join(['a', 'b']);
    const { rooms, sids } = this.server.sockets.adapter;
    const members = rooms.get('a');
    const before = [...client.rooms].slice(1);
    client.leave('a');
    const own: string[] = [];
    client.rooms.forEach((room) => {
      if (room !== client.id) own.push(room);
    });
    return { before, own, a: rooms.has('a'), members: members?.size, b: rooms.get('b')?.has(client.id), sids: sids.get(client.id)?.size };
  }

  @SubscribeMessage('several')
  several(client: Socket): void {
    client.join('x');
    this.server.to(['x', 'y']).emit('several', 1);
    this.server.to('x').to('y').emit('several', 2);
    client.to('x').emit('several', 'not to itself');
    client.nsp.to('x').emit('several', 3);
    this.server.sockets.emit('several', 4);
    this.server.sockets.in('x').emit('several', 5);
    this.server.local.emit('several', 6);
    client.send('a message');
  }

  @SubscribeMessage('values')
  values(client: Socket): void {
    client.emit('values', undefined, null, NaN, new Date(0), [undefined], { a: undefined, b: 1 }, 'é\u2028');
    client.emit('none');
    client.emit('bytes', Buffer.from('ab'), { inner: Buffer.from('c') });
  }

  @SubscribeMessage('acks')
  acks(client: Socket, which: number, ack: (...values: unknown[]) => void): void {
    if (which === 0) ack();
    if (which === 1) ack(undefined);
    if (which === 2) ack(null, false, 0, '');
    if (which === 3) ack([undefined], new Date(0), Buffer.from('ab'));
    ack('the second call');
  }

  @SubscribeMessage('remote')
  async remote(client: Socket): Promise<unknown> {
    client.data.name = 'remote';
    const [first] = await this.server.in(client.id).fetchSockets();
    first.join('far');
    first.emit('from-remote', first.data, Array.from(first.rooms).length);
    return this.server.sockets.adapter.rooms.has('far');
  }

  @SubscribeMessage('out')
  out(@MessageBody() close: boolean): void {
    this.server.disconnectSockets(close);
  }

  @SubscribeMessage('object')
  object(client: Socket, data: unknown): string {
    return `${typeof client} ${client === client.nsp.sockets.get(client.id)} ${typeof data} ${client.nsp.name} ${client.recovered}`;
  }

  @SubscribeMessage('thrown')
  thrown(client: Socket): void {
    client.emit('connect', 1);
  }
}
