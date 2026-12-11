import { Controller, Delete, Patch, Post, Put } from '@nestjs/common';

@Controller('/items/')
export class ItemsController {
  @Post()
  create() {
    return 'created';
  }

  @Put('/one/')
  replace() {
    return { replaced: true };
  }

  @Patch('one')
  update() {
    return [1, -2, 3.25];
  }

  @Delete()
  remove() {
    return { removed: true };
  }
}
