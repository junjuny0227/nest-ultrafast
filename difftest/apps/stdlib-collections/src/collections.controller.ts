import { Body, Controller, Get, Post } from '@nestjs/common';
import { CacheService } from './cache.service';

/**
 * Keys and values cross JSON as themselves, except `'#NaN'`, `'#-0'`, `'#u'`
 * (`undefined`) and `'#o0'`..`'#o2'`: objects made once per request, so that identity
 * decides (`{}` and `{}` are two keys).
 */
@Controller('collections')
export class CollectionsController {
  constructor(private readonly cache: CacheService) {}

  private key(raw: any, pool: object[]): any {
    if (raw === '#NaN') return 0 / 0;
    if (raw === '#-0') return -0;
    if (raw === '#u') return undefined;
    if (raw === '#o0') return pool[0];
    if (raw === '#o1') return pool[1];
    if (raw === '#o2') return pool[2];
    return raw;
  }

  private show(value: any, pool: object[]): any {
    if (value === undefined) return '#u';
    if (typeof value === 'number' && value !== value) return '#NaN';
    if (value === 0 && 1 / value < 0) return '#-0';
    const index = pool.findIndex((p) => p === value);
    if (index >= 0) return `#o${index}`;
    if (Array.isArray(value)) return value.map((v) => this.show(v, pool));
    return value;
  }

  @Post('map')
  map(@Body() body: { init?: any[][]; ops: any[][] }) {
    const pool: object[] = [{ id: 0 }, { id: 1 }, [2]];
    const m = new Map<any, any>(body.init === undefined ? undefined : body.init.map((e): [any, any] => [this.key(e[0], pool), this.key(e[1], pool)]));
    const results: any[] = [];
    for (const op of body.ops) {
      const k = this.key(op[1], pool);
      switch (op[0]) {
        case 'set':
          results.push(m.set(k, this.key(op[2], pool)) === m);
          break;
        case 'get':
          results.push(this.show(m.get(k), pool));
          break;
        case 'has':
          results.push(m.has(k));
          break;
        case 'delete':
          results.push(m.delete(k));
          break;
        case 'clear':
          results.push(m.clear() === undefined);
          break;
        default:
          results.push(m.size);
      }
    }
    return {
      results,
      size: m.size,
      entries: [...m].map((e) => this.show(e, pool)),
      keys: Array.from(m.keys()).map((k) => this.show(k, pool)),
      values: [...m.values()].map((v) => this.show(v, pool)),
      json: JSON.stringify({ m }),
      text: `${m} ${String(m.entries())}`,
      isMap: m instanceof Map,
      isSet: m instanceof Set,
      type: typeof m,
    };
  }

  @Post('set')
  set(@Body() body: { init?: any[]; ops: any[][] }) {
    const pool: object[] = [{ id: 0 }, { id: 1 }, [2]];
    const s = new Set<any>(body.init === undefined ? undefined : body.init.map((v) => this.key(v, pool)));
    const results: any[] = [];
    for (const op of body.ops) {
      const v = this.key(op[1], pool);
      if (op[0] === 'add') results.push(s.add(v) === s);
      else if (op[0] === 'has') results.push(s.has(v));
      else if (op[0] === 'delete') results.push(s.delete(v));
      else if (op[0] === 'clear') results.push(s.clear() === undefined);
      else results.push(s.size);
    }
    const pairs: any[] = [];
    for (const [a, b] of s.entries()) pairs.push(a === b || (a !== a && b !== b));
    return {
      results,
      size: s.size,
      values: [...s].map((v) => this.show(v, pool)),
      keys: Array.from(s.keys(), (k) => this.show(k, pool)),
      pairs,
      json: JSON.stringify([s, s.values()]),
      text: String(s) + String(s.keys()),
      isMap: s instanceof Map,
      isSet: s instanceof Set,
    };
  }

  /** `[...new Set(items)]`: the usual way to drop duplicates, first occurrence kept. */
  @Post('unique')
  unique(@Body() body: { a: any[]; b: any[] }) {
    const union = new Set([...body.a, ...body.b]);
    const common = body.a.filter((x) => new Set(body.b).has(x));
    return { union: [...union], common, sizes: [new Set(body.a).size, new Set(body.b).size, union.size] };
  }

  @Post('from')
  from(@Body() body: { value: any; mode: string; n?: any }) {
    if (body.mode === 'mapped') return Array.from(body.value, (v, i) => [v, i]);
    if (body.mode === 'length') return Array.from({ length: body.n }, (_, i) => i * i);
    if (body.mode === 'pairs') return Array.from(new Map<any, any>(body.value), ([k, v]) => `${k}=${v}`);
    return Array.from(body.value);
  }

  @Post('construct')
  construct(@Body() body: { value: any; kind: string }) {
    try {
      const made = body.kind === 'map' ? new Map(body.value) : new Set(body.value);
      return { size: made.size, json: JSON.stringify(Array.from(made)) };
    } catch (e) {
      return { typeError: e instanceof TypeError, rangeError: e instanceof RangeError };
    }
  }

  @Post('throw')
  throws(@Body() body: { value: any; kind: string }) {
    if (body.kind === 'from') return Array.from(body.value);
    return body.kind === 'map' ? new Map(body.value).size : new Set(body.value).size;
  }

  /** A `Map` or `Set` as the response, or inside it: `{}` in JSON. */
  @Post('raw')
  raw(@Body() body: { kind: string }) {
    const m = new Map<string, number>([['a', 1]]);
    if (body.kind === 'map') return m;
    if (body.kind === 'set') return new Set([1, 2]);
    if (body.kind === 'iterator') return m.keys();
    return { m, s: new Set(['x']), list: [m, m.values()] };
  }

  @Post('hit')
  hit(@Body() body: { key: string; tag: string }) {
    return this.cache.hit(body.key, body.tag);
  }

  @Post('forget')
  forget(@Body() body: { key: string }) {
    return this.cache.forget(body.key);
  }

  @Get('report')
  report() {
    return this.cache.report();
  }
}
