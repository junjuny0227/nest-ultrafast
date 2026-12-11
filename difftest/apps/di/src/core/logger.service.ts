import { Injectable, OnModuleInit } from '@nestjs/common';

@Injectable()
export class LoggerService implements OnModuleInit {
  private readonly entries: string[] = [];

  onModuleInit() {
    this.entries.push('logger ready');
  }

  log(message: string) {
    return this.entries.push(message);
  }

  all() {
    return this.entries;
  }
}
