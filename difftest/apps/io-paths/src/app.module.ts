import { Controller, Get, Module } from '@nestjs/common';
import { ConnectedSocket, MessageBody, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';
import { Socket } from 'socket.io';

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const origin = process.env.APP_ORIGIN ? [process.env.APP_ORIGIN] : ['https://a.example', 'https://b.example'];

@WebSocketGateway({ path: '/events', cors: { origin, methods: ['GET', 'POST'], allowedHeaders: ['x-token'], credentials: true, maxAge: 60 }, cookie: true })
class EventsGateway implements OnGatewayDisconnect {
  handleDisconnect(client: Socket, reason: string): void {
    console.log(`events: ${reason}`);
  }

  @SubscribeMessage('path')
  path(@ConnectedSocket() client: Socket): string {
    return client.handshake.url.slice(0, 16);
  }

  // Two at a time, and three that wait.
  @SubscribeMessage('slow')
  async slow(@MessageBody() ms: number): Promise<string> {
    console.log(`slow ${ms} begins`);
    await sleep(ms);
    return `slow ${ms}`;
  }

  @SubscribeMessage('handshake')
  handshake(@ConnectedSocket() client: Socket): unknown {
    const { handshake } = client;
    return [handshake.headers['x-token'], handshake.query.room, handshake.auth, handshake.address, handshake.xdomain, handshake.secure, typeof handshake.issued];
  }
}

@WebSocketGateway({ path: 'events/', namespace: 'more', maxHttpBufferSize: 10 })
class MoreGateway {
  @SubscribeMessage('path')
  path(): string {
    return 'more';
  }
}

@WebSocketGateway({ path: '/ws-only', transports: ['websocket'], serveClient: false, pingInterval: 200, pingTimeout: 150, maxHttpBufferSize: 100 })
class WebSocketOnlyGateway implements OnGatewayDisconnect {
  handleDisconnect(client: Socket, reason: string): void {
    console.log(`ws-only: ${reason}`);
  }

  @SubscribeMessage('length')
  length(@MessageBody() text: string): number {
    return text.length;
  }

  @SubscribeMessage('bytes')
  bytes(@MessageBody() bytes: Buffer): unknown {
    return [Buffer.isBuffer(bytes), bytes.length, Buffer.from('back')];
  }
}

@WebSocketGateway(18084, { path: '/own', cors: true })
class OwnPortGateway {
  @SubscribeMessage('path')
  path(): string {
    return 'own';
  }
}

@WebSocketGateway(18084, { path: '/own', namespace: 'inner' })
class OwnPortNamespaceGateway {
  @SubscribeMessage('path')
  path(): string {
    return 'own, inner';
  }
}

@Controller('events')
class EventsController {
  @Get()
  get(): string {
    return 'over HTTP';
  }
}

@Module({
  controllers: [EventsController],
  providers: [EventsGateway, MoreGateway, WebSocketOnlyGateway, OwnPortGateway, OwnPortNamespaceGateway],
})
export class AppModule {}
