import {
  Body,
  CanActivate,
  Controller,
  createParamDecorator,
  ExecutionContext,
  Get,
  Injectable,
  MaxFileSizeValidator,
  Param,
  ParseFilePipe,
  Post,
  Req,
  UploadedFile,
  UploadedFiles,
  UseGuards,
  UseInterceptors,
} from '@nestjs/common';
import { FileInterceptor, FilesInterceptor } from '@nestjs/platform-express';

interface Holder {
  file?: unknown;
  files?: unknown;
}

/** A helper with a parameter of its own type, which the request reaches. */
function put(holder: Holder, value: unknown) {
  holder.file = value;
}

/** Sets `request.file` or `request.files` in the way the route's name asks for. */
@Injectable()
export class SetGuard implements CanActivate {
  canActivate(context: ExecutionContext) {
    const request = context.switchToHttp().getRequest();
    switch (request.params.way) {
      case 'member':
        request.file = { from: 'member' };
        break;
      case 'element':
        request['file'] = 'element';
        break;
      case 'assign':
        Object.assign(context.switchToHttp().getRequest(), { file: 'assigned', files: ['assigned'] });
        break;
      case 'helper':
        put(context.switchToHttp().getRequest(), 5);
        break;
      case 'held':
        const held = { request: context.switchToHttp().getRequest() };
        held.request.file = ['held'];
        break;
      case 'files':
        request.files = [{ size: 1 }, { size: 20 }];
        break;
      case 'null':
        request.file = null;
        break;
      case 'sized':
        request.file = { size: 3, mimetype: 'text/plain' };
        break;
      case 'big':
        request.file = { size: 30 };
        break;
      case 'unsized':
        request.file = { name: 'x' };
        break;
      case 'empty':
        request.file = {};
        break;
      case 'text':
        request.file = '';
        break;
      case 'removed':
        request.file = 'x';
        request.file = undefined;
        break;
    }
    return true;
  }
}

/** A decorator that runs before `@UploadedFile()` of the next parameter reads the request. */
const Mark = createParamDecorator((value: string, context: ExecutionContext) => {
  const request = context.switchToHttp().getRequest();
  request.file = value;
  return `marked ${value}`;
});

@Controller()
export class FileController {
  @UseGuards(SetGuard)
  @Post('set/:way')
  set(@UploadedFile() file: unknown, @UploadedFiles() files: unknown, @Req() request: any) {
    return { file, files, kind: typeof file, same: file === request.file };
  }

  @UseGuards(SetGuard)
  @Post('piped/:way')
  piped(@UploadedFile(new ParseFilePipe({ validators: [new MaxFileSizeValidator({ maxSize: 10 })] })) file: unknown) {
    return { file };
  }

  @UseGuards(SetGuard)
  @Post('all/:way')
  all(@UploadedFiles(new ParseFilePipe({ validators: [new MaxFileSizeValidator({ maxSize: 10 })], fileIsRequired: false })) files: unknown) {
    return { files };
  }

  @Get('decorated')
  decorated(@Mark('m') mark: string, @UploadedFile() file: unknown) {
    return { mark, file };
  }

  /** multer's file replaces the one a guard set; without a file in the form it stays. */
  @UseGuards(SetGuard)
  @UseInterceptors(FileInterceptor('file'))
  @Post('upload/:way')
  upload(@UploadedFile() file: any, @Body() body: unknown) {
    return { file: file?.originalname ?? file, body };
  }

  @UseGuards(SetGuard)
  @UseInterceptors(FilesInterceptor('files'))
  @Post('uploads/:way')
  uploads(@UploadedFiles() files: any, @Param('way') way: string) {
    return { way, files: files?.map((file: any) => file.originalname ?? file) };
  }
  /** Objects that are no request. */
  @Post('rows')
  rows(@Body() body: any, @UploadedFile() file: unknown) {
    const rows: any[] = body.rows;
    for (const row of rows) row.file = 'q';
    const parsed = JSON.parse('{"a":1}');
    parsed.file = 'x';
    fill(parsed.inner = {});
    return { rows, parsed, kind: typeof file };
  }
}

function fill(target: any) {
  target.file = 'a';
}
