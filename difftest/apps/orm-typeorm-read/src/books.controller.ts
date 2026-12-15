import { Controller, Get, Param, ParseIntPipe } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Between, In, type Repository } from 'typeorm';
import { Book } from './book.entity.js';

@Controller('books')
export class BooksController {
  constructor(@InjectRepository(Book) private readonly books: Repository<Book>) {}

  @Get()
  all() {
    return this.books.find({ order: { title: 'ASC' } });
  }

  @Get('by-author/:id')
  byAuthor(@Param('id', ParseIntPipe) id: number) {
    return this.books.find({ where: { authorId: id }, order: { published: 'DESC' } });
  }

  @Get('cheap')
  cheap() {
    return this.books.find({ where: { price: Between('1.00', '10.00') }, order: { price: 'ASC' } });
  }

  @Get('pick')
  pick() {
    return this.books.findBy({ authorId: In([1, 3]) });
  }

  @Get('first')
  async first() {
    const book = await this.books.findOne({ where: { authorId: 1 }, order: { title: 'DESC' } });
    return { title: book?.title, price: book?.price, copies: book?.copies, meta: book?.meta };
  }
}
