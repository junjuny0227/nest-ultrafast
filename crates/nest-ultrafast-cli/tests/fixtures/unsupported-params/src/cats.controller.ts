import { BadRequestException, Controller, Get, Param, ParseIntPipe, ParseUUIDPipe } from '@nestjs/common';
import { AsyncUser, ClientIp, Enhanced, Field } from './decorators';

const STATUS = 400 as const;

@Controller('cats')
export class CatsController {
  @Get('a')
  a(@AsyncUser() user: unknown) {
    return { user };
  }

  @Get('b')
  b(@ClientIp() ip: string) {
    return { ip };
  }

  @Get('c')
  c(@Enhanced() value: unknown) {
    return { value };
  }

  @Get('d')
  d(@Field('constructor') value: unknown) {
    return { value };
  }

  @Get('e')
  e(@Field(42) value: unknown) {
    return { value };
  }

  @Get('f/:id')
  f(@Param('id', new ParseUUIDPipe({ exceptionFactory: (error: string) => new BadRequestException(error) })) id: string) {
    return { id };
  }

  @Get('g/:id')
  g(@Param('id', new ParseIntPipe({ errorHttpStatusCode: STATUS })) id: number) {
    return { id, next: id.toFixed(1) };
  }

  @Get('h')
  h(@Field('name') name: string) {
    return { name };
  }
}
