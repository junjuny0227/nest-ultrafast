import { Injectable } from '@nestjs/common';
import { CatColor } from './cat-color.enum';
import { CreateCatDto } from './dto/create-cat.dto';
import { Cat } from './entities/cat.entity';

@Injectable()
export class CatsService {
  private readonly cats: Cat[] = [{ id: 1, name: 'Tom', age: 3, color: CatColor.Black }];

  create(dto: CreateCatDto): Cat {
    const cat = { id: this.cats.length + 1, name: dto.name, age: dto.age, color: dto.color ?? CatColor.Tabby };
    this.cats.push(cat);
    return cat;
  }

  findAll(): Cat[] {
    return this.cats;
  }

  findOne(id: number): Cat | undefined {
    return this.cats.find((cat) => cat.id === id);
  }
}
