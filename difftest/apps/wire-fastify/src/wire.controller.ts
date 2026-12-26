import { Body, CanActivate, Controller, Get, Injectable, Post, Query, UseGuards, HttpException } from '@nestjs/common';

// Each handler writes one line with the row it ran for, so that a handler that ran, and
// the body it got, can be told from one that did not.
function ran(row: string, body: unknown): string {
  const text = JSON.stringify(body) ?? 'undefined';
  console.log(`RAN ${row} ${text.length > 200 ? text.length : text}`);
  return 'ran';
}

@Injectable()
class Closed implements CanActivate {
  canActivate(): boolean {
    return false;
  }
}

@Controller()
export class WireController {
  @Get()
  root(@Query('row') row: string): string {
    return ran(row, null);
  }

  @Post('body')
  body(@Query('row') row: string, @Body() body: any): string {
    return ran(row, body);
  }

  @Post('any')
  any(@Query('row') row: string): string {
    return ran(row, null);
  }

  @UseGuards(Closed)
  @Post('guarded')
  guarded(@Query('row') row: string, @Body() body: any): string {
    return ran(row, body);
  }

  @Post('conflict')
  conflict(@Query('row') row: string): never {
    ran(row, null);
    throw new HttpException('no', 409);
  }
}
