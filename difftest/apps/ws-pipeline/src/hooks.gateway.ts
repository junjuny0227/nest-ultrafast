import { ArgumentsHost, Catch, UseFilters } from '@nestjs/common';
import { BaseWsExceptionFilter, OnGatewayConnection, OnGatewayDisconnect, SubscribeMessage, WebSocketGateway, WsException } from '@nestjs/websockets';
import type { IncomingMessage } from 'node:http';
import type { WebSocket } from 'ws';

/** `handleConnection` and `handleDisconnect` that send, close, throw and reject, by the query. */
@WebSocketGateway({ path: '/hooks' })
export class HooksGateway implements OnGatewayConnection, OnGatewayDisconnect {
  handleConnection(client: WebSocket, request: IncomingMessage): any {
    const url = request.url ?? '';
    console.log(`connected ${url}`);
    if (url.includes('hello')) client.send('hello');
    if (url.includes('kick')) client.close(4001, 'bye');
    if (url.includes('cut')) client.terminate();
    if (url.includes('refuse')) throw new WsException('not you');
    if (url.includes('fail')) throw new Error('no database');
    if (url.includes('reject')) return this.reject();
    if (url.includes('slow')) return this.slow(client);
    return undefined;
  }

  handleDisconnect(client: WebSocket, reason?: string): void {
    console.log(`disconnected ${reason}`);
    throw new Error('handleDisconnect failed');
  }

  private async reject(): Promise<void> {
    await new Promise((resolve) => setTimeout(resolve, 1));
    throw new WsException('not you, later');
  }

  private async slow(client: WebSocket): Promise<void> {
    await new Promise((resolve) => setTimeout(resolve, 60));
    client.send('at last');
  }

  @SubscribeMessage('text')
  text(): string {
    return 'text';
  }
}

@Catch()
class HookFilter extends BaseWsExceptionFilter {
  catch(exception: any, host: ArgumentsHost): void {
    const socket = host.switchToWs();
    console.log(`filter ${socket.getPattern()} ${JSON.stringify(socket.getData())}`);
    super.catch(exception, host);
  }
}

@UseFilters(HookFilter)
@WebSocketGateway({ path: '/filtered-hooks' })
export class FilteredHooksGateway implements OnGatewayConnection, OnGatewayDisconnect {
  handleConnection(): void {
    throw new WsException('nobody');
  }

  handleDisconnect(): void {
    throw new WsException('nobody left');
  }

  @SubscribeMessage('refused')
  refused(): void {
    throw new WsException('nothing');
  }
}
