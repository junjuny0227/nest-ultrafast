import { Injectable } from '@nestjs/common';
import { ChatGateway } from './chat.gateway.js';

@Injectable()
export class ChatService {
  constructor(private readonly gateway: ChatGateway) {}

  say(text: string): number {
    return this.gateway.announce(text);
  }
}
