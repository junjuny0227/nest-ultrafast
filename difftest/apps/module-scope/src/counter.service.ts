import { Injectable } from '@nestjs/common';
import { LIMITS } from './constants';
import { note } from './order';

@Injectable()
export class CounterService {
  static created = 0;
  static readonly LIMIT = LIMITS.max;
  static readonly LOADED = note('CounterService static');
  private readonly tag = note('CounterService field');
  private count: number;
  private readonly items: string[] = [];

  constructor() {
    CounterService.created++;
    this.count = CounterService.LIMIT * 10;
    note(`CounterService constructor after ${this.tag}`);
  }

  get total(): number {
    return this.count + this.items.length;
  }

  get summary() {
    return `${this.total} (${this.items.length} items)`;
  }

  add(item: string) {
    this.items.push(item);
    this.count += 1;
    return this.summary;
  }

  static describe(): string {
    return `created ${CounterService.created}`;
  }

  static make(prefix: string, suffix = 'end') {
    return `${prefix}-${CounterService.created}-${suffix}`;
  }
}
