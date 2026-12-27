import { MessageBody, OnGatewayInit, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';
import type { WsResponse } from '@nestjs/websockets';

// No slash in front, one behind: Nest serves it on `/alerts`.
@WebSocketGateway({ path: 'alerts/' })
export class AlertsGateway implements OnGatewayInit {
  afterInit(): void {
    console.log('alerts afterInit');
  }

  @SubscribeMessage('raise')
  raise(@MessageBody() text: string): WsResponse<string> {
    return { event: 'raised', data: text };
  }
}

@WebSocketGateway()
export class RootGateway {
  @SubscribeMessage('where')
  where(): string {
    return 'root';
  }
}
