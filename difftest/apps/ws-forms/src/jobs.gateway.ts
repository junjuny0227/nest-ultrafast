import { EventEmitter2, OnEvent } from '@nestjs/event-emitter';
import { Cron, Interval, Timeout } from '@nestjs/schedule';
import { MessageBody, SubscribeMessage, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';
import type { Server } from 'ws';

/** Methods that other packages call, on a gateway. */
@WebSocketGateway({ path: '/jobs' })
export class JobsGateway {
  @WebSocketServer() server: Server;
  private awaited = '';

  constructor(private readonly events: EventEmitter2) {}

  @SubscribeMessage('emit')
  emit(@MessageBody() order: any): string {
    const heard = this.events.emit('order.created', order);
    console.log('emitted', heard);
    return 'emitted';
  }

  @OnEvent('order.created')
  created(order: any): void {
    this.broadcast('created', order);
  }

  @OnEvent('order.created')
  async stored(order: any): Promise<void> {
    await null;
    this.broadcast('stored', order);
  }

  // Both, as on any provider.
  @OnEvent('order.shipped')
  @SubscribeMessage('ship')
  ship(@MessageBody() order: any): string {
    console.log('ship', order);
    return 'shipped';
  }

  @SubscribeMessage('await')
  await(@MessageBody() job: string): void {
    this.awaited = job;
  }

  @Cron('* * * * * *')
  cron(): void {
    this.tick('cron');
  }

  @Interval(100)
  interval(): void {
    this.tick('interval');
  }

  @Timeout(100)
  timeout(): void {
    if (process.env.JOBS) console.log('timeout', this.server.clients.size);
  }

  private tick(job: string): void {
    if (this.awaited !== job) return;
    this.awaited = '';
    this.broadcast('tick', job);
  }

  private broadcast(event: string, data: any): void {
    this.server.clients.forEach((client) => client.send(JSON.stringify({ event, data })));
  }
}
