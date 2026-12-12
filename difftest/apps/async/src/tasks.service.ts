import { BadRequestException, HttpException, Injectable, NotFoundException } from '@nestjs/common';
import { Task } from './task';

@Injectable()
export class TasksService {
  private tasks: Task[] = [];
  private nextId = 1;

  async create(title: unknown) {
    await this.validate(title);
    const task: Task = { id: this.nextId++, title: String(title), done: false };
    this.tasks.push(task);
    console.log('created task', task);
    return task;
  }

  // Throws before its first await: still a rejection of its promise.
  async validate(title: unknown) {
    if (!title) {
      throw new BadRequestException('title is required');
    }
    await null;
  }

  list(): Promise<Task[]> {
    return Promise.resolve(this.tasks);
  }

  async find(id: number) {
    await null;
    const task = this.tasks.find((t) => t.id === id);
    if (!task) {
      throw new NotFoundException(`Task ${id} not found`);
    }
    return task;
  }

  async complete(id: number) {
    const task = await this.find(id);
    task.done = true;
    return task;
  }

  async remove(id: number) {
    await this.find(id);
    this.tasks = this.tasks.filter((t) => t.id !== id);
  }

  async slowValue(n: number) {
    await null;
    await null;
    return n * 2;
  }

  async failing() {
    await null;
    throw new HttpException('short and stout', 418);
  }

  async broken() {
    await Promise.resolve();
    const missing: any = undefined;
    return missing.value;
  }

  // A chain of async methods that return each other's promises.
  async deep(n: number) {
    return this.deeper(n + 1);
  }

  async deeper(n: number) {
    return this.deepest(n + 1);
  }

  async deepest(n: number) {
    await null;
    return { n, title: `depth ${n}` };
  }
}
