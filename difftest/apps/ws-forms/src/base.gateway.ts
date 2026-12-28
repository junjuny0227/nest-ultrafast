import { Controller, Get, Injectable, UsePipes, ValidationPipe } from '@nestjs/common';
import { OnEvent } from '@nestjs/event-emitter';
import { ConnectedSocket, MessageBody, OnGatewayConnection, OnGatewayInit, SubscribeMessage, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';
import { IsString } from 'class-validator';
import type { Server, WebSocket } from 'ws';

class NoteDto {
  @IsString()
  text: string;
}

/** A service that a gateway gives its server. */
@Injectable()
export class SharedService {
  public server: Server | null = null;
  public note = { text: 'none' };
  sent = 0;

  tell(text: string): void {
    this.server?.clients.forEach((client) => client.send(text));
    this.sent += 1;
  }
}

/** The message handlers that several gateways share. */
export abstract class BaseGateway<T = any> implements OnGatewayConnection {
  @WebSocketServer() protected server: Server;
  readonly clients = new Map<string, WebSocket>();
  protected readonly prefix: string = 'base';

  handleConnection(client: any): void {
    client.id = `${this.prefix}${this.clients.size}`;
    this.clients.set(client.id, client);
    client.send(client.id);
  }

  @SubscribeMessage('who')
  who(@ConnectedSocket() client: any): any {
    return { event: 'who', data: [client.id, this.server.clients.size, this.clients.size] };
  }

  @UsePipes(new ValidationPipe())
  @SubscribeMessage('note')
  note(@MessageBody() note: NoteDto): string {
    return `${this.prefix} ${note.text}`;
  }

  // Of a type that is only known in a subclass: Nest sees `Object`.
  @UsePipes(new ValidationPipe({ whitelist: true }))
  @SubscribeMessage('generic')
  generic(@MessageBody() value: T): any {
    return { event: 'generic', data: value };
  }

  @SubscribeMessage('hidden')
  hidden(): string {
    return 'of the base';
  }

  @SubscribeMessage('twice')
  baseTwice(): string {
    console.log('twice: base');
    return 'base';
  }

  @SubscribeMessage('again')
  again(@ConnectedSocket() client: WebSocket, @MessageBody() data: any): string {
    return `base ${client.readyState} ${data}`;
  }

  @OnEvent('order.created')
  heard(order: any): void {
    if (order === 'base') console.log(this.prefix, 'heard', order);
  }
}

@WebSocketGateway({ path: '/first' })
export class FirstGateway extends BaseGateway<NoteDto> implements OnGatewayInit {
  protected readonly prefix = 'first';

  constructor(readonly shared: SharedService) {
    super();
  }

  afterInit(server: Server): void {
    this.shared.server = server;
  }

  // Without the decorator, no handler.
  hidden(): string {
    return 'of the subclass';
  }

  @SubscribeMessage('twice')
  twice(): string {
    console.log('twice: subclass');
    return 'subclass';
  }

  @SubscribeMessage('again')
  again(@ConnectedSocket() client: WebSocket, @MessageBody() data: any): string {
    return `subclass of ${super.again(client, data)}`;
  }

  @SubscribeMessage('tell')
  tell(@MessageBody() text: string): any {
    this.shared.note = { text };
    this.shared.note.text += '!';
    this.shared.tell(text);
    return { event: 'told', data: [this.shared.sent, this.shared.note, this.shared.server === this.server] };
  }
}

@WebSocketGateway({ path: '/second' })
export class SecondGateway extends BaseGateway {
  protected readonly prefix = 'second';
}

@Controller('shared')
export class SharedController {
  constructor(private readonly first: FirstGateway, private readonly shared: SharedService) {}

  @Get()
  read(): any {
    const [id] = this.first.clients.keys();
    this.shared.sent = this.shared.sent + 10;
    return { size: this.first.clients.size, id, open: this.first.clients.get(id ?? '')?.readyState, sent: this.shared.sent, note: this.shared.note.text };
  }
}
