import {
  Body,
  Controller,
  FileTypeValidator,
  HttpStatus,
  MaxFileSizeValidator,
  ParseFilePipe,
  ParseFilePipeBuilder,
  Post,
  UploadedFile,
  UploadedFiles,
  UseInterceptors,
} from '@nestjs/common';
import { FileFieldsInterceptor, FileInterceptor, FilesInterceptor } from '@nestjs/platform-express';

const summary = (file: Express.Multer.File | undefined) => (file ? `${file.fieldname}:${file.originalname}:${file.mimetype}:${file.size}` : String(file));

@Controller('pipes')
export class PipesController {
  // The class: options `{}`, a file is required, no validators.
  @Post('required')
  @UseInterceptors(FileInterceptor('file'))
  required(@UploadedFile(ParseFilePipe) file: Express.Multer.File) {
    return summary(file);
  }

  @Post('size')
  @UseInterceptors(FileInterceptor('file'))
  size(
    @UploadedFile(new ParseFilePipe({ validators: [new MaxFileSizeValidator({ maxSize: 5 })], fileIsRequired: false }))
    file: Express.Multer.File,
  ) {
    return summary(file);
  }

  @Post('size-message')
  @UseInterceptors(FileInterceptor('file'))
  sizeMessage(
    @UploadedFile(
      new ParseFilePipe({
        validators: [new MaxFileSizeValidator({ maxSize: 5, message: 'too big' })],
        errorHttpStatusCode: 422,
      }),
    )
    file: Express.Multer.File,
  ) {
    return summary(file);
  }

  @Post('type')
  @UseInterceptors(FileInterceptor('file'))
  type(
    @UploadedFile(
      new ParseFilePipeBuilder()
        .addFileTypeValidator({ fileType: 'image/png|image/jpeg', skipMagicNumbersValidation: true })
        .addMaxSizeValidator({ maxSize: 8 })
        .build({ errorHttpStatusCode: HttpStatus.UNSUPPORTED_MEDIA_TYPE }),
    )
    file: Express.Multer.File,
    @Body() body: Record<string, unknown>,
  ) {
    return { file: summary(file), body };
  }

  @Post('type-message')
  @UseInterceptors(FileInterceptor('file'))
  typeMessage(
    @UploadedFile(new ParseFilePipe({ validators: [new FileTypeValidator({ fileType: 'text/.', skipMagicNumbersValidation: true, errorMessage: 'text only' })] }))
    file: Express.Multer.File,
  ) {
    return summary(file);
  }

  // An array of files: each file is validated, up to the first that fails.
  @Post('many')
  @UseInterceptors(FilesInterceptor('files'))
  many(@UploadedFiles(new ParseFilePipe({ validators: [new MaxFileSizeValidator({ maxSize: 4 })] })) files: Express.Multer.File[]) {
    return files.map((file) => summary(file));
  }

  // Files by field: before @nestjs/common 12.7.0 the object is given to the validators as one file.
  @Post('by-field')
  @UseInterceptors(FileFieldsInterceptor([{ name: 'a' }, { name: 'b' }]))
  byField(
    @UploadedFiles(new ParseFilePipe({ validators: [new MaxFileSizeValidator({ maxSize: 100 })], fileIsRequired: false }))
    files: Record<string, Express.Multer.File[]>,
  ) {
    return Object.keys(files);
  }
}
