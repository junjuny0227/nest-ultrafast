import { HttpException, Injectable, OnApplicationBootstrap } from '@nestjs/common';

/**
 * With TIMERS_CRASH set, a timer callback throws once the application serves: Node
 * prints the error and ends the process with status 1, before any other timer runs (a
 * throw at once; a rejection of an async callback once its microtasks ran).
 */
@Injectable()
export class CrashService implements OnApplicationBootstrap {
  private async step(): Promise<string> {
    await null;
    return 'step';
  }

  onApplicationBootstrap() {
    const crash = process.env.TIMERS_CRASH;
    if (crash === undefined) return;
    setTimeout(() => {
      console.log('first timer');
    }, 300);
    if (crash === 'sync') {
      setTimeout(() => {
        console.log('before the throw');
        throw new Error('boom from a timer');
      }, 700);
    } else if (crash === 'async') {
      setTimeout(async () => {
        console.log('async start');
        const value = await this.step();
        console.log(`after ${value}`);
        throw new Error('late boom');
      }, 700);
    } else if (crash === 'http') {
      setInterval(() => {
        throw new HttpException({ reason: 'teapot', codes: [1, 2] }, 418);
      }, 700);
    } else if (crash === 'overflow') {
      setTimeout(() => {
        console.log('overflowed delay ran');
      }, 4294967296);
      setTimeout(() => {
        throw new Error('after the warning');
      }, 700);
    }
    setTimeout(() => {
      console.log('same deadline, never runs');
    }, 700);
    setTimeout(() => {
      console.log('later, never runs');
    }, 1500);
  }
}
