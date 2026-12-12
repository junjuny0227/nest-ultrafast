import { Inject, Injectable } from '@nestjs/common';
import { APP_NAME } from '../tokens';

/** `useClass` for `LoggerService`: same methods but `warn`, and a dependency of its own. */
@Injectable()
export class LoudLogger {
  private readonly lines: string[] = [];

  constructor(@Inject(APP_NAME) private readonly appName: string) {}

  log(message: string) {
    const line = `[${this.appName}] ${message}!`;
    this.lines.push(line);
    return line;
  }

  count() {
    return this.lines.length;
  }

  all() {
    return this.lines;
  }
}
