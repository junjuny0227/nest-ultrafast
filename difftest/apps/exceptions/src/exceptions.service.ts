import {
  BadRequestException,
  ConflictException,
  ForbiddenException,
  HttpException,
  HttpStatus,
  Injectable,
  InternalServerErrorException,
  NotFoundException,
} from '@nestjs/common';

@Injectable()
export class ExceptionsService {
  private readonly items = ['a', 'b'];
  private ticks = 0;

  count(): number {
    return this.ticks;
  }

  async tick(): Promise<number> {
    this.ticks++;
    await Promise.resolve();
    return this.ticks;
  }

  async find(id: string): Promise<string> {
    await this.tick();
    const found = this.items.find((item) => item === id);
    if (found === undefined) throw new NotFoundException(`item ${id}`);
    return found;
  }

  fail(code: string): string {
    switch (code) {
      case 'not-found':
        throw new NotFoundException();
      case 'not-found-message':
        throw new NotFoundException('gone');
      case 'object':
        throw new BadRequestException({ reason: 'bad', message: 'custom' });
      case 'object-no-message':
        throw new BadRequestException({ reason: 'bad' });
      case 'array':
        throw new BadRequestException(['a', 'b']);
      case 'http-string':
        throw new HttpException('teapot', 418);
      case 'http-object':
        throw new HttpException({ code: 7 }, HttpStatus.FORBIDDEN);
      case 'http-object-message':
        throw new HttpException({ message: 'from object' }, HttpStatus.BAD_GATEWAY);
      case 'description':
        throw new ConflictException('taken', 'Already There');
      case 'options':
        throw new ConflictException('taken', { description: 'Dup' });
      case 'forbidden':
        throw new ForbiddenException();
      case 'internal':
        throw new InternalServerErrorException('internal on purpose');
      case 'error':
        throw new Error('plain failure');
      case 'type-error':
        throw new TypeError('wrong type');
      case 'range-error':
        throw new RangeError(`out of range: ${code}`);
      case 'empty-error':
        throw new Error();
      case 'multiline-error':
        throw new Error('first line\nsecond line');
    }
    return `ok ${code}`;
  }

  async failLater(code: string): Promise<string> {
    await this.tick();
    return this.fail(code);
  }

  /** A call chain: the exception passes through this method. */
  nested(code: string): string {
    const value = this.fail(code);
    return `nested ${value}`;
  }
}
