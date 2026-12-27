import { ConnectedSocket, MessageBody, OnGatewayConnection, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';
import type { WebSocket } from 'ws';

/** Many messages at once, and clients that do not read what they get. */
@WebSocketGateway({ path: '/flow' })
export class FlowGateway implements OnGatewayConnection, OnGatewayDisconnect {
  private held = 0;
  private open = false;

  handleConnection(): void {
    console.log('flow connected');
  }

  handleDisconnect(client: WebSocket, reason?: string): void {
    console.log(`flow disconnected ${reason}`);
  }

  // Runs until another client sends `release`.
  @SubscribeMessage('hold')
  async hold(): Promise<number> {
    this.held += 1;
    while (!this.open) await new Promise((resolve) => setTimeout(resolve, 20));
    return 1;
  }

  @SubscribeMessage('held')
  count(): number {
    return this.held;
  }

  @SubscribeMessage('release')
  release(): void {
    this.open = true;
  }

  @SubscribeMessage('reset')
  reset(): void {
    this.open = false;
    this.held = 0;
  }

  @SubscribeMessage('ran')
  ran(@MessageBody() data: string): string {
    console.log(`ran ${data}`);
    return data;
  }

  @SubscribeMessage('big')
  big(@MessageBody() size: number): string {
    console.log(`big ${size}`);
    return 'x'.repeat(size);
  }

  @SubscribeMessage('push')
  push(@MessageBody() size: number, @ConnectedSocket() client: WebSocket): void {
    console.log(`push ${size}`);
    client.send('y'.repeat(size));
  }
}
