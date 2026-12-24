import { Injectable } from '@nestjs/common';

@Injectable()
export class DepthService {
  /** Calls itself once per level: V8's stack is what ends it. */
  levels(value: unknown): number {
    return Array.isArray(value) ? 1 + this.levels(value[0]) : 0;
  }

  endless(value: unknown): number {
    return 1 + this.endless([value]);
  }
}
