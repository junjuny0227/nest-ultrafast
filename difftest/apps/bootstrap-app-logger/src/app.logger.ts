import { Injectable, LoggerService } from '@nestjs/common';

/**
 * The application's own LoggerService: every line it gets, numbered, with up to
 * three arguments after the message, on stdout. It has no `verbose()` (Nest's `Logger` skips that level),
 * and it throws for the message in THROW_ON.
 */
@Injectable()
export class AppLogger implements LoggerService {
  private count = 0;

  log(message: any, a?: any, b?: any, c?: any): void {
    this.write('log', message, a, b, c);
  }

  error(message: any, a?: any, b?: any, c?: any): void {
    this.write('error', message, a, b, c);
  }

  warn(message: any, a?: any, b?: any, c?: any): void {
    this.write('warn', message, a, b, c);
  }

  debug(message: any, a?: any, b?: any, c?: any): void {
    this.write('debug', message, a, b, c);
  }

  fatal(message: any, a?: any, b?: any, c?: any): void {
    this.write('fatal', message, a, b, c);
  }

  setLogLevels(levels: string[]): void {
    console.log(`[app-logger] levels ${levels.join(',')}`);
  }

  private write(level: string, message: any, a: any, b: any, c: any): void {
    this.count += 1;
    if (process.env.THROW_ON !== undefined && message === process.env.THROW_ON) {
      throw new Error(`the logger refused: ${message}`);
    }
    console.log(`[app-logger ${this.count}] ${level} ${a} | ${b} | ${c} :: ${message}`);
  }
}
