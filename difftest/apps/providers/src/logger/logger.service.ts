import { Injectable } from '@nestjs/common';

/** The token, and the type the controllers use. `AppModule` provides `LoudLogger` for it. */
@Injectable()
export class LoggerService {
  private readonly lines: string[] = [];

  log(message: string) {
    this.lines.push(message);
    return message;
  }

  count() {
    return this.lines.length;
  }

  all() {
    return this.lines;
  }

  warn(message: string) {
    return `warn: ${message}`;
  }
}
