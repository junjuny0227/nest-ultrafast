import { Body, Controller, Get, Param, Post, Query } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';

/**
 * jsonwebtoken signs plain objects only (lodash's `isPlainObject`), which Fastify's
 * `query`, `params` and form bodies are not.
 */
@Controller('jwt')
export class JwtController {
  constructor(private readonly jwt: JwtService) {}

  @Get('query')
  query(@Query() query: any) {
    return this.jwt.sign(query, { noTimestamp: true });
  }

  @Get('params/:id')
  params(@Param() params: any) {
    return this.jwt.sign(params, { noTimestamp: true });
  }

  @Post('body')
  body(@Body() body: any) {
    return this.jwt.sign(body, { noTimestamp: true });
  }

  @Get('copy')
  copy(@Query() query: any) {
    return this.jwt.sign({ ...query }, { noTimestamp: true });
  }

  @Get('caught')
  caught(@Query() query: any) {
    try {
      return this.jwt.sign(query, { noTimestamp: true });
    } catch (error: any) {
      return { refused: error.message };
    }
  }

  @Get('options')
  options(@Query() query: any) {
    try {
      return this.jwt.sign({ a: 1 }, query);
    } catch (error: any) {
      return { refused: error.message };
    }
  }
}
