import { WsException } from '@nestjs/websockets';

const KIND = 'refusal';

/** Exceptions of the application's own, which only pass something on to `WsException`. */
export class Refusal extends WsException {
  constructor(reason: string, code = 400) {
    super({ kind: KIND, reason, code });
  }
}

export class NotYours extends Refusal {
  constructor(what: string) {
    super(`${what} is not yours`, 403);
  }
}

export class TooLate extends WsException {}
