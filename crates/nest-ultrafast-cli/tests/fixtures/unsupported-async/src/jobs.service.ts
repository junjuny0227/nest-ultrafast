import { Injectable } from '@nestjs/common';

@Injectable()
export class JobsService {
  private ids = [1, 2];

  async work() {
    await null;
    return 1;
  }

  fireAndForget() {
    this.work();
  }

  keep() {
    const pending = this.work();
    return 'kept';
  }

  chained() {
    return this.work().then((n) => n + 1);
  }

  created() {
    return new Promise((resolve) => resolve(1));
  }

  async raced() {
    return Promise.race([this.work(), this.work()]);
  }

  async mapped() {
    return this.ids.map(async (id) => id);
  }

  async looped() {
    for await (const id of this.ids) {
      return id;
    }
  }

  untyped(): any {
    return this.work();
  }

  table() {
    console.table(this.ids);
  }
}
