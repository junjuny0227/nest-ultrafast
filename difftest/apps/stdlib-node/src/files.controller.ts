import { Controller, Get, Param } from '@nestjs/common';
import { readFileSync } from 'fs';
import * as fs from 'node:fs';
import { join } from 'path';

const FILES = join(__dirname, '..', '..', 'files');

/** `fs.readFileSync()` at run time and the compiled module's `__dirname`/`__filename`. */
@Controller('files')
export class FilesController {
  @Get('where')
  where() {
    return { dir: __dirname, file: __filename, files: FILES, cwd: process.cwd() };
  }

  @Get('buffer/:name')
  buffer(@Param('name') name: string) {
    const bytes = readFileSync(join(FILES, name));
    return { length: bytes.length, text: bytes.toString(), json: bytes.toJSON(), isBuffer: Buffer.isBuffer(bytes) };
  }

  @Get('utf8/:name')
  utf8(@Param('name') name: string) {
    return fs.readFileSync(join(FILES, name), 'utf8');
  }

  @Get('latin1/:name')
  latin1(@Param('name') name: string) {
    return { text: readFileSync(join(FILES, name), { encoding: 'latin1' }) };
  }

  @Get('base64/:name')
  base64(@Param('name') name: string) {
    return { b64: readFileSync(join(FILES, name), 'base64'), hex: fs.readFileSync(join(FILES, name), 'hex'), utf16: readFileSync(join(FILES, name), 'utf16le').length };
  }

  @Get('json')
  json() {
    const data = JSON.parse(readFileSync(join(FILES, 'data.json'), 'utf8'));
    return { keys: Object.keys(data), data };
  }

  @Get('relative')
  relative() {
    // Relative to `process.cwd()`, the application's directory under difftest.
    return readFileSync('files/hello.txt').toString('utf8');
  }

  @Get('missing')
  missing() {
    return readFileSync(join(FILES, 'no-such-file.txt'), 'utf8');
  }

  @Get('directory')
  directory() {
    return readFileSync(FILES, 'utf8');
  }
}
