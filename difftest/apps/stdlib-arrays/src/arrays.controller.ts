import { Body, Controller, Post } from '@nestjs/common';

/** A top-level function as a callback: its default parameter gets the index, as in Node. */
function tag(value: any, index: number = -1, all?: any[]): string {
  return `${value}@${index}/${all === undefined ? 'none' : all.length}`;
}

function byNumber(a: any, b: any): number {
  return a - b;
}

const isSmall = (x: any): boolean => typeof x === 'number' && x < 10;

const sum = (total: any, x: any, index: number) => total + x * index;

/**
 * Values cross JSON as themselves, except `'#u'` (undefined), `'#NaN'`, `'#-0'`,
 * `'#inf'`, `'#-inf'` and `'#o<n>'`: object `n` of the request's pool (`{ k: n }`),
 * compared by identity.
 */
@Controller('arrays')
export class ArraysController {
  private dec(raw: any, pool: any[]): any {
    if (raw === '#u') return undefined;
    if (raw === '#NaN') return 0 / 0;
    if (raw === '#-0') return -0;
    if (raw === '#inf') return 1 / 0;
    if (raw === '#-inf') return -1 / 0;
    if (typeof raw === 'string' && raw.startsWith('#o')) return pool.at(Number(raw.slice(2)));
    if (Array.isArray(raw)) return raw.map((v) => this.dec(v, pool));
    return raw;
  }

  private show(value: any, pool: any[]): any {
    if (value === undefined) return '#u';
    if (typeof value === 'number') {
      if (value !== value) return '#NaN';
      if (value === 0 && 1 / value < 0) return '#-0';
      if (value === 1 / 0) return '#inf';
      if (value === -1 / 0) return '#-inf';
      return value;
    }
    const index = pool.findIndex((p) => p === value);
    if (index >= 0) return `#o${index}`;
    if (Array.isArray(value)) return value.map((v) => this.show(v, pool));
    return value;
  }

  private compare(body: { cmp: string; answers?: any[] }, a: any, b: any, calls: any[], items: any[], pool: any[]): any {
    calls.push([this.show(a, pool), this.show(b, pool)]);
    const answers = body.answers ?? [0];
    switch (body.cmp) {
      case 'asc':
        return a - b;
      case 'desc':
        return b - a;
      case 'key':
        return a.k - b.k;
      case 'text':
        return a < b ? -1 : a > b ? 1 : 0;
      case 'table':
        return this.dec(answers.at((calls.length - 1) % answers.length), pool);
      case 'pop':
        if (calls.length % 3 === 1) items.pop();
        return a - b;
      case 'push':
        if (items.length < 40) items.push(calls.length);
        return a - b;
      case 'set':
        items.splice(calls.length % items.length, 1, -calls.length);
        return b - a;
      default:
        return a > b;
    }
  }

  @Post('sort')
  sort(@Body() body: { items: any[]; pool?: number[]; cmp: string; answers?: any[]; copy?: boolean; quiet?: boolean }) {
    const pool: any[] = (body.pool ?? []).map((k) => ({ k }));
    const items: any[] = this.dec(body.items, pool);
    const calls: any[] = [];
    let result: any[];
    try {
      if (body.cmp === 'none') {
        result = body.copy ? items.toSorted() : items.sort();
      } else if (body.cmp === 'helper') {
        result = body.copy ? items.toSorted(byNumber) : items.sort(byNumber);
      } else if (body.copy) {
        result = items.toSorted((a, b) => this.compare(body, a, b, calls, items, pool));
      } else {
        result = items.sort((a, b) => this.compare(body, a, b, calls, items, pool));
      }
    } catch (e) {
      return { error: e instanceof Error ? e.message : 'other', calls, items: this.show(items, pool) };
    }
    // `quiet`: without the comparator's calls. V8 before 14.x (Node 22/24, CI's Node) sorts
    // fewer than 8 elements in place with TimSort's runs, V8 14.6 (Node 26, the oracle) by
    // binary insertion: the same order, other calls.
    return { result: this.show(result, pool), same: result === items, items: this.show(items, pool), calls: body.quiet ? 'quiet' : calls };
  }

