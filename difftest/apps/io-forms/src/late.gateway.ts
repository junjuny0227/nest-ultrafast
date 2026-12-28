import { OnGatewayInit, WebSocketGateway } from '@nestjs/websockets';

/** Nest does not wait for `afterInit()`: its rejected promise is nobody's, which ends Node. */
@WebSocketGateway({ namespace: 'late' })
export class LateGateway implements OnGatewayInit {
  async afterInit(): Promise<void> {
    if (process.env.INIT !== 'rejects') return;
    await null;
    throw new Error('afterInit failed');
  }
}
