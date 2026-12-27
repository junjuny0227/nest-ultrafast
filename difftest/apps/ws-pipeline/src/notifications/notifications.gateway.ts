import { ConnectedSocket, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';
import type { WebSocket } from 'ws';
import { NotificationsService } from './notifications.service.js';

@WebSocketGateway({ path: '/notifications' })
export class NotificationsGateway implements OnGatewayDisconnect {
  constructor(private readonly notifications: NotificationsService) {}

  handleDisconnect(client: WebSocket): void {
    this.notifications.remove(client);
  }

  @SubscribeMessage('subscribe')
  subscribe(@ConnectedSocket() client: WebSocket): string {
    this.notifications.add(client);
    return 'subscribed';
  }

  @SubscribeMessage('countdown')
  countdown(@ConnectedSocket() client: WebSocket): Promise<void> {
    return this.notifications.countdown(client);
  }
}
