import { BadRequestException, Body, Controller, Post, UploadedFile, UploadedFiles, UseInterceptors } from '@nestjs/common';
import { FileFieldsInterceptor, FileInterceptor, FilesInterceptor } from '@nestjs/platform-express';
import { describe } from '../describe';

@Controller('uploads')
export class UploadsController {
  @Post('one')
  @UseInterceptors(FileInterceptor('file'))
  one(@UploadedFile() file: Express.Multer.File, @Body() body: Record<string, unknown>) {
    return { body, file: describe(file) };
  }

  @Post('two')
  @UseInterceptors(FilesInterceptor('files', 2))
  two(@UploadedFiles() files: Express.Multer.File[]) {
    return files.map((file) => describe(file));
  }

  // e-invoice-eu's form: named fields, one with no maxCount.
  @Post('fields')
  @UseInterceptors(
    FileFieldsInterceptor([
      { name: 'invoice', maxCount: 1 },
      { name: 'attachment' },
    ]),
  )
  fields(
    @UploadedFiles()
    files: { invoice?: Express.Multer.File[]; attachment?: Express.Multer.File[] },
    @Body() body: { lang?: string; attachmentID?: string[] },
  ) {
    const invoice = files.invoice?.[0];
    if (!invoice) throw new BadRequestException('No invoice file uploaded');
    let ids = body.attachmentID || [];
    if (typeof ids !== 'object') ids = [ids];
    return {
      keys: Object.keys(files),
      invoice: describe(invoice),
      attachments: (files.attachment ?? []).map((file, i) => ({ id: ids[i], name: file.originalname, size: file.size })),
      lang: body.lang,
    };
  }

  // The interceptor's own limits over the module's.
  @Post('small')
  @UseInterceptors(FileInterceptor('file', { limits: { fileSize: 4, fields: undefined } }))
  small(@UploadedFile() file: Express.Multer.File, @Body() body: Record<string, unknown>) {
    return { body, file: describe(file) };
  }

  @Post('paths')
  @UseInterceptors(FilesInterceptor('files', undefined, { preservePath: true, limits: { fileSize: 1024 * 1024 } }))
  paths(@UploadedFiles() files: Express.Multer.File[]) {
    return files.map((file) => file.originalname);
  }

  @Post('utf8')
  @UseInterceptors(FileInterceptor('file', { defParamCharset: 'utf8' }))
  utf8(@UploadedFile() file: Express.Multer.File) {
    return describe(file);
  }
}
