import { Injectable, Logger, OnModuleInit } from '@nestjs/common';

const TIMED = 'Timed';

@Injectable()
export class CatsService implements OnModuleInit {
  private readonly logger = new Logger(CatsService.name);
  // Ends its lines with ` +<ms>ms`: the time since any logger last printed one.
  private readonly timed = new Logger(TIMED, { timestamp: true });
  private names: string[] = [];

  // The first line the application writes: its time is the time since Nest's own
  // startup lines (which the binary does not print).
  onModuleInit() {
    this.timed.log('a timed line in onModuleInit');
    this.logger.log('CatsService is ready');
  }

  add(name: string) {
    this.names.push(name);
    this.logger.log(`added ${name}`);
    this.logger.debug(`there are ${this.names.length} cats`);
    this.timed.verbose(`timed: ${this.names.length}`);
    return this.names.length;
  }

  timedLines() {
    this.timed.warn('the first timed line of the request');
    this.timed.log('a second one');
    this.timed.error('a timed error');
    this.timed.debug('a timed debug line', 'TimedOverride');
  }
}
