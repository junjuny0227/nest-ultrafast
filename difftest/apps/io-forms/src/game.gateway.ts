import { ConnectedSocket, MessageBody, SubscribeMessage, WebSocketGateway, WsResponse } from '@nestjs/websockets';
import { IsInt, IsOptional, IsString } from 'class-validator';
import type { Socket } from 'socket.io';
import { BaseGateway } from './base.gateway.js';
import { RoomService } from './room.service.js';

class EnterDto {
  @IsString()
  name: string;

  @IsOptional()
  @IsInt()
  table?: number;
}

interface PlayerSocket extends Socket {
  player?: { name: string; score: number };
}

const enum Events {
  Enter = 'enter',
  Score = 'score',
}

const NAMESPACE = 'game';

@WebSocketGateway({ namespace: NAMESPACE, cors: true, transports: ['websocket', 'polling'] })
export class GameGateway extends BaseGateway {
  constructor(private readonly rooms: RoomService) {
    super();
  }

  handleConnection(client: PlayerSocket): void {
    super.handleConnection(client);
    const token = client.handshake.headers.authorization?.split(' ')[1] ?? client.handshake.auth?.token;
    if (token === 'bad') {
      client.emit('error-message', 'bad token');
      client.disconnect();
      return;
    }
    client['token'] = token;
  }

  handleDisconnect(client: PlayerSocket): void {
    super.handleDisconnect(client);
    if (this.rooms.leave(client)) this.server.emit('players', this.rooms.names());
  }

  @SubscribeMessage(Events.Enter)
  async enter(@ConnectedSocket() client: PlayerSocket, @MessageBody() dto: EnterDto): Promise<WsResponse<unknown>> {
    client.player = this.rooms.enter(client, dto.name);
    await client.join(`table-${dto.table ?? 0}`);
    this.server.emit('players', this.rooms.names());
    return { event: 'entered', data: { ...client.player, token: client['token'] ?? null, keys: Object.keys(dto) } };
  }

  @SubscribeMessage(Events.Score)
  score(@ConnectedSocket() client: PlayerSocket, @MessageBody('points') points: number) {
    if (!client.player) return this.failed(client, 'enter first');
    client.player.score += points;
    const [, table] = Array.from(client.rooms);
    client.to(table).emit('score', client.player);
    return { ok: true, score: client.player.score, table };
  }

  @SubscribeMessage('tell')
  tell(@MessageBody() text: string): void {
    this.rooms.tellAll('told', [text, { at: 1 }]);
  }

  @SubscribeMessage('later')
  later(client: PlayerSocket, ms: number): boolean {
    this.rooms.later(this.server, 'table-0', ms);
    return client.emit('soon', ms);
  }
}
