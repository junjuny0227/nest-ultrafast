import {
  BadRequestException,
  ConflictException,
  Controller,
  ForbiddenException,
  Get,
  HttpException,
  InternalServerErrorException,
  NotFoundException,
  Param,
  Query,
  UnauthorizedException,
} from '@nestjs/common';

@Controller('errors')
export class ErrorsController {
  @Get('bad-request')
  badRequest() {
    throw new BadRequestException();
  }

  @Get('bad-request/:reason')
  badRequestWithMessage(@Param('reason') reason: string) {
    throw new BadRequestException(reason);
  }

  @Get('unauthorized')
  unauthorized() {
    throw new UnauthorizedException('Log in first', 'Session expired');
  }

  @Get('forbidden/:who')
  forbidden(@Param('who') who: string) {
    throw new ForbiddenException({ reason: 'not yours', who });
  }

  @Get('not-found/:id')
  notFound(@Param('id') id: string) {
    throw new NotFoundException(`Cat #${id} not found`, { description: 'Missing cat' });
  }

  @Get('conflict')
  conflict() {
    throw new ConflictException(['name taken', 'email taken']);
  }

  @Get('internal')
  internal() {
    throw new InternalServerErrorException();
  }

  @Get('teapot')
  teapot() {
    throw new HttpException('I am a teapot', 418);
  }

  @Get('empty-message')
  emptyMessage() {
    throw new BadRequestException('');
  }

  @Get('type-error')
  typeError(@Query('missing') missing: any) {
    return missing.length;
  }
}
