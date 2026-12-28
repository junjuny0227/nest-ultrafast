import { ConnectedSocket, MessageBody, OnGatewayConnection, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';
import type { RawData, Server, WebSocket } from 'ws';

type Beating = WebSocket & { isAlive?: boolean; missed?: number };

function logged(data: any): void {
  console.log('a function of the module', String(data));
}

/** Listeners of the application's own on a client, in their order with Nest's. */
@WebSocketGateway({ path: '/events' })
export class EventsGateway implements OnGatewayConnection, OnGatewayDisconnect {
  @WebSocketServer() server: Server;

  handleConnection(client: Beating): void {
    client.isAlive = true;
    client.on('pong', (data: Buffer) => {
      client.isAlive = true;
      console.log('pong', data.toString());
    });
    client.on('ping', (data: Buffer) => console.log('ping', data.toString()));
    client.on('error', (error) => console.log('an error', error.name, error.message));
    client.on('error', console.error);
    client.on('close', (code, reason) => console.log('closed', code, reason.toString(), client.readyState, this.server.clients.size));
    client.once('message', (data: RawData, isBinary: boolean) => console.log('the first message', data.toString(), isBinary));
    client.on('message', (data: RawData) => {
      if (data.toString().includes('throws-first')) throw new Error('in a listener');
    });
    client.on('message', async (data: RawData) => {
      console.log('in front of Nest', data.toString().length);
      if (data.toString().includes('stop-early')) client.close(4001);
      await null;
      console.log('behind the messages of the packet');
    });
  }

  handleDisconnect(_client: WebSocket, code: any): void {
    console.log('handleDisconnect', code);
  }

  @SubscribeMessage('listen')
  listen(@ConnectedSocket() client: WebSocket): string {
    console.log('the handler');
    client.on('message', (data) => {
      console.log('behind Nest', data.toString());
      if (data.toString().includes('stop-late')) client.close(4002);
    });
    client.on('close', () => console.log('closed, too'));
    return 'listens';
  }

  // Nest drops a message of a client that closes, which only a listener in front of its own
  // can still bring about.
  @SubscribeMessage('stop-early')
  stopEarly(): void {
    console.log('stop-early is handled');
  }

  @SubscribeMessage('stop-late')
  stopLate(): void {
    console.log('stop-late is handled');
  }

  @SubscribeMessage('remove')
  remove(@ConnectedSocket() client: WebSocket): string {
    const twice = (data: RawData) => console.log('twice', data.toString());
    client.on('message', twice).on('message', logged).once('message', twice);
    client.off('message', twice);
    client.removeListener('message', logged);
    client.removeListener('message', () => console.log('never added'));
    client.addListener('message', logged);
    return 'removed';
  }

  /** The heartbeat of ws's README, over `server.clients`, for as many rounds. */
  @SubscribeMessage('heartbeat')
  heartbeat(@MessageBody() rounds: number): void {
    this.rounds = setInterval(() => {
      this.beat();
    }, 100);
    setTimeout(() => clearInterval(this.rounds), rounds * 100 + 50);
  }

  private rounds: NodeJS.Timeout;

  private beat(): void {
    this.server.clients.forEach((client: Beating) => {
      if (client.isAlive === false) return client.terminate();
      client.isAlive = false;
      client.ping();
    });
  }

  @SubscribeMessage('ping')
  ping(@ConnectedSocket() client: WebSocket, @MessageBody() data: any): string {
    client.ping(data);
    client.pong(data, false, (error) => console.log('written', error));
    return 'pinged';
  }

  @SubscribeMessage('callback')
  async callback(@ConnectedSocket() client: WebSocket, @MessageBody() closes: boolean): Promise<string> {
    if (closes) client.close(4000);
    client.send('one', (error) => console.log('one', error?.message));
    client.send('two', { binary: true }, (error) => {
      if (error) console.log(String(error));
      else console.log('two');
    });
    console.log('sent');
    await null;
    console.log('a promise');
    return 'three';
  }

  @SubscribeMessage('many')
  many(@ConnectedSocket() client: WebSocket): void {
    for (let i = 0; i < 9; i++) client.on('message', () => {});
    for (let i = 0; i < 10; i++) client.on('pong', () => {});
  }

  /** Its answer is behind a listener that throws. */
  @SubscribeMessage('throws-first')
  throwsFirst(): string {
    console.log('of Nest');
    return 'of Nest';
  }

  @SubscribeMessage('throw')
  throw(@ConnectedSocket() client: WebSocket, @MessageBody() how: string): string {
    client.on('message', () => {
      if (how === 'now') throw new Error('in a listener');
    });
    client.on('message', async () => {
      if (how === 'later') throw new Error('in an async listener');
    });
    return 'armed';
  }
}
