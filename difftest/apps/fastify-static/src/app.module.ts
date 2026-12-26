import { Controller, Get, Module, Param, Post } from '@nestjs/common';

@Controller()
class RoutesController {
  @Get()
  root() {
    return 'root';
  }

  @Get('public/route')
  route() {
    return 'from the route';
  }

  @Get('public/a.txt/:id')
  under(@Param('id') id: string) {
    return `under ${id}`;
  }

  @Post('public/a.txt')
  post() {
    return 'posted';
  }

  // Hides every file of one segment under `/files/`.
  @Get('files/:name')
  name(@Param('name') name: string) {
    return `name ${name}`;
  }
}

@Module({ controllers: [RoutesController] })
export class AppModule {}
