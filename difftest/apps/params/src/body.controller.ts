import { Body, Controller, Param, ParseIntPipe, Post, Put } from '@nestjs/common';

@Controller('body')
export class BodyController {
  @Post()
  echo(@Body() body: unknown) {
    return body;
  }

  @Post('name')
  name(@Body('name') name: unknown, @Body('missing') missing: unknown) {
    return { name, missing, kind: `${name}` };
  }

  @Put(':id')
  update(@Param('id', ParseIntPipe) id: number, @Body() body: any) {
    const title = body.title;
    return { id, title, done: body.done === true };
  }

  @Post('text')
  text(@Body('s') s: string) {
    return s;
  }
}
