import { Injectable, NotFoundException } from '@nestjs/common';
import { Cat } from './cat.entity';
import { Color, Level } from './color.enum';

@Injectable()
export class CatsService {
  private cats: Cat[] = [new Cat(1, 'Tom', Color.Black, Level.High), new Cat(2, 'Mia', Color.White, Level.Low)];
  private next = 3;

  list(limit: number) {
    return this.cats.filter((c) => c.id <= limit);
  }

  find(id: number) {
    const cat = this.cats.find((c) => c.id === id);
    if (!cat) throw new NotFoundException(`cat ${id} not found`);
    return cat;
  }

  add(name: string, color: Color) {
    const cat = new Cat(this.next, name, color, Level.Low);
    this.next = this.next + 1;
    this.cats.push(cat);
    return cat;
  }

  rename(id: number, name: string) {
    const cat = this.find(id);
    cat.name = name;
    return cat;
  }

  remove(id: number) {
    this.find(id);
    this.cats = this.cats.filter((c) => c.id !== id);
  }
}
