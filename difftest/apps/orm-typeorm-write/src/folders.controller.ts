import { Body, Controller, Get, NotFoundException, Param, Post, Put } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { type Repository } from 'typeorm';
import { Folder } from './folder.entity.js';

interface FolderInput {
  code?: string;
  name?: string;
  position?: number;
}

@Controller('folders')
export class FoldersController {
  constructor(@InjectRepository(Folder) private readonly folders: Repository<Folder>) {}

  @Get()
  all() {
    return this.folders.find({ order: { code: 'ASC' } });
  }

  // A primary column that is not generated: save() loads the row first.
  @Post()
  save(@Body() body: FolderInput) {
    return this.folders.save(this.folders.create(body));
  }

  @Put(':code')
  async rename(@Param('code') code: string, @Body() body: FolderInput) {
    const folder = await this.folders.findOneBy({ code });
    if (folder === null) throw new NotFoundException();
    const merged = this.folders.merge(folder, body);
    const saved = await this.folders.save(merged);
    return { same: merged === folder && saved === folder, saved };
  }
}
