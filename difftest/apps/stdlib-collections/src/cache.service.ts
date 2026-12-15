import { Injectable } from '@nestjs/common';

/** Module state: shared by every request, like a cache in a real service. */
const registry = new Map<string, number>();

@Injectable()
export class CacheService {
  private readonly hits = new Map<string, number>();
  private readonly tags = new Set<string>();

  hit(key: string, tag: string) {
    this.hits.set(key, (this.hits.get(key) ?? 0) + 1);
    const before = this.tags.size;
    this.tags.add(tag);
    registry.set(`${key}:${tag}`, registry.size);
    return {
      count: this.hits.get(key),
      newTag: this.tags.size > before,
      keys: [...this.hits.keys()],
      tags: Array.from(this.tags),
      registry: [...registry],
    };
  }

  forget(key: string) {
    const removed = this.hits.delete(key);
    if (this.hits.size === 0) this.tags.clear();
    return { removed, has: this.hits.has(key), left: [...this.hits.entries()], tags: [...this.tags.values()] };
  }

  total(counts: ReadonlyMap<string, number>) {
    let sum = 0;
    for (const [, count] of counts) sum += count;
    return sum;
  }

  report() {
    return { total: this.total(this.hits), size: this.hits.size };
  }
}
