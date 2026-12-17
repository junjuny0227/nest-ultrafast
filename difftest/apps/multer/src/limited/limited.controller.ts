import { Body, Controller, Post, UploadedFiles, UseInterceptors } from '@nestjs/common';
import { AnyFilesInterceptor } from '@nestjs/platform-express';

@Controller('limited')
export class LimitedController {
  @Post()
  @UseInterceptors(AnyFilesInterceptor())
  upload(@UploadedFiles() files: Express.Multer.File[], @Body() body: Record<string, unknown>) {
    return { files: files.map((f) => `${f.fieldname}:${f.originalname}:${f.size}`), body };
  }
}
