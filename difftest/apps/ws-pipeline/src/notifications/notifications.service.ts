import { Injectable } from '@nestjs/common';
import type { WebSocket } from 'ws';

@Injectable()
export class NotificationsService {
  private readonly clients = new Set<WebSocket>();

  add(client: WebSocket): void {
    this.clients.add(client);
  }

  remove(client: WebSocket): void {
    this.clients.delete(client);
    console.log(`${this.clients.size} subscribed`);
  }

  notify(text: string): number {
    for (const client of this.clients) {
      client.send(JSON.stringify({ event: 'notification', data: text }));
    }
    return this.clients.size;
  }

  async countdown(client: WebSocket): Promise<void> {
    for (let left = 3; left > 0; left--) {
      client.send(`${left}`);
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    client.send('go');
  }
}
