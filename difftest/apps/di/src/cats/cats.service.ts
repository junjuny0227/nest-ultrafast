import { BadRequestException, ConflictException, Injectable, NotFoundException, OnModuleInit } from '@nestjs/common';
import { LoggerService } from '../core/logger.service';
import { Cat } from './cat';

@Injectable()
export class CatsService implements OnModuleInit {
  private cats: Cat[] = [];
  private nextId = 1;

  constructor(private readonly logger: LoggerService) {}

  onModuleInit() {
    this.create({ name: 'Tom', age: 3, breed: 'Siamese' });
    this.logger.log('cats seeded');
  }

  create(input: { name?: unknown; age?: unknown; breed?: unknown }) {
    if (!input.name) {
      throw new BadRequestException('name is required');
    }
    if (this.cats.find((cat) => cat.name === input.name)) {
      throw new ConflictException(`${String(input.name)} already exists`);
    }
    const cat = { id: this.nextId++, tags: [], ...input } as Cat;
    this.cats.push(cat);
    this.logger.log(`created ${cat.name}`);
    return cat;
  }

  findAll() {
    return this.cats;
  }

  async findAllAsync() {
    return this.cats.map((cat) => cat.name);
  }

  olderThan(age: number) {
    return this.cats.filter((cat) => cat.age > age);
  }

  findOne(id: number) {
    const cat = this.cats.find((c) => c.id === id);
    if (!cat) {
      throw new NotFoundException(`Cat ${id} not found`);
    }
    return cat;
  }

  update(id: number, changes: { name?: string; age?: number }) {
    const cat = this.findOne(id);
    cat.name = changes.name ?? cat.name;
    cat.age = changes.age ?? cat.age;
    return cat;
  }

  tag(id: number, tag: string) {
    const cat = this.findOne(id);
    const size = cat.tags.push(tag);
    return { id, tags: cat.tags, size };
  }

  remove(id: number) {
    const before = this.cats.length;
    this.cats = this.cats.filter((cat) => cat.id !== id);
    if (this.cats.length === before) {
      throw new NotFoundException(`Cat ${id} not found`);
    }
    this.logger.log(`removed ${id}`);
  }

  count() {
    return this.cats.length;
  }

  indexOf(name: string) {
    return this.cats.findIndex((cat) => cat.name === name);
  }

  describe(id: number) {
    const cat = this.findOne(id);
    let text = cat.name;
    if (cat.breed) {
      text = text + ' the ' + cat.breed;
    }
    text += `, ${cat.age} years`;
    return text;
  }
}