  /** The `n`th (1-based) answer of the script, or `fallback` without answers. */
  private answer(answers: any[] | undefined, n: number, fallback: any, pool: any[]): any {
    if (answers === undefined || answers.length === 0) return fallback;
    return this.dec(answers.at((n - 1) % answers.length), pool);
  }

  /** The script's change of `items` at the `n`th call of a callback. */
  private mutate(items: any[], script: any[][] | undefined, n: number) {
    const op = script === undefined ? undefined : script.at(n - 1);
    if (op === undefined || op === null) return;
    switch (op[0]) {
      case 'pop':
        items.pop();
        break;
      case 'shift':
        items.shift();
        break;
      case 'push':
        items.push(op[1]);
        break;
      case 'unshift':
        items.unshift(op[1]);
        break;
      case 'set':
        if (op[1] < items.length) items.splice(op[1], 1, op[2]);
        break;
      case 'splice':
        items.splice(op[1], op[2]);
        break;
      default:
        items.reverse();
    }
  }

  @Post('each')
  each(@Body() body: { items: any[]; method: string; script?: any[][]; answers?: any[]; initial?: any; noInitial?: boolean }) {
    const pool: any[] = [];
    const items: any[] = this.dec(body.items, pool);
    const seen: any[] = [];
    const s = (v: any) => this.show(v, pool);
    let result: any;
    try {
      switch (body.method) {
        case 'forEach':
          result = items.forEach((v, i, a) => {
            seen.push([s(v), i, a === items]);
            this.mutate(items, body.script, seen.length);
          });
          break;
        case 'every':
          result = items.every((v, i, a) => {
            seen.push([s(v), i, a === items]);
            this.mutate(items, body.script, seen.length);
            return this.answer(body.answers, seen.length, true, pool);
          });
          break;
        case 'some':
          result = items.some((v, i, a) => {
            seen.push([s(v), i, a === items]);
            this.mutate(items, body.script, seen.length);
            return this.answer(body.answers, seen.length, false, pool);
          });
          break;
        case 'filter':
          result = items.filter((v, i) => {
            seen.push([s(v), i]);
            this.mutate(items, body.script, seen.length);
            return this.answer(body.answers, seen.length, true, pool);
          });
          break;
        case 'find':
          result = items.find((v, i) => {
            seen.push([s(v), i]);
            this.mutate(items, body.script, seen.length);
            return this.answer(body.answers, seen.length, false, pool);
          });
          break;
        case 'findIndex':
          result = items.findIndex((v, i) => {
            seen.push([s(v), i]);
            this.mutate(items, body.script, seen.length);
            return this.answer(body.answers, seen.length, false, pool);
          });
          break;
        case 'findLast':
          result = items.findLast((v, i, a) => {
            seen.push([s(v), i, a === items]);
            this.mutate(items, body.script, seen.length);
            return this.answer(body.answers, seen.length, false, pool);
          });
          break;
        case 'findLastIndex':
          result = items.findLastIndex((v, i) => {
            seen.push([s(v), i]);
            this.mutate(items, body.script, seen.length);
            return this.answer(body.answers, seen.length, false, pool);
          });
          break;
        case 'map':
          result = items.map((v, i) => {
            seen.push([s(v), i]);
            this.mutate(items, body.script, seen.length);
            return this.answer(body.answers, seen.length, v, pool);
          });
          break;
        case 'flatMap':
          result = items.flatMap((v, i, a) => {
            seen.push([s(v), i, a === items]);
            this.mutate(items, body.script, seen.length);
            return this.answer(body.answers, seen.length, v, pool);
          });
          break;
        case 'reduce':
          if (body.noInitial) {
            result = items.reduce((acc, v, i, a) => {
              seen.push([s(acc), s(v), i, a === items]);
              this.mutate(items, body.script, seen.length);
              return this.answer(body.answers, seen.length, `${acc}+${v}`, pool);
            });
          } else {
            result = items.reduce((acc, v, i, a) => {
              seen.push([s(acc), s(v), i, a === items]);
              this.mutate(items, body.script, seen.length);
              return this.answer(body.answers, seen.length, `${acc}+${v}`, pool);
            }, this.dec(body.initial, pool));
          }
          break;
        case 'reduceRight':
          if (body.noInitial) {
            result = items.reduceRight((acc, v, i) => {
              seen.push([s(acc), s(v), i]);
              this.mutate(items, body.script, seen.length);
              return this.answer(body.answers, seen.length, `${acc}+${v}`, pool);
            });
          } else {
            result = items.reduceRight((acc, v, i) => {
              seen.push([s(acc), s(v), i]);
              this.mutate(items, body.script, seen.length);
              return this.answer(body.answers, seen.length, `${acc}+${v}`, pool);
            }, this.dec(body.initial, pool));
          }
          break;
        case 'tag':
          result = [items.map(tag), items.filter(isSmall), items.flatMap(tag), items.reduce(sum, 0)];
          items.forEach(tag);
          break;
        default:
          result = 'unknown';
      }
    } catch (e) {
      return { error: e instanceof TypeError ? e.message : 'other', seen, items: s(items) };
    }
    return { result: s(result), seen, items: s(items) };
  }

