import { Injectable, InternalServerErrorException, OnModuleInit } from '@nestjs/common';

@Injectable()
export class GreetingService implements OnModuleInit {
  private readonly history: string[] = [];

  greet(who: string): string {
    this.history.push(who);
    return `hello ${who} #${this.history.length}`;
  }

  count(): number {
    return this.history.length;
  }

  all() {
    return { greeted: this.history.map((who) => who), count: this.history.length };
  }

  onModuleInit() {
    console.log(`GreetingService.onModuleInit after ${this.history.length} greeting(s)`);
    if (process.env.FAIL_INIT === '1') {
      throw new InternalServerErrorException('the start failed on purpose');
    }
  }
}
