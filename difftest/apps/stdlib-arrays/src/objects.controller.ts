import { Body, Controller, Post } from '@nestjs/common';

class Point {
  x: number;
  y: number;
  constructor(x: number, y: number) {
    this.x = x;
    this.y = y;
  }
  get sum() {
    return this.x + this.y;
  }
}

/** A top-level replacer. */
function hideSecrets(key: string, value: any): any {
  return key.startsWith('secret') ? undefined : value;
}

/**
 * `Object.keys/values/entries/fromEntries/hasOwn` on what a JSON body holds (V8's key
 * order: array indices first), `JSON.stringify` with a replacer list or function and an
 * indent, and `JSON.parse` with V8's error texts.
 */
@Controller()
export class ObjectsController {
  private value(kind: string, raw: any): any {
    switch (kind) {
      case 'point':
        return new Point(1, 2);
      case 'map':
        return new Map<any, any>([['a', 1]]);
      case 'date':
        return new Date(0);
      case 'null':
        return null;
      case 'undefined':
        return undefined;
      case 'number':
        return 42;
      case 'pairs':
        return Object.fromEntries(raw);
      case 'assigned':
        return Object.assign({ z: 0, 5: 'five' }, raw, { a: 'last' });
      default:
        return raw;
    }
  }

  @Post('objects/own')
  own(@Body() body: { kind: string; value?: any; key?: any }) {
    const value = this.value(body.kind, body.value);
    try {
      return {
        keys: Object.keys(value),
        values: Object.values(value),
        entries: Object.entries(value),
        has: Object.hasOwn(value, body.key),
        sum: Object.values(value).reduce((acc: any, v: any) => acc + (typeof v === 'number' ? v : 0), 0),
      };
    } catch (e) {
      return { error: e instanceof TypeError ? e.message : 'other' };
    }
  }

  @Post('objects/from')
  from(@Body() body: { entries: any; map?: boolean }) {
    try {
      const source = body.map ? new Map<any, any>(body.entries) : body.entries;
      const object = Object.fromEntries(source);
      return { object, keys: Object.keys(object), text: JSON.stringify(object) };
    } catch (e) {
      return { error: e instanceof TypeError ? e.message : 'other' };
    }
  }

  private revive(raw: any): any {
    if (raw === '#u') return undefined;
    if (raw === '#NaN') return 0 / 0;
    if (raw === '#-0') return -0;
    if (raw === '#inf') return 1 / 0;
    if (typeof raw === 'string' && raw.startsWith('#date:')) return new Date(Number(raw.slice(6)));
    if (Array.isArray(raw)) return raw.map((v) => this.revive(v));
    if (raw !== null && typeof raw === 'object') {
      return Object.fromEntries(Object.entries(raw).map(([k, v]) => [k, this.revive(v)]));
    }
    return raw;
  }

  private replace(rule: string, key: string, value: any): any {
    switch (rule) {
      case 'double':
        return typeof value === 'number' ? value * 2 : value;
      case 'drop':
        return key.startsWith('x') ? undefined : value;
      case 'wrap':
        return typeof value === 'string' && key !== '0' ? [value] : value;
      case 'root':
        return key === '' ? { wrapped: value, n: 1 } : value;
      case 'key':
        return key === '' ? value : key;
      default:
        return value;
    }
  }

  @Post('json/stringify')
  stringify(@Body() body: { value: any; mode: string; replacer?: any; space?: any; rule?: string }) {
    const value = this.revive(body.value);
    const space = this.revive(body.space);
    const calls: any[] = [];
    let text: string | undefined;
    try {
      switch (body.mode) {
        case 'one':
          text = JSON.stringify(value);
          break;
        case 'list':
          text = JSON.stringify(value, body.replacer, space);
          break;
        case 'space':
          text = JSON.stringify(value, null, space);
          break;
        case 'helper':
          text = JSON.stringify(value, hideSecrets, space);
          break;
        default:
          text = JSON.stringify(
            value,
            (key, v) => {
              calls.push([key, typeof v, Array.isArray(v)]);
              return this.replace(body.rule ?? '', key, v);
            },
            space,
          );
      }
    } catch (e) {
      return { error: e instanceof TypeError, calls };
    }
    return { text: text === undefined ? '#u' : text, calls };
  }

  @Post('json/parse')
  parse(@Body() body: { text: any }) {
    try {
      const value = JSON.parse(body.text);
      const negativeZero = value === 0 && 1 / value < 0;
      return { value, type: typeof value, negativeZero, keys: value !== null && typeof value === 'object' ? Object.keys(value) : [] };
    } catch (e) {
      return { error: e instanceof SyntaxError ? e.message : 'other' };
    }
  }
}
