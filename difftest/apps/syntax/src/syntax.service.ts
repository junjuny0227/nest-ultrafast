import { Injectable } from '@nestjs/common';

export interface Options {
  greeting?: string;
  punct?: string | null;
}

@Injectable()
export class SyntaxService {
  calls = 0;

  // Defaults: only `undefined` takes them, each call evaluates them again, and a later
  // default sees the earlier parameters.
  greet(name = 'world', { greeting = 'Hello', punct = '!' }: Options = {}, stamp = ++this.calls, tag = `${name}#${stamp}`): string {
    return `${greeting}, ${name}${punct} (${tag})`;
  }

  // An array pattern parameter with a hole, a default and a rest element.
  ends([first, , third = 'none', ...others]: string[]) {
    return { first, third, others };
  }

  async double(value: number): Promise<number> {
    await null;
    return value * 2;
  }

  // `return` from inside a loop of a method.
  firstOver(values: number[], limit: number): number | null {
    for (const value of values) {
      if (value > limit) return value;
    }
    return null;
  }
}
