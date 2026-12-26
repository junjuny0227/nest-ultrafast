import { Injectable } from '@nestjs/common';
import { OnEvent } from '@nestjs/event-emitter';

@Injectable()
export class Heard {
  private readonly lines: string[] = [];

  @OnEvent('pet.created')
  created(pet: unknown) {
    this.lines.push(`created ${JSON.stringify(pet)}`);
  }

  @OnEvent('pet.created', { priority: 5, suppressErrors: true })
  async later(pet: { name?: string }) {
    await Promise.resolve();
    this.lines.push(`later ${pet.name}`);
  }

  all() {
    return this.lines;
  }

  @OnEvent('query')
  query(query: Record<string, string>, id: string) {
    this.lines.push(`query ${Object.keys(query).join()} ${id}`);
  }
}