  @Post('plain')
  plain(@Body() body: { items: any[]; method: string; args: any[] }) {
    const pool: any[] = [{ k: 0 }, { k: 1 }];
    const items: any[] = this.dec(body.items, pool);
    const a: any[] = this.dec(body.args, pool);
    const n = a.length;
    let result: any;
    switch (body.method) {
      case 'at':
        result = items.at(a[0]);
        break;
      case 'concat':
        result = n === 0 ? items.concat() : n === 1 ? items.concat(a[0]) : items.concat(a[0], a[1]);
        break;
      case 'fill':
        result = n === 1 ? items.fill(a[0]) : n === 2 ? items.fill(a[0], a[1]) : items.fill(a[0], a[1], a[2]);
        break;
      case 'flat':
        result = n === 0 ? items.flat() : items.flat(a[0]);
        break;
      case 'includes':
        result = n === 1 ? items.includes(a[0]) : items.includes(a[0], a[1]);
        break;
      case 'indexOf':
        result = n === 1 ? items.indexOf(a[0]) : items.indexOf(a[0], a[1]);
        break;
      case 'lastIndexOf':
        result = n === 1 ? items.lastIndexOf(a[0]) : items.lastIndexOf(a[0], a[1]);
        break;
      case 'join':
        result = n === 0 ? items.join() : items.join(a[0]);
        break;
      case 'joinSelf':
        items.push(items);
        result = items.join(a[0]);
        items.pop();
        break;
      case 'pop':
        result = items.pop();
        break;
      case 'shift':
        result = items.shift();
        break;
      case 'unshift':
        result = n === 0 ? items.unshift() : n === 1 ? items.unshift(a[0]) : items.unshift(a[0], a[1]);
        break;
      case 'reverse':
        result = items.reverse();
        break;
      case 'toReversed':
        result = items.toReversed();
        break;
      case 'slice':
        result = n === 0 ? items.slice() : n === 1 ? items.slice(a[0]) : items.slice(a[0], a[1]);
        break;
      case 'splice':
        result =
          n <= 1 ? items.splice(a[0]) : n === 2 ? items.splice(a[0], a[1]) : items.splice(a[0], a[1], a[2], a[3]);
        break;
      default:
        result = 'unknown';
    }
    return { result: this.show(result, pool), same: result === items, items: this.show(items, pool), text: `${items}` };
  }

  /** Methods called on a value typed `any`: dispatched on what it is at run time. */
  @Post('dynamic')
  dynamic(@Body() body: { value: any; search: any }) {
    const x: any = body.value;
    try {
      return {
        includes: x.includes(body.search),
        indexOf: x.indexOf(body.search),
        slice: x.slice(1),
        at: x.at(-1),
        concat: x.concat(body.search),
      };
    } catch (e) {
      return { typeError: e instanceof TypeError };
    }
  }

  @Post('dynamic-each')
  dynamicEach(@Body() body: { value: any }) {
    const x: any = body.value;
    const seen: any[] = [];
    try {
      x.forEach((v: any, i: any) => {
        seen.push([v, i]);
      });
      return { seen, sorted: x.toSorted(), joined: x.join('|'), reduced: x.reduce((acc: any, v: any) => `${acc}${v}`, '>') };
    } catch (e) {
      return { typeError: e instanceof TypeError, seen };
    }
  }
}
