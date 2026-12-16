import { Body, Controller, Delete, Get, HttpCode, Param, ParseIntPipe, Patch, Post, Put } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { In, type Repository } from 'typeorm';
import { Note } from './note.entity.js';
import { type NoteInput, NotesService } from './notes.service.js';

@Controller('notes')
export class NotesController {
  constructor(
    private readonly service: NotesService,
    @InjectRepository(Note) private readonly notes: Repository<Note>,
  ) {}

  @Get()
  all() {
    return this.notes.find({ order: { id: 'ASC' } });
  }

  @Post()
  create(@Body() body: NoteInput) {
    return this.service.create(body);
  }

  @Post('guarded')
  guarded(@Body() body: NoteInput) {
    return this.service.createGuarded(body);
  }

  @Post('made')
  made(@Body() body: NoteInput) {
    const note = this.notes.create(body);
    return { note, isNote: note instanceof Note, keys: Object.keys(note) };
  }

  @Post('same')
  async same(@Body() body: NoteInput) {
    const note = this.notes.create(body);
    const saved = await this.notes.save(note);
    return { same: saved === note, id: saved.id, votes: saved.votes, open: saved.open, body: saved.body };
  }

  @Post('plain')
  async plain(@Body() body: NoteInput) {
    const saved = await this.notes.save({ title: body.title, votes: body.votes });
    return { id: saved.id, keys: Object.keys(saved), votes: saved.votes };
  }

  @Post('insert')
  async insert(@Body() body: NoteInput) {
    const result = await this.notes.insert({ title: body.title, open: body.open });
    return { identifiers: result.identifiers, raw: result.raw.length, keys: Object.keys(result) };
  }

  @Patch(':id')
  update(@Param('id', ParseIntPipe) id: number, @Body() body: NoteInput) {
    return this.service.update(id, body);
  }

  @Put(':id/vote')
  vote(@Param('id', ParseIntPipe) id: number) {
    return this.service.vote(id);
  }

  @Patch(':id/title')
  async title(@Param('id', ParseIntPipe) id: number, @Body() body: NoteInput) {
    const result = await this.notes.update(id, { title: body.title });
    return { affected: result.affected, raw: result.raw, generated: result.generatedMaps };
  }

  @Post('close')
  async close() {
    const result = await this.notes.update({ open: true, votes: 0 }, { open: false });
    return { affected: result.affected };
  }

  @Post('reopen')
  async reopen() {
    const result = await this.notes.update({ id: In([1, 2]) }, { open: true, body: null });
    return { affected: result.affected };
  }

  @Delete(':id')
  @HttpCode(204)
  async remove(@Param('id', ParseIntPipe) id: number) {
    await this.service.remove(id);
  }

  @Post('purge')
  async purge() {
    const result = await this.notes.delete({ open: false, votes: 0 });
    return { affected: result.affected, raw: result.raw };
  }

  @Post('purge-ids')
  async purgeIds() {
    const result = await this.notes.delete([7, 8]);
    return result;
  }
}
