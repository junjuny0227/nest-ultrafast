import { Module } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { TypeOrmModule } from '@nestjs/typeorm';
import { Author } from './author.entity.js';
import { Book } from './book.entity.js';
import { BookTag } from './book-tag.entity.js';
import { AuthorsController } from './authors.controller.js';
import { BooksController } from './books.controller.js';
import { EdgeController } from './edge.controller.js';
import { LibraryModule } from './library.module.js';

@Module({
  imports: [
    ConfigModule.forRoot(),
    TypeOrmModule.forRootAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: (config: ConfigService) => ({
        type: 'postgres',
        url: config.getOrThrow<string>('DATABASE_URL'),
        entities: [Author, Book, BookTag],
        synchronize: false,
      }),
    }),
    TypeOrmModule.forFeature([Author, Book, BookTag]),
    LibraryModule,
  ],
  controllers: [AuthorsController, BooksController, EdgeController],
})
export class AppModule {}
