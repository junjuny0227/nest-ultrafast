import { Body, CanActivate, Controller, Get, HttpCode, HttpException, Injectable, MessageEvent, Post, Query, Sse, UseGuards, UploadedFile, UseInterceptors } from '@nestjs/common';
import { FileInterceptor } from '@nestjs/platform-express';
import { filter, interval, map, Observable } from 'rxjs';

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

  @Get('slow')
  async slow(@Query('row') row: string): Promise<string> {
    ran(row, 'begins');
    await new Promise((resolve) => setTimeout(resolve, 600));
    return ran(row, 'ends');
  }

  @Post('slow')
  async slowBody(@Query('row') row: string, @Body() body: any): Promise<string> {
    ran(row, body);
    await new Promise((resolve) => setTimeout(resolve, 600));
    return ran(row, 'ends');
  }

  @Post('slow-any')
  async slowAny(@Query('row') row: string): Promise<string> {
    ran(row, 'begins');
    await new Promise((resolve) => setTimeout(resolve, 600));
    return ran(row, 'ends');
  }

  // One event, then nothing, and no end.
  @Sse('stream')
  stream(@Query('row') row: string): Observable<MessageEvent> {
    ran(row, 'stream');
    return interval(100).pipe(
      filter((i) => i === 0),
      map(() => ({ data: 'one' })),
    );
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

  @UseInterceptors(FileInterceptor('file', { limits: { fileSize: 1000 } }))
  @Post('upload')
  upload(@Query('row') row: string, @UploadedFile() file: any, @Body() body: any): string {
    return ran(row, { size: file?.size, body });
  }

  @UseGuards(Closed)
  @UseInterceptors(FileInterceptor('file'))
  @Post('upload-guarded')
  uploadGuarded(@Query('row') row: string): string {
    return ran(row, null);
  }

  @HttpCode(203)
  @Get('reason/203')
  reason203(): string {
    return 'reason';
  }

  @HttpCode(218)
  @Get('reason/218')
  reason218(): string {
    return 'reason';
  }

  @HttpCode(299)
  @Get('reason/299')
  reason299(): string {
    return 'reason';
  }

  @HttpCode(413)
  @Get('reason/413')
  reason413(): string {
    return 'reason';
  }

  @HttpCode(418)
  @Get('reason/418')
  reason418(): string {
    return 'reason';
  }

  @HttpCode(425)
  @Get('reason/425')
  reason425(): string {
    return 'reason';
  }

  @HttpCode(499)
  @Get('reason/499')
  reason499(): string {
    return 'reason';
  }

  @HttpCode(509)
  @Get('reason/509')
  reason509(): string {
    return 'reason';
  }
}
