import { Body, Controller, Delete, Get, HttpCode, Patch, Post, Put } from '@nestjs/common';
import { IsInt, IsOptional, IsString } from 'class-validator';

export class NoteDto {
  @IsString()
  title: string;

  @IsInt()
  @IsOptional()
  stars?: number;
}

/** What Fastify's content-type parsers leave in `request.body`. */
@Controller('body')
export class BodyController {
  @Post()
  @HttpCode(200)
  echo(@Body() body: any) {
    return { type: typeof body, body };
  }

  @Put()
  put(@Body() body: any) {
    return { type: typeof body, body };
  }

  @Patch()
  patch(@Body() body: any) {
    return { type: typeof body, body };
  }

  @Delete()
  remove(@Body() body: any) {
    return { type: typeof body, body };
  }

  @Get()
  read(@Body() body: any) {
    return { type: typeof body, body };
  }

  @Post('key')
  key(@Body('a') a: any) {
    return { type: typeof a, a };
  }

  @Post('dto')
  dto(@Body() note: NoteDto) {
    return note;
  }
}
