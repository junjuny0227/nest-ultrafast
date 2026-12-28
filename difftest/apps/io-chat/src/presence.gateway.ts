import { ConnectedSocket, OnGatewayConnection, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';
import { Server, Socket } from 'socket.io';

// A second gateway of the same namespace, with an option that comes too late.
@WebSocketGateway({ namespace: '/chat', pingInterval: 5000 })
export class PresenceGateway implements OnGatewayConnection, OnGatewayDisconnect {
  private online = 0;

  @WebSocketServer()
  private readonly server: Server;

  handleConnection(client: Socket): void {
    this.online += 1;
    console.log(`presence: ${this.online} online, connected: ${client.connected}`);
  }

  handleDisconnect(client: Socket, reason: string): void {
    this.online -= 1;
    console.log(`presence: ${this.online} online, ${client.data.name ?? 'nobody'}: ${reason}`);
  }

  @SubscribeMessage('online')
  count(): number {
    return this.online;
  }

  // Both gateways hear it, and the first answer counts.
  @SubscribeMessage('who')
  who(@ConnectedSocket() client: Socket): string {
    this.server.emit('asked', client.data.name);
    return 'the second answer';
  }
}
