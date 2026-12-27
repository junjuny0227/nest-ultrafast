import { BeforeApplicationShutdown, Controller, Get, Injectable, Module, OnApplicationBootstrap, OnApplicationShutdown, OnModuleDestroy } from '@nestjs/common';
import { MessageBody, OnGatewayConnection, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';
import type { IncomingMessage } from 'node:http';
import type { WebSocket } from 'ws';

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

@WebSocketGateway({ path: '/room' })
class RoomGateway implements OnGatewayConnection, OnGatewayDisconnect {
  private readonly names = new Map<WebSocket, string>();

  handleConnection(client: WebSocket, request: IncomingMessage): void {
    this.names.set(client, request.url ?? '');
    console.log(`connected ${request.url}`);
  }

  handleDisconnect(client: WebSocket, reason?: string): void {
    console.log(`disconnected ${this.names.get(client)} ${reason}`);
  }

  @SubscribeMessage('hello')
  hello(): string {
    return 'hello';
  }

  @SubscribeMessage('slow')
  async slow(@MessageBody() ms: number): Promise<string> {
    await sleep(ms);
    console.log(`slow ${ms} ends`);
    return `after ${ms}`;
  }
}

@WebSocketGateway({ path: '/hall' })
class HallGateway implements OnGatewayDisconnect {
  handleDisconnect(client: WebSocket, reason?: string): void {
    console.log(`left the hall ${reason}`);
  }
}

@WebSocketGateway(18083)
class PortGateway implements OnGatewayConnection, OnGatewayDisconnect {
  handleConnection(): void {
    console.log('port connected');
  }

  handleDisconnect(client: WebSocket, reason?: string): void {
    console.log(`port disconnected ${reason}`);
  }

  @SubscribeMessage('hello')
  hello(): string {
    return 'port';
  }
}

@Controller()
class AppController {
  @Get()
  hello(): string {
    return 'hello';
  }
}

@Module({ controllers: [AppController], providers: [Hooks, RoomGateway, HallGateway, PortGateway] })
export class AppModule {}
