import { LoggerService } from '@nestjs/common';

export class AppLogger implements LoggerService {
  log(message: any, context?: string): void {
    console.log(`log ${context}: ${message}`);
  }

  error(message: any, context?: string): void {
    console.log(`error ${context}: ${message}`);
  }

  warn(message: any, context?: string): void {
    console.log(`warn ${context}: ${message}`);
  }
}
