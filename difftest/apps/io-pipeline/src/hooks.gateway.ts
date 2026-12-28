import { OnGatewayConnection, OnGatewayDisconnect, OnGatewayInit, SubscribeMessage, WebSocketGateway, WebSocketServer, WsException } from '@nestjs/websockets';
import { Namespace, Server, Socket } from 'socket.io';

const wants = (client: Socket) => client.handshake.query.wants;

/** Two gateways of one namespace: who hears what of a client that comes and goes. */
@WebSocketGateway({ namespace: 'hooks' })
export class FirstGateway implements OnGatewayConnection, OnGatewayDisconnect {
  @WebSocketServer() server: Namespace;

  handleConnection(client: Socket): void {
    console.log(`first: ${client.nsp.name} ${client.nsp === this.server} ${this.server.sockets.has(client.id)}`);
    if (wants(client) === 'out') client.disconnect();
    if (wants(client) === 'cut') client.disconnect(true);
    if (wants(client) === 'error') throw new WsException('not you');
    console.log('first: done');
  }

  handleDisconnect(client: Socket, reason: string): void {
    console.log(`first: gone, ${reason}, ${client.disconnected}, ${this.server.sockets.size} left`);
    // The end of one client is the end of all.
    if (wants(client) === 'all') this.server.disconnectSockets();
  }

  @SubscribeMessage('hello')
  hello(): string {
    return 'first';
  }
}

@WebSocketGateway({ namespace: 'hooks' })
export class SecondGateway implements OnGatewayConnection, OnGatewayDisconnect {
  async handleConnection(client: Socket): Promise<void> {
    console.log(`second: ${client.connected}`);
    if (wants(client) === 'later') throw new Error('later');
  }

  handleDisconnect(client: Socket, reason: string): void {
    console.log(`second: gone, ${reason}`);
    if (wants(client) === 'bye-error') throw new Error('at the end');
  }

  @SubscribeMessage('hello')
  hello(client: Socket): void {
    client.emit('hello', 'second');
  }
}

/** The main namespace. */
@WebSocketGateway()
export class HooksGateway implements OnGatewayInit {
  @WebSocketServer() server: Server;

  afterInit(server: Server): void {
    console.log(`afterInit: ${server === this.server} ${server.sockets.name}`);
  }

  @SubscribeMessage('hello')
  hello(): string {
    return 'main';
  }

  @SubscribeMessage('namespaces')
  namespaces(): string {
    this.server.of('/hooks').emit('from-main', 1);
    return this.server.of('hooks').name;
  }
}
