import { Body, Controller, Post } from '@nestjs/common';
import { IsString } from 'class-validator';
import { ChatService } from './chat.service.js';

export class SayDto {
  @IsString()
  text: string;
}

@Controller('chat')
export class ChatController {
  constructor(private readonly chat: ChatService) {}

  @Post('say')
  say(@Body() body: SayDto): { reached: number } {
    return { reached: this.chat.say(body.text) };
  }
}
