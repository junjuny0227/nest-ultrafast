import { Controller, FileTypeValidator, MaxFileSizeValidator, ParseFilePipe, ParseFilePipeBuilder, Post, UploadedFile, UploadedFiles, UseInterceptors } from '@nestjs/common';
import { FileFieldsInterceptor, FileInterceptor, FilesInterceptor } from '@nestjs/platform-express';

const summary = (file: Express.Multer.File | undefined) => (file ? `${file.fieldname}:${file.originalname}:${file.mimetype}:${file.size}` : String(file));

const IMAGE = /^image\//;

// FileTypeValidator without skipMagicNumbersValidation: the type file-type detects from
// the file's bytes is matched, with fallbackToMimetype and overrideMimeType.
@Controller('detect')
export class DetectController {
  @Post('png')
  @UseInterceptors(FileInterceptor('file'))
  png(@UploadedFile(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: 'image/png' })] })) file: Express.Multer.File) {
    return summary(file);
  }

  @Post('fallback')
  @UseInterceptors(FileInterceptor('file'))
  fallback(@UploadedFile(new ParseFilePipeBuilder().addFileTypeValidator({ fileType: 'text/plain', fallbackToMimetype: true }).build()) file: Express.Multer.File) {
    return summary(file);
  }

  @Post('no-fallback')
  @UseInterceptors(FileInterceptor('file'))
  noFallback(@UploadedFile(new ParseFilePipeBuilder().addFileTypeValidator({ fileType: 'text/plain', fallbackToMimetype: false, overrideMimeType: false }).build()) file: Express.Multer.File) {
    return summary(file);
  }

  // With skipMagicNumbersValidation, fallbackToMimetype adds nothing to the message.
  @Post('skip-fallback')
  @UseInterceptors(FileInterceptor('file'))
  skipFallback(
    @UploadedFile(new ParseFilePipeBuilder().addFileTypeValidator({ fileType: 'png', skipMagicNumbersValidation: true, fallbackToMimetype: true }).build())
    file: Express.Multer.File,
  ) {
    return summary(file);
  }

  @Post('override')
  @UseInterceptors(FileInterceptor('file'))
  override(@UploadedFile(new ParseFilePipeBuilder().addFileTypeValidator({ fileType: 'image', overrideMimeType: true, fallbackToMimetype: true }).build()) file: Express.Multer.File) {
    return summary(file);
  }

  // The second validator reads the type the first one set.
  @Post('override-then-client')
  @UseInterceptors(FileInterceptor('file'))
  overrideThenClient(
    @UploadedFile(
      new ParseFilePipe({
        validators: [
          new FileTypeValidator({ fileType: 'image', overrideMimeType: true }),
          new FileTypeValidator({ fileType: 'image/png', skipMagicNumbersValidation: true }),
        ],
      }),
    )
    file: Express.Multer.File,
  ) {
    return summary(file);
  }

  @Post('message')
  @UseInterceptors(FileInterceptor('file'))
  message(@UploadedFile(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: 'png', errorMessage: 'png only' })], errorHttpStatusCode: 415 })) file: Express.Multer.File) {
    return summary(file);
  }

  @Post('regexp')
  @UseInterceptors(FileInterceptor('file'))
  regexp(@UploadedFile(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: IMAGE })] })) file: Express.Multer.File) {
    return summary(file);
  }

  @Post('regexp-end')
  @UseInterceptors(FileInterceptor('file'))
  regexpEnd(@UploadedFile(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: /png$|^text\/plain/, fallbackToMimetype: true })] })) file: Express.Multer.File) {
    return summary(file);
  }

  // Each file of the array, the size first: the first that fails answers.
  @Post('many')
  @UseInterceptors(FilesInterceptor('files'))
  many(
    @UploadedFiles(new ParseFilePipe({ validators: [new MaxFileSizeValidator({ maxSize: 100 }), new FileTypeValidator({ fileType: 'image/png|image/jpeg', overrideMimeType: true })] }))
    files: Express.Multer.File[],
  ) {
    return files.map((file) => summary(file));
  }

  // Files by field: before @nestjs/common 12.7.0 the object is one file without a `mimetype`.
  @Post('by-field')
  @UseInterceptors(FileFieldsInterceptor([{ name: 'a' }, { name: 'b' }]))
  byField(@UploadedFiles(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: 'png' })] })) files: Record<string, Express.Multer.File[]>) {
    return Object.keys(files);
  }
}
