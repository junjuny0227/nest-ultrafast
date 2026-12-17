import { Body, Controller, Post, Req, UploadedFile, UploadedFiles, UseInterceptors } from '@nestjs/common';
import { AnyFilesInterceptor, FileInterceptor, NoFilesInterceptor } from '@nestjs/platform-express';
import type { Request } from 'express';
import { memoryStorage } from 'multer';
import { describe } from './describe';

@Controller('defaults')
export class DefaultsController {
  @Post('single')
  @UseInterceptors(FileInterceptor('file'))
  single(@UploadedFile() file: Express.Multer.File, @Body() body: Record<string, unknown>) {
    return { body, file: describe(file) };
  }

  // The body exactly as multer and append-field built it.
  @Post('fields')
  @UseInterceptors(NoFilesInterceptor())
  fields(@Body() body: Record<string, unknown>) {
    return body;
  }

  @Post('any')
  @UseInterceptors(AnyFilesInterceptor())
  any(@UploadedFiles() files: Express.Multer.File[], @Body() body: Record<string, unknown>) {
    return { count: files.length, files: files.map((f) => describe(f)), body };
  }

  // The raw file object as JSON: the Buffer is `{ type: 'Buffer', data: [...] }`.
  @Post('raw')
  @UseInterceptors(FileInterceptor('file'))
  raw(@UploadedFile() file: Express.Multer.File) {
    return file;
  }

  // multer's default storage, written out.
  @Post('memory')
  @UseInterceptors(FileInterceptor('file', { storage: memoryStorage() }))
  memory(@UploadedFile() file: Express.Multer.File) {
    return describe(file);
  }

  // Without an interceptor nothing parses the multipart body.
  @Post('none')
  none(@UploadedFile() file: Express.Multer.File, @UploadedFiles() files: Express.Multer.File[], @Body() body: unknown) {
    return { file: String(file), files: String(files), body: String(body) };
  }

  // What the request object holds after multer.
  @Post('request')
  @UseInterceptors(FileInterceptor('file'))
  request(@Req() req: Request) {
    return { file: describe(req.file), files: String(req.files), body: req.body };
  }
}
