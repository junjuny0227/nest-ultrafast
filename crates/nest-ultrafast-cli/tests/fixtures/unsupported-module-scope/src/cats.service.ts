import { Injectable, Logger } from '@nestjs/common';

@Injectable()
export class CatsService {
  static total = 0;
  private value = 1;

  get double() {
    return this.value * 2;
  }

  set double(next: number) {
    this.value = next / 2;
  }

  reset() {
    this.double = 4;
  }

  constructor() {
    return this;
  }
}

export class Base {
  static count = 0;

  constructor() {
    this.setup();
  }

  setup() {
    return 1;
  }
}

@Injectable()
export class OrderedService extends Base {
  setup() {
    OrderedService.count = 5;
    return 2;
  }
}

@Injectable()
export class LoggingService extends Logger {}

export class Plain {
  constructor(readonly cats: CatsService) {}
}

@Injectable()
export class PlainChild extends Plain {}
