import { Injectable } from '@nestjs/common';
import { Color, LEVELS, Level } from './constants';
import { clamp } from './helpers';

const LOCAL_TABLE = { k: 0, first: LEVELS[0] };

function local(n: number) {
  return { n, clamped: clamp(n), color: Color.Green };
}

@Injectable()
export class ScopeService {
  levels() {
    return { table: LOCAL_TABLE, local: local(7), high: Level.High, levels: LEVELS };
  }
}
