import { BeforeApplicationShutdown, Controller, Get, Injectable, Module, OnApplicationBootstrap, OnApplicationShutdown, OnModuleDestroy } from '@nestjs/common';
import { OnGatewayConnection, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';
import { Server, Socket } from 'socket.io';

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

@Injectable()
class Hooks implements OnApplicationBootstrap, OnModuleDestroy, BeforeApplicationShutdown, OnApplicationShutdown {
  async onApplicationBootstrap(): Promise<void> {
    console.log('onApplicationBootstrap begins');
    await sleep(1500);
    console.log('onApplicationBootstrap ends');
  }

  async onModuleDestroy(): Promise<void> {
    console.log('onModuleDestroy begins');
    await sleep(1500);
    console.log('onModuleDestroy ends');
  }

  async beforeApplicationShutdown(signal?: string): Promise<void> {
    console.log(`beforeApplicationShutdown ${signal} begins`);
    await sleep(1500);
    console.log('beforeApplicationShutdown ends');
  }

  onApplicationShutdown(signal?: string): void {
    console.log(`onApplicationShutdown ${signal}`);
  }
}

@WebSocketGateway()
class MainGateway implements OnGatewayConnection, OnGatewayDisconnect {
  @WebSocketServer() server: Server;

  handleConnection(client: Socket): void {
    console.log(`connected: ${client.handshake.query.name}`);
  }

  handleDisconnect(client: Socket, reason: string): void {
    console.log(`disconnected: ${client.handshake.query.name}, ${reason}`);
    // Nobody is left to hear it.
    this.server.emit('gone', client.handshake.query.name);
  }

  @SubscribeMessage('hello')
  hello(): string {
    return 'hello';
  }

  @SubscribeMessage('slow')
  async slow(client: Socket, ms: number): Promise<string> {
    await sleep(ms);
    console.log(`slow is done, connected: ${client.connected}`);
    return 'slow';
  }
}

@WebSocketGateway(18085)
class OwnPortGateway implements OnGatewayConnection, OnGatewayDisconnect {
  handleConnection(): void {
    console.log('connected on the own port');
  }

  handleDisconnect(client: Socket, reason: string): void {
    console.log(`disconnected on the own port: ${reason}`);
  }

  @SubscribeMessage('hello')
  hello(): string {
    return 'own';
  }
}

@Controller()
class AppController {
  @Get()
  get(): string {
    return 'over HTTP';
  }
}

@Module({ controllers: [AppController], providers: [Hooks, MainGateway, OwnPortGateway] })
export class AppModule {}
