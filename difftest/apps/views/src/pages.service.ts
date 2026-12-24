import { Injectable } from '@nestjs/common';

export class Page {
  title = 'Kept';
  visits = 0;
  tags = ['a', 'b'];
  slug: string;

  constructor(slug: string) {
    this.slug = slug;
  }
}

@Injectable()
export class PagesService {
  private readonly page = new Page('kept');

  /** One object for every request, as a cached view model is. */
  kept(): Page {
    this.page.visits += 1;
    return this.page;
  }

  current(): Page {
    return this.page;
  }

  async load(id: string) {
    await Promise.resolve();
    return { id, items: [{ name: 'one', price: 1.5 }, { name: 'two <b>', price: 0 }], owner: null };
  }
}
