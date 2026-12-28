import { OnGatewayConnection, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';
import { Server, Socket } from 'socket.io';

// The main namespace: whoever comes gets the last news, and then what the service publishes.
@WebSocketGateway()
export class NewsGateway implements OnGatewayConnection {
  @WebSocketServer() private server: Server;
  private published = 0;
  private last: { title: string; breaking: boolean } | null = null;

  handleConnection(client: Socket): void {
    if (this.last) client.emit('news', this.last);
  }

  count(): number {
    return this.published;
  }

  publish(news: { title: string; breaking: boolean }): void {
    this.last = news;
    this.published += 1;
    this.server.emit('news', news);
    this.server.of('/chat').emit('elsewhere', this.server.sockets.sockets.size, this.server.engine.clientsCount);
  }
}
