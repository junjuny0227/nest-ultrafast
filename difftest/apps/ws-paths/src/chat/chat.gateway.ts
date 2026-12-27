import { ConnectedSocket, MessageBody, OnGatewayConnection, OnGatewayDisconnect, OnGatewayInit, SubscribeMessage, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';
import type { WsResponse } from '@nestjs/websockets';
import { IsInt, IsString } from 'class-validator';
import type { IncomingMessage } from 'node:http';
import { Server, WebSocket } from 'ws';

export class MessageDto {
  @IsString()
  text: string;

  @IsInt()
  room: number;
}

// `cors` is Socket.IO's: applications keep it when they change to `ws`, which has none.
@WebSocketGateway({ path: '/chat', cors: { origin: process.env.CHAT_ORIGIN ?? '*' } })
export class ChatGateway implements OnGatewayInit, OnGatewayConnection, OnGatewayDisconnect {
  @WebSocketServer()
  server: Server;

  afterInit(server: Server): void {
    console.log(`chat afterInit ${server === this.server}`);
  }

  handleConnection(client: WebSocket, request: IncomingMessage): void {
    console.log(`chat connected ${request.url} ${request.headers['x-user']}`);
  }

  handleDisconnect(): void {
    console.log(`chat disconnected, ${this.server.clients.size} left`);
  }

  announce(text: string): number {
    let reached = 0;
    for (const client of this.server.clients) {
      if (client.readyState === WebSocket.OPEN) {
        client.send(JSON.stringify({ event: 'said', data: text }));
        reached += 1;
      }
    }
    return reached;
  }

  @SubscribeMessage('message')
  message(@MessageBody() body: MessageDto, @ConnectedSocket() client: WebSocket): WsResponse<string> {
    for (const other of this.server.clients) {
      if (other !== client) other.send(JSON.stringify({ event: 'message', data: body }));
    }
    return { event: 'sent', data: `${body.text} to ${body.room}, a MessageDto: ${body instanceof MessageDto}` };
  }

  @SubscribeMessage('where')
  where(): string {
    return 'chat';
  }
}
