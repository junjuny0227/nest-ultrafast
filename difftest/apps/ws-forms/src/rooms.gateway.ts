import { Inject, Injectable } from '@nestjs/common';
import { ConnectedSocket, MessageBody, OnGatewayConnection, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';

enum RoomEvent {
  Join = 'join',
  Leave = 'leave',
}

const OPTIONS = { path: process.env.ROOMS_PATH ?? 'rooms', cors: { origin: (process.env.ORIGINS ?? 'a,b').split(',') }, transports: ['websocket' as const] };

/** Nothing about ws has a type, as in many applications. */
abstract class CountingGateway implements OnGatewayConnection, OnGatewayDisconnect {
  @WebSocketServer()
  server: any;

  protected last = 0;

  handleConnection(client: any): void {
    client.id = `c${(this.last += 1)}`;
    client.joined = [];
    client.isAlive = true;
    console.log(`${client.id} of ${this.server.clients.size}`);
  }

  handleDisconnect(client: any): void {
    console.log(`${client.id} left ${client.joined.join(',')}`);
  }
}

@WebSocketGateway(OPTIONS)
export class RoomsGateway extends CountingGateway {
  private rooms = new Map<string, Set<any>>();

  use(rooms: Map<string, Set<any>>): void {
    this.rooms = rooms;
  }

  handleDisconnect(client: any): void {
    super.handleDisconnect(client);
    for (const members of this.rooms.values()) members.delete(client);
  }

  @SubscribeMessage(RoomEvent.Join)
  join(client: any, room: string) {
    if (!this.rooms.has(room)) this.rooms.set(room, new Set());
    this.rooms.get(room)!.add(client);
    client.joined.push(room);
    return { event: 'joined', data: { id: client.id, members: this.rooms.get(room)!.size } };
  }

  @SubscribeMessage(RoomEvent.Leave)
  leave(@MessageBody('room') room: string, @ConnectedSocket() client: any) {
    return this.rooms.get(room)?.delete(client) ?? 'no such room';
  }

  @SubscribeMessage('say')
  say(@ConnectedSocket() client: any, @MessageBody() body: { room: string; text: string }) {
    this.rooms.get(body.room)?.forEach((member) => {
      if (member !== client && member.readyState === member.OPEN) member.send(JSON.stringify({ from: client.id, text: body.text }));
    });
  }

  @SubscribeMessage('all')
  all(_client: any, text: string): void {
    this.server.clients.forEach((client: any) => client.send(text));
    const ids = [...this.server.clients].map((client: any) => client.id);
    console.log(ids.length, ids.every((id) => typeof id === 'string'));
  }

  @SubscribeMessage('own')
  own(client: any, data: any, third: any) {
    client.count = (client.count ?? 0) + 1;
    return [client.count, client.isAlive, client.nothing === undefined, typeof client, data ?? null, third === undefined];
  }

  @SubscribeMessage('bad-close')
  badClose(client: any, code: number): string {
    try {
      client.close(code);
    } catch (error) {
      return error instanceof TypeError ? 'TypeError' : 'another';
    }
    return 'closed';
  }

  // Not a text: the last handler of an event is the one that runs.
  @SubscribeMessage(5 as any)
  five(): string {
    return 'the number';
  }
}

@Injectable()
export class RoomsService {
  private readonly rooms = new Map<string, Set<any>>();

  constructor(@Inject('ROOMS') private readonly gateway: RoomsGateway) {}

  onModuleInit(): void {
    this.gateway.use(this.rooms);
    console.log(`rooms of ${this.gateway.server.clients.size} clients`);
  }

  tell(text: string): void {
    for (const client of this.gateway.server.clients) client.send(text);
  }
}
