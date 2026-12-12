import { Injectable, NotFoundException } from '@nestjs/common';
import { CreateItemDto, Item } from './item.dto';

@Injectable()
export class ItemsService {
  private items: Item[] = [{ id: 1, name: 'apple', qty: 3 }];
  private nextId = 2;

  findAll(): Item[] {
    return this.items;
  }

  create(dto: CreateItemDto) {
    const item = { id: this.nextId++, ...dto };
    this.items.push(item);
    return item;
  }

  findOne(id: number) {
    const item = this.items.find((i) => i.id === id);
    if (!item) {
      throw new NotFoundException(`Item ${id} not found`);
    }
    return item;
  }

  remove(id: number) {
    const index = this.items.findIndex((i) => i.id === id);
    if (index < 0) {
      throw new NotFoundException(`Item ${id} not found`);
    }
    this.items = this.items.filter((i) => i.id !== id);
  }
}
