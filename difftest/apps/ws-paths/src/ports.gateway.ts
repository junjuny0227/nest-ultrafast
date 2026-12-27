import { OnGatewayConnection, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';
import type { IncomingMessage } from 'node:http';
import type { WebSocket } from 'ws';

@WebSocketGateway(18081)
export class PortGateway implements OnGatewayConnection, OnGatewayDisconnect {
  handleConnection(client: WebSocket, request: IncomingMessage): void {
    console.log(`port connected ${request.url}`);
  }

  handleDisconnect(): void {
    console.log('port disconnected');
  }

  @SubscribeMessage('where')
  where(): string {
    return 'port';
  }
}

// Two gateways on one port, told apart by the path.
@WebSocketGateway(18082, { path: '/admin' })
export class AdminGateway {
  @SubscribeMessage('where')
  where(): string {
    return 'admin';
  }
}

@WebSocketGateway(18082, { path: '/metrics' })
export class MetricsGateway {
  @SubscribeMessage('where')
  where(): string {
    return 'metrics';
  }
}
