import { Logger } from '@nestjs/common';
import { OnGatewayConnection, OnGatewayDisconnect, WebSocketServer } from '@nestjs/websockets';
import { Server, Socket } from 'socket.io';

/** What the gateways of an application have in common. */
export abstract class BaseGateway implements OnGatewayConnection, OnGatewayDisconnect {
  protected readonly logger = new Logger('Gateway');

  @WebSocketServer()
  protected server: Server;

  handleConnection(client: Socket): void {
    this.logger.log(`connected: ${client.connected}`);
  }

  handleDisconnect(client: Socket): void {
    this.logger.log(`disconnected: ${client.disconnected}`);
  }

  protected failed(client: Socket, message: string): { ok: false; message: string } {
    client.emit('failed', { message });
    return { ok: false, message };
  }
}
