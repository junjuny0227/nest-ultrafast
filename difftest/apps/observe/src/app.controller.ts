import { Body, CanActivate, Controller, Get, Injectable, Param, ParseIntPipe, Post, Query, UseGuards } from '@nestjs/common';

@Injectable()
class DenyGuard implements CanActivate {
  canActivate(): boolean {
    return false;
  }
}

@Controller()
export class AppController {
  @Get()
  hello(): string {
    return 'Hello World!';
  }

  // A TypeError: Nest's ExceptionsHandler logs it.
  @Get('boom')
  boom(@Query('missing') missing: any): number {
    return missing.length;
  }

  @Get('items/:id')
  item(@Param('id', ParseIntPipe) id: number) {
    return { id };
  }

  @Get('later')
  async later(@Query('missing') missing: any): Promise<number> {
    await new Promise((resolve) => setTimeout(resolve, 20));
    return missing.length;
  }

  @UseGuards(DenyGuard)
  @Get('guarded')
  guarded(): string {
    return 'never';
  }

  @Post('echo')
  echo(@Body() body: unknown) {
    return body;
  }
}
