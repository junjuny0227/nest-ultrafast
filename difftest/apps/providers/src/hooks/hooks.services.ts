import { Inject, Injectable, OnApplicationBootstrap, OnModuleInit } from '@nestjs/common';
import { ORDER } from './order';

// Nest runs a module's hooks grouped by each provider's hierarchy level (one more than its
// deepest dependency). From @nestjs/core 12.4.1 the level counts dependencies injected
// through `@Inject()` properties too; before, a provider whose only dependency is a
// property sat on level 1 and ran its hooks before that dependency (M18, R11).

@Injectable()
export class Leaf implements OnModuleInit, OnApplicationBootstrap {
  onModuleInit() {
    ORDER.push('init Leaf');
  }

  onApplicationBootstrap() {
    ORDER.push('bootstrap Leaf');
  }
}

@Injectable()
export class Mid implements OnModuleInit {
  constructor(private readonly leaf: Leaf) {}

  onModuleInit() {
    ORDER.push('init Mid');
  }
}

@Injectable()
export class ByProperty implements OnModuleInit, OnApplicationBootstrap {
  @Inject(Mid)
  private readonly mid: Mid;

  onModuleInit() {
    ORDER.push('init ByProperty');
  }

  onApplicationBootstrap() {
    ORDER.push('bootstrap ByProperty');
  }
}

@Injectable()
export class ByCtor implements OnModuleInit {
  constructor(private readonly byProperty: ByProperty) {}

  onModuleInit() {
    ORDER.push('init ByCtor');
  }
}

@Injectable()
export class Mixed implements OnModuleInit, OnApplicationBootstrap {
  @Inject(ByCtor)
  private readonly byCtor: ByCtor;

  constructor(private readonly leaf: Leaf) {}

  onModuleInit() {
    ORDER.push('init Mixed');
  }

  onApplicationBootstrap() {
    ORDER.push('bootstrap Mixed');
  }
}
