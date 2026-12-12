import { Controller, Delete, Get, Param, Post } from '@nestjs/common';

/** `{ path: 'status/:code', method: RequestMethod.GET }`: only the GET route is excluded. */
@Controller('status')
export class StatusController {
  @Get(':code')
  get(@Param('code') code: string) {
    return { code, method: 'GET' };
  }

  @Post(':code')
  post(@Param('code') code: string) {
    return { code, method: 'POST' };
  }

  @Delete(':code')
  remove(@Param('code') code: string) {
    return { code, method: 'DELETE' };
  }
}
