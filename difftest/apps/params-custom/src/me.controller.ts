import { Controller, Get, Param, ParseIntPipe, ParseUUIDPipe, UseGuards, UseInterceptors, UsePipes, ValidationPipe } from '@nestjs/common';
import { AuthGuard } from './auth.guard';
import { CurrentUser, Denied, HandlerName, HeaderValue, RequestUser, RequiredUser, Trace, UserEmail } from './decorators';
import { ShowPipe } from './show.pipe';
import { StampInterceptor } from './stamp.interceptor';
import { UserDto } from './user.dto';

@Controller('me')
@UseGuards(AuthGuard)
@UseInterceptors(StampInterceptor)
export class MeController {
  @Get()
  whole(@CurrentUser() user: unknown) {
    return { user };
  }

  @Get('email')
  email(@CurrentUser('email') email: string) {
    return { email };
  }

  @Get('plain')
  plain(@RequestUser() user: unknown) {
    return { user: user ?? 'none' };
  }

  @Get('order')
  order(@Trace('a') a: string, @Trace('b') b: string, @Trace('c') c: string) {
    return { a, b, c };
  }

  @Get('header')
  header(@HeaderValue('x-name') name: string) {
    return { name: name ?? 'none' };
  }

  @Get('where')
  where(@HandlerName() name: string) {
    return { name };
  }

  @Get('id')
  id(@CurrentUser('id', ParseIntPipe) id: number) {
    return { id, next: id + 1 };
  }

  @Get('uuid')
  uuid(@CurrentUser('id', new ParseUUIDPipe({ version: '4' })) id: string) {
    return { id };
  }

  @Get('shown')
  shown(@CurrentUser('email', ShowPipe) shown: unknown) {
    return shown;
  }

  @Get('shown-all')
  shownAll(@CurrentUser(ShowPipe) shown: unknown) {
    return shown;
  }

  @Get('throws')
  throws(@UserEmail() email: string) {
    return { email };
  }

  @Get('required')
  required(@RequiredUser() name: string) {
    return { name };
  }

  @Get('both')
  both(@RequiredUser() name: string, @Denied() denied: unknown) {
    return { name, denied };
  }

  @Get('both-swapped')
  bothSwapped(@Denied() denied: unknown, @RequiredUser() name: string) {
    return { name, denied };
  }

  @Get('mixed/:n')
  mixed(@Param('n', ParseIntPipe) n: number, @CurrentUser('email') email: string) {
    return { n, email };
  }

  @Get('race/:n')
  race(@Param('n', ParseIntPipe) n: number, @RequiredUser() name: string) {
    return { n, name };
  }

  @Get('race-swapped/:n')
  raceSwapped(@RequiredUser() name: string, @Param('n', ParseIntPipe) n: number) {
    return { n, name };
  }

  @Get('dto')
  dto(@CurrentUser() user: UserDto) {
    return { user };
  }

  @Get('dto-validated')
  @UsePipes(new ValidationPipe({ validateCustomDecorators: true }))
  dtoValidated(@CurrentUser() user: UserDto) {
    return { user };
  }
}
