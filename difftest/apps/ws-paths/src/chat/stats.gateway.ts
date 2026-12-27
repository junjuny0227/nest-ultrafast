import { OnGatewayConnection, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';

// The path of ChatGateway: one server, and both gateways see every client and message.
@WebSocketGateway({ path: '/chat' })
export class StatsGateway implements OnGatewayConnection {
  private connections = 0;

  handleConnection(): void {
    this.connections += 1;
    console.log('stats connected');
  }

  @SubscribeMessage('where')
  where(): string {
    return 'stats';
  }

  @SubscribeMessage('counted')
  counted(): boolean {
    return this.connections > 0;
  }
}
