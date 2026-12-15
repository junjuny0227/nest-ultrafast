import { Injectable, OnApplicationShutdown, OnModuleInit } from '@nestjs/common';
import { InjectDataSource } from '@nestjs/typeorm';
import { DataSource } from 'typeorm';

@Injectable()
export class NotesService implements OnModuleInit, OnApplicationShutdown {
  private started = 0;

  constructor(@InjectDataSource() private readonly dataSource: DataSource) {}

  async onModuleInit() {
    const rows = await this.dataSource.query('SELECT count(*)::int AS n FROM note');
    this.started = rows[0].n;
    await this.dataSource.query('INSERT INTO note (body) VALUES ($1)', ['started']);
  }

  async onApplicationShutdown(signal?: string) {
    await this.dataSource.query('INSERT INTO note (body) VALUES ($1)', [`stopped by ${signal}`]);
  }

  all() {
    return this.dataSource.query('SELECT id, body FROM note ORDER BY id');
  }

  async add(body: string) {
    const rows = await this.dataSource.query('INSERT INTO note (body) VALUES ($1) RETURNING id', [body]);
    return { id: rows[0].id, before: this.started };
  }
}
