import { ConnectedSocket, MessageBody, OnGatewayConnection, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';
import type { WebSocket } from 'ws';

/** Hooks with the parameters that Nest's interfaces declare. */
@WebSocketGateway({ path: '/rest' })
export class RestGateway implements OnGatewayConnection, OnGatewayDisconnect {
  handleConnection(client: WebSocket, ...args: any[]): void {
    const [request, ...more] = args;
    console.log(args.length, args[0].url, request.method, args[0].headers['x-rest'], more, args[1]);
    client.send(`hello ${args[0].url}`);
  }

  handleDisconnect(client: any, ...args: any[]): void {
    console.log('left', client.readyState, args);
  }
}

@WebSocketGateway({ path: '/decorated' })
export class DecoratedGateway implements OnGatewayConnection {
  handleConnection(@ConnectedSocket() client: WebSocket, ...[request]: any[]): void {
    client.send(`${request.url} ${request.socket.remoteAddress} ${request.connection?.remoteAddress}`);
  }

  // By position, whatever the decorator says.
  handleDisconnect(@MessageBody() client: any, @ConnectedSocket() reason: any): void {
    console.log('left', client.readyState, reason);
  }

  @SubscribeMessage('a')
  a(): string {
    return 'a';
  }
}
