import { ConnectedSocket, MessageBody, SubscribeMessage, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';

/** Without types, as in many tutorials. */
@WebSocketGateway({ namespace: 'any' })
export class AnyGateway {
  @WebSocketServer()
  server;

  handleConnection(client: any, ...args: any[]) {
    client.userId = client.handshake.query.user;
    client.emit('welcome', client.userId);
  }

  @SubscribeMessage('to-all')
  toAll(client: any, data: any) {
    this.server.emit('to-all', { from: client.userId, data });
  }

  @SubscribeMessage('room')
  room(@ConnectedSocket() client, @MessageBody() room) {
    client.join(room);
    client.to(room).emit('room', client.userId);
    client.broadcast.emit('elsewhere', client.userId);
    this.server.to(room).except(client.id).emit('room-again', client.userId);
    client.volatile.emit('volatile', 1);
    return client.connected;
  }

  @SubscribeMessage('set')
  set(client: any, data: any) {
    client.data = { set: data };
    client.data.more = true;
    return client.data;
  }
}
