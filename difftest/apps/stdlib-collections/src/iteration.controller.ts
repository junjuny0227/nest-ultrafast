import { Body, Controller, Post } from '@nestjs/common';

/**
 * Live iteration: while a `Map` or `Set` is iterated, the script's steps run when their
 * trigger value is visited (each step once): `['add', v]`, `['delete', v]`, `['clear']`.
 * What is visited, in order, is the answer.
 */
@Controller('iterate')
export class IterationController {
  private apply(m: Map<any, any>, s: Set<any>, script: any[][], used: Set<number>, visited: any[], v: any) {
    visited.push(v);
    let i = -1;
    for (const step of script) {
      i++;
      if (used.has(i) || step[0] !== v || visited.length > 40) continue;
      used.add(i);
      if (step[1] === 'add') {
        m.set(step[2], step[2]);
        s.add(step[2]);
      } else if (step[1] === 'delete') {
        m.delete(step[2]);
        s.delete(step[2]);
      } else {
        m.clear();
        s.clear();
      }
    }
  }

  @Post('live')
  live(@Body() body: { kind: string; form: string; init: any[]; script: any[][] }) {
    const m = new Map<any, any>(body.init.map((v): [any, any] => [v, v]));
    const s = new Set<any>(body.init);
    const used = new Set<number>();
    const visited: any[] = [];
    const extra: any[] = [];
    const visit = (v: any) => this.apply(m, s, body.script, used, visited, v);
    const isMap = body.kind === 'map';
    switch (body.form) {
      case 'forOf':
        if (isMap) {
          for (const [k, v] of m) {
            visit(k);
            extra.push(k === v);
          }
        } else {
          for (const v of s) visit(v);
        }
        break;
      case 'keys':
        for (const k of isMap ? m.keys() : s.keys()) visit(k);
        break;
      case 'values':
        for (const v of isMap ? m.values() : s.values()) visit(v);
        break;
      case 'entries':
        if (isMap) {
          for (const e of m.entries()) visit(e[0]);
        } else {
          for (const [a] of s.entries()) visit(a);
        }
        break;
      case 'forEach':
        if (isMap) {
          m.forEach((v, k, c) => {
            visit(k);
            extra.push(c === m);
          });
        } else {
          s.forEach((v, k, c) => {
            visit(v);
            extra.push(v === k && c === s);
          });
        }
        break;
      case 'from':
        extra.push(Array.from(isMap ? m.keys() : s, (v, i) => {
          visit(v);
          return i;
        }));
        break;
      default:
        // A spread takes everything at once: the script runs after.
        for (const v of [...(isMap ? m.keys() : s)]) visit(v);
    }
    return { visited, extra, after: isMap ? [...m.keys()] : [...s], size: isMap ? m.size : s.size };
  }

  /**
   * One iterator, used step by step: `next`, `spread`, `pattern` (`[a, , b]`), `rest`
   * (`[x, ...rest]`), `from`, `first` (a `for...of` that breaks), `default` (`[a = 'd']`),
   * with the collection changed between steps (`['add', v]`, `['delete', v]`, `['clear']`).
   */
  @Post('steps')
  steps(@Body() body: { kind: string; which: string; init: any[]; steps: any[] }) {
    const m = new Map<any, any>(body.init.map((v, i): [any, any] => [v, i]));
    const s = new Set<any>(body.init);
    const isMap = body.kind === 'map';
    let it: MapIterator<any> | SetIterator<any>;
    if (body.which === 'keys') it = isMap ? m.keys() : s.keys();
    else if (body.which === 'entries') it = isMap ? m.entries() : s.entries();
    else it = isMap ? m.values() : s.values();
    const out: any[] = [];
    for (const step of body.steps) {
      if (step === 'next') {
        const r = it.next();
        out.push([r.value === undefined ? '#u' : r.value, r.done]);
      } else if (step === 'spread') {
        out.push([...it]);
      } else if (step === 'pattern') {
        const [a, , b] = it;
        out.push([a === undefined ? '#u' : a, b === undefined ? '#u' : b]);
      } else if (step === 'rest') {
        const [x, ...rest] = it;
        out.push([x === undefined ? '#u' : x, rest]);
      } else if (step === 'from') {
        out.push(Array.from(it));
      } else if (step === 'first') {
        for (const v of it) {
          out.push(v);
          break;
        }
      } else if (step === 'default') {
        const [a = 'd'] = it;
        out.push(a);
      } else if (step[0] === 'add') {
        m.set(step[1], -1);
        s.add(step[1]);
      } else if (step[0] === 'delete') {
        m.delete(step[1]);
        s.delete(step[1]);
      } else {
        m.clear();
        s.clear();
      }
    }
    return out;
  }
}
