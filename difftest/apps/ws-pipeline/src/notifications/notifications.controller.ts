import { Controller, Param, Post } from '@nestjs/common';
import { NotificationsService } from './notifications.service.js';

@Controller('notify')
export class NotificationsController {
  constructor(private readonly notifications: NotificationsService) {}

  @Post(':text')
  notify(@Param('text') text: string): string {
    return `sent to ${this.notifications.notify(text)}`;
  }
}
