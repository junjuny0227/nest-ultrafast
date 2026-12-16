import { Injectable, LoggerService } from '@nestjs/common';

/** The application's own LoggerService: `<context>: <message>` on stdout. */
@Injectable()
export class AppLogger implements LoggerService {
  log(message: string, context?: string): void {
    console.log(`app-logger log ${context}: ${message}`);
  }

  error(message: string, stack?: string, context?: string): void {
    console.log(`app-logger error ${context}: ${message} (${stack})`);
  }

  warn(message: string, context?: string): void {
    console.log(`app-logger warn ${context}: ${message}`);
  }
}
