import { Module } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { TypeOrmModule } from '@nestjs/typeorm';
import { Folder } from './folder.entity.js';
import { Note } from './note.entity.js';
import { FoldersController } from './folders.controller.js';
import { NotesController } from './notes.controller.js';
import { NotesService } from './notes.service.js';

@Module({
  imports: [
    ConfigModule.forRoot(),
    TypeOrmModule.forRootAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: (config: ConfigService) => ({
        type: 'postgres',
        url: config.getOrThrow<string>('DATABASE_URL'),
        entities: [Note, Folder],
        synchronize: false,
      }),
    }),
    TypeOrmModule.forFeature([Note, Folder]),
  ],
  controllers: [NotesController, FoldersController],
  providers: [NotesService],
})
export class AppModule {}
