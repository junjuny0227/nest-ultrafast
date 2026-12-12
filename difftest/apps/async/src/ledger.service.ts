import { ConflictException, Injectable } from '@nestjs/common';

// Shared state changed across awaits, in Node's microtask order.
@Injectable()
export class LedgerService {
  private entries: string[] = [];
  private n = 0;
  private total = 0;

  reset() {
    this.entries = [];
    this.n = 0;
  }

  log() {
    return this.entries;
  }

  async step(name: string) {
    this.entries.push(`${name}1`);
    await null;
    this.entries.push(`${name}2`);
    await Promise.resolve();
    this.entries.push(`${name}3`);
    return name;
  }

  async failEarly(name: string) {
    this.entries.push(`${name}1`);
    await null;
    throw new ConflictException(`${name} failed after one await`);
  }

  async late(name: string) {
    this.entries.push(`${name}1`);
    await null;
    this.entries.push(`${name}2`);
    await null;
    this.entries.push(`${name}3`);
    await null;
    this.entries.push(`${name}4`);
    return name;
  }

  // A read, an await, a write: two of these in one Promise.all lose an update, as in Node.
  async increment() {
    const before = this.n;
    await null;
    this.n = before + 1;
    return this.n;
  }

  count() {
    return this.n;
  }

  async viaReturn() {
    this.entries.push('return start');
    return this.inner('return');
  }

  async viaAwait() {
    this.entries.push('await start');
    return await this.inner('await');
  }

  async afterReturn() {
    const value = await this.viaReturn();
    this.entries.push(`${value} settled`);
    return value;
  }

  async afterAwait() {
    const value = await this.viaAwait();
    this.entries.push(`${value} settled`);
    return value;
  }

  async inner(tag: string) {
    this.entries.push(`${tag} inner`);
    return tag;
  }

  async ticks(name: string) {
    await null;
    this.entries.push(`${name} t1`);
    await null;
    this.entries.push(`${name} t2`);
    await null;
    this.entries.push(`${name} t3`);
    await null;
    this.entries.push(`${name} t4`);
  }

  // Requests run one after the other: this read-await-write never loses an update
  // across requests.
  async add(amount: number) {
    const before = this.total;
    await null;
    await Promise.resolve();
    this.total = before + amount;
    return { before, total: this.total };
  }
}
