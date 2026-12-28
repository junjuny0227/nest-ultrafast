import { Injectable } from '@nestjs/common';
import { Server, Socket } from 'socket.io';

export interface Player {
  name: string;
  score: number;
}

/** State of the application's own, by the ids of the clients. */
@Injectable()
export class RoomService {
  private readonly players = new Map<string, Player>();
  private readonly sockets = new Set<Socket>();

  enter(client: Socket, name: string): Player {
    const player: Player = { name, score: 0 };
    this.players.set(client.id, player);
    this.sockets.add(client);
    return player;
  }

  leave(client: Socket): boolean {
    this.sockets.delete(client);
    return this.players.delete(client.id);
  }

  names(): string[] {
    return [...this.players.values()].map((player) => player.name).sort();
  }

  tellAll(event: string, args: unknown[]): void {
    for (const socket of this.sockets) socket.emit(event, args);
  }

  later(server: Server, room: string, ms: number): void {
    setTimeout(() => {
      server.to(room).emit('later', this.names());
    }, ms);
  }
}
