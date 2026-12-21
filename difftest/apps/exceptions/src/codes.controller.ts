import {
  BadRequestException,
  ConflictException,
  Controller,
  ForbiddenException,
  Get,
  GoneException,
  HttpException,
  HttpStatus,
  NotFoundException,
  UnauthorizedException,
  UnprocessableEntityException,
} from '@nestjs/common';

/**
 * `errorCode` in the options of Nest's exceptions. The built-in subclasses put it in their
 * body from @nestjs/common 12.0.2 on (before, only `HttpException` itself kept it): the
 * installed release decides (M18, R3).
 */
@Controller('codes')
export class CodesController {
  @Get('not-found')
  notFound() {
    throw new NotFoundException('gone', { errorCode: 'E_GONE' });
  }

  @Get('bad-request')
  badRequest() {
    throw new BadRequestException('bad input', { errorCode: 'E_BAD', description: 'Wrong input' });
  }

  @Get('default-message')
  defaultMessage() {
    throw new ConflictException(undefined, { errorCode: 'E_CONFLICT' });
  }

  @Get('list')
  list() {
    throw new ForbiddenException(['first', 'second'], { errorCode: 'E_LIST' });
  }

  @Get('object')
  object() {
    throw new UnauthorizedException({ reason: 'expired' }, { errorCode: 'E_AUTH' });
  }

  @Get('empty')
  empty() {
    throw new GoneException('old', { errorCode: '' });
  }

  @Get('description')
  description() {
    throw new UnprocessableEntityException('invalid', 'Custom description');
  }

  @Get('http')
  http() {
    throw new HttpException({ statusCode: 409, message: 'plain' }, HttpStatus.CONFLICT, { errorCode: 'E_HTTP' });
  }

  @Get('http-string')
  httpString() {
    throw new HttpException('plain', HttpStatus.CONFLICT, { errorCode: 'E_HTTP' });
  }
}
