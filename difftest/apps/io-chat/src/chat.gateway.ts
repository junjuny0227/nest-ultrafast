import { Logger } from '@nestjs/common';
import {
  Ack,
  ConnectedSocket,
  MessageBody,
  OnGatewayConnection,
  OnGatewayDisconnect,
  OnGatewayInit,
  SubscribeMessage,
  WebSocketGateway,
  WebSocketServer,
  WsException,
} from '@nestjs/websockets';
import { Namespace, Socket } from 'socket.io';

interface Said {
  room: string;
  text: string;
}

@WebSocketGateway({
  namespace: 'chat',
  cors: { origin: process.env.CORS_ORIGINS?.split(',') ?? ['https://chat.example', 'http://localhost:5173'], credentials: true },
  pingInterval: 20_000,
  pingTimeout: 10_000,
})
export class ChatGateway implements OnGatewayInit, OnGatewayConnection, OnGatewayDisconnect {
  private readonly logger = new Logger(ChatGateway.name);
  private readonly names = new Map<string, string>();

  @WebSocketServer()
  server: Namespace;

  afterInit(server: Namespace): void {
    this.logger.log(`the namespace is ${server.name}`);
  }

  handleConnection(client: Socket): void {
    const name = client.handshake.auth.name as string | undefined;
    if (!name) {
      client.emit('refused', { reason: 'no name' });
      client.disconnect(true);
      return;
    }
    client.data.name = name;
    this.names.set(client.id, name);
    client.join('lobby');
    client.to('lobby').emit('arrived', name);
    this.logger.log(`${name} connected with ${client.handshake.query.device ?? 'no device'}`);
  }

  handleDisconnect(client: Socket): void {
    const name = this.names.get(client.id);
    if (!name) return;
    this.names.delete(client.id);
    this.server.to('lobby').emit('left', name);
    this.logger.log(`${name} left, ${client.rooms.size} rooms, connected: ${client.connected}`);
  }

  @SubscribeMessage('join')
  join(@ConnectedSocket() client: Socket, @MessageBody('room') room: string): string[] {
    client.join(room);
    client.to(room).emit('system', `${client.data.name} joined ${room}`);
    return Array.from(client.rooms).filter((name) => name !== client.id);
  }

  @SubscribeMessage('leave')
  leave(@ConnectedSocket() client: Socket, @MessageBody('room') room: string): { left: string } {
    client.leave(room);
    this.server.to(room).emit('system', `${client.data.name} left ${room}`);
    return { left: room };
  }

  @SubscribeMessage('say')
  say(@ConnectedSocket() client: Socket, @MessageBody() said: Said): { ok: boolean } {
    if (!client.rooms.has(said.room)) throw new WsException(`not in ${said.room}`);
    this.server.to(said.room).emit('message', { from: client.data.name, ...said });
    return { ok: true };
  }

  @SubscribeMessage('say-others')
  sayOthers(@ConnectedSocket() client: Socket, @MessageBody() said: Said): void {
    client.broadcast.to(said.room).emit('message', { from: client.data.name, text: said.text });
  }

  @SubscribeMessage('say-except')
  sayExcept(@ConnectedSocket() client: Socket, @MessageBody() said: Said): void {
    this.server.in('lobby').except(said.room).emit('message', { from: client.data.name, text: said.text });
  }

  @SubscribeMessage('who')
  who(@MessageBody('room') room: string): { room: string; count: number } {
    return { room, count: this.server.adapter.rooms.get(room)?.size ?? 0 };
  }

  @SubscribeMessage('all')
  async all(): Promise<string[]> {
    const sockets = await this.server.fetchSockets();
    return sockets.map((socket) => socket.data.name);
  }

  // The client answers, and what it said comes back as an event.
  @SubscribeMessage('ask')
  ask(@ConnectedSocket() client: Socket, @MessageBody() question: string): void {
    client.emit('question', question, (answer: string) => {
      client.emit('answered', { question, answer });
    });
  }

  @SubscribeMessage('ask-in-time')
  askInTime(@ConnectedSocket() client: Socket, @MessageBody() question: string): void {
    client.timeout(300).emit('question', question, (error: Error | null, answer: string) => {
      client.emit('answered', error ? { late: error.message } : { answer });
    });
  }

  @SubscribeMessage('ask-and-wait')
  async askAndWait(@ConnectedSocket() client: Socket, @MessageBody() question: string): Promise<string> {
    try {
      const answer: string = await client.timeout(300).emitWithAck('question', question);
      return `the client says ${answer}`;
    } catch (error) {
      return `no answer: ${(error as Error).message}`;
    }
  }

  @SubscribeMessage('poll')
  async poll(@MessageBody() question: string): Promise<{ answers: string[] }> {
    const answers: string[] = await this.server.timeout(400).emitWithAck('question', question);
    // They come over two connections, in any order.
    return { answers: answers.sort() };
  }

  @SubscribeMessage('receipt')
  receipt(@MessageBody() text: string, @Ack() ack: (receipt: { length: number }, note: string) => void): string {
    ack({ length: text.length }, 'by hand');
    return 'this is not the answer';
  }

  @SubscribeMessage('receipt-perhaps')
  receiptPerhaps(@Ack() ack?: (value: number) => void): void {
    ack?.(1);
  }

  @SubscribeMessage('close-room')
  closeRoom(@MessageBody('room') room: string): void {
    this.server.in(room).socketsLeave(room);
    this.server.emit('closed', room);
  }

  @SubscribeMessage('kick')
  kick(@MessageBody('name') name: string): number {
    let kicked = 0;
    for (const [id, other] of this.names) {
      if (other === name) {
        this.server.sockets.get(id)?.disconnect();
        kicked += 1;
      }
    }
    return kicked;
  }
}
