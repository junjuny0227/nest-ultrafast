import { Controller, Delete, Get, HttpCode, NotFoundException, Param, ParseIntPipe } from '@nestjs/common';

@Controller('users')
export class UsersController {
  // Declared before `:id`, so `/users/me` never reaches `findOne`.
  @Get('me')
  me() {
    return { id: 0, name: 'me' };
  }

  @Get(':id')
  findOne(@Param('id') id: string) {
    return id;
  }

  @Get(':id/posts/:postId')
  post(@Param() params: Record<string, string>, @Param('postId', ParseIntPipe) postId: number) {
    return { params, postId, next: postId + 1 };
  }

  @Get(':id/length')
  length(@Param('id') id: string) {
    return { id, length: id.length };
  }

  @Delete(':id')
  @HttpCode(204)
  remove(@Param('id', new ParseIntPipe()) id: number) {
    if (id === 0) {
      throw new NotFoundException(`User ${id} not found`);
    }
    return { removed: id };
  }
}
