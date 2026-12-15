import { Injectable } from '@nestjs/common';
import { CounterService } from './counter.service';
import { note } from './order';
import { ScopeService } from './scope.service';

// A base class with an abstract method, a constructor with a parameter property, a
// field, a getter and a static field.
export abstract class BaseRepository {
  static instances = 0;
  protected readonly items: string[] = [];
  protected readonly created = note('BaseRepository field');

  constructor(
    protected readonly counter: CounterService,
    label: string,
  ) {
    BaseRepository.instances++;
    note(`BaseRepository constructor ${label}`);
    this.items.push(label);
  }

  abstract kind(): string;

  describe() {
    return `${this.kind()}:${JSON.stringify(this.items)}`;
  }

  add(item: string) {
    this.items.push(item);
    return this.describe();
  }

  get size() {
    return this.items.length;
  }
}

@Injectable()
export class UserRepository extends BaseRepository {
  private readonly suffix = note('UserRepository field');

  constructor(counter: CounterService) {
    super(counter, `users-${UserRepository.instances}`);
    note(`UserRepository constructor after ${this.suffix}`);
  }

  kind() {
    return 'user';
  }

  add(item: string) {
    return `${super.add(`u-${item}`)}!`;
  }

  viaBase() {
    return { counted: this.counter.add('via base'), size: this.size };
  }
}

@Injectable()
export class Greeter {
  protected greeting = 'hello';

  constructor(protected readonly scope: ScopeService) {
    note(`Greeter constructor ${this.greeting}`);
  }

  greet(name: string) {
    return `${this.greeting} ${name} (${this.scope.levels().high})`;
  }
}

// No constructor: Nest injects what Greeter's constructor declares.
@Injectable()
export class LoudGreeter extends Greeter {
  protected greeting = 'HELLO';

  greet(name: string) {
    return `${super.greet(name)}!`;
  }
}
