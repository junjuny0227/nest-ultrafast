import { ConflictException, Injectable, NotFoundException } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { type Repository } from 'typeorm';
import { Note } from './note.entity.js';

export interface NoteInput {
  id?: number;
  title?: string;
  body?: string | null;
  votes?: number;
  open?: boolean;
  price?: string | null;
  slug?: string | null;
  folderCode?: string | null;
  meta?: Record<string, unknown> | null;
}

@Injectable()
export class NotesService {
  constructor(@InjectRepository(Note) private readonly notes: Repository<Note>) {}

  // pwa-rss-reader: save(create(data))
  async create(data: NoteInput) {
    return await this.notes.save(this.notes.create(data));
  }

  // pwa-rss-reader: save({ ...entity, ...data })
  async update(id: number, data: NoteInput) {
    const note = await this.notes.findOneByOrFail({ id });
    return await this.notes.save({ ...note, ...data });
  }

  async vote(id: number) {
    const note = await this.notes.findOneBy({ id });
    if (note === null) throw new NotFoundException(`note ${id}`);
    note.votes = note.votes + 1;
    const saved = await this.notes.save(note);
    return { same: saved === note, votes: saved.votes, title: saved.title };
  }

  async createGuarded(data: NoteInput) {
    try {
      return await this.notes.save(this.notes.create(data));
    } catch {
      throw new ConflictException('a note with this slug exists');
    }
  }

  async remove(id: number) {
    const { affected } = await this.notes.delete(id);
    if (!affected) throw new NotFoundException('Note not found.');
  }
}
