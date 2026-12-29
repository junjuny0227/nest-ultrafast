import { SkipThrottle } from '@nestjs/throttler';
import { ConnectedSocket, MessageBody, OnGatewayConnection, OnGatewayDisconnect, OnGatewayInit, SubscribeMessage, WebSocketGateway, WebSocketServer, WsException } from '@nestjs/websockets';
import type { Namespace, Socket } from 'socket.io';

function said(what: unknown) {
  console.log(`said ${typeof what} ${what}`);
}

/** Middleware in front of the clients, and listeners of its own on them. */
@SkipThrottle()
@WebSocketGateway({ namespace: 'watched' })
export class WatchedGateway implements OnGatewayInit, OnGatewayConnection, OnGatewayDisconnect {
  @WebSocketServer() server: Namespace;

  afterInit(server: Namespace) {
    server.use((client, next) => {
      const { token } = client.handshake.auth;
      console.log(`first ${token} ${client.connected} ${client.rooms.size}`);
      if (token === 'none') return next(new Error('no token'));
      client.data.seen = ['first'];
      client.on('order', () => console.log('of the middleware'));
      client.on('disconnect', (reason) => console.log(`of the middleware ${reason}`));
      client.once('asked', (value, answer) => answer(value));
      next();
      console.log('behind next()');
      if (token === 'throws') throw new Error('behind next()');
    });
    server.use(async (client: any, next: any) => {
      await null;
      try {
        if (client.handshake.auth.token === 'bad') throw new WsException({ message: 'bad token', code: 7 });
        client.data.seen.push('second');
        client.join('admitted');
        next();
      } catch (error) {
        next(error);
      }
    });
    server.use((client: any, next: any) => (client.handshake.auth.token === 'data' ? next({ message: 'an object', data: { code: 1 } }) : next()));
  }

  handleConnection(client: Socket) {
    console.log(`hook ${client.data.seen} ${client.rooms.size}`);
    const leaving = (reason: string) => console.log(`leaving ${reason} ${client.connected} ${client.rooms.size}`);
    client.on('disconnecting', leaving);
    client.on('disconnect', (reason) => console.log(`gone ${reason} ${client.connected} ${client.rooms.size}`));
    client.on('never', leaving).off('never', leaving);
    client.on('say', said);
    client.on('sum', (a: any, b: any, answer: any) => answer(a + b));
    client.on('perhaps', (a: any, answer: any) => (typeof answer === 'function' ? answer(a) : client.emit('no answer wanted', a)));
    client.once('once', (value: any) => client.emit('once', value));
    client.on('both', (value: any) => client.emit('own', value));
    client.on('order', () => console.log('of the hook'));
    client.on('lost', () => {
      throw new Error('in a listener');
    });
    client.on('error', (error) => console.log(`error ${error?.message}`));
    if (client.handshake.auth.token === 'out') client.disconnect();
  }

  handleDisconnect(client: Socket, reason: string) {
    console.log(`handleDisconnect ${reason}`);
  }

  @SubscribeMessage('order')
  order() {
    console.log('of Nest');
  }

  @SubscribeMessage('lost')
  lost() {
    console.log('of Nest');
  }

  @SubscribeMessage('both')
  both(@ConnectedSocket() client: any, @MessageBody() value: unknown) {
    client.emit('nest', value);
    client.once('both', (again: any) => client.emit('late', again));
  }
}
