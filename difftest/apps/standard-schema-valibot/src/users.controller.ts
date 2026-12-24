import { Body, Controller, Get, Post, Query, SerializeOptions } from '@nestjs/common';
import { Pair, Upper, User, UserOut } from './schemas.js';

const users = [
  { id: 1, firstName: 'Kamil', lastName: 'Mysliwiec', password: 'p', role: { id: 1, name: 'admin' } },
  { id: 2, firstName: 'Ada', lastName: 'Lovelace', password: 'q', role: { id: 2, name: 'user', extra: 1 } },
];

@Controller('users')
export class UsersController {
  @Get()
  @SerializeOptions({ schema: UserOut })
  all() {
    return users;
  }

  @Get('broken')
  @SerializeOptions({ schema: UserOut })
  broken() {
    return [users[0], { id: '3', firstName: 'x', role: null }];
  }

  // The interceptor's own schema (no @SerializeOptions()).
  @Get('fallback')
  fallback() {
    return { ok: 1, other: 2 };
  }

  @Get('fallback-bad')
  fallbackBad() {
    return { ok: 'no' };
  }

  @Get('dates')
  @SerializeOptions({ schema: User })
  dates() {
    return [new Date(0)];
  }

  @Get('role-map')
  @SerializeOptions({ schema: User })
  roleMap() {
    return { ...users[0], role: new Map([['id', 1]]) };
  }

  @Post()
  @SerializeOptions({ schema: UserOut })
  create(@Body({ schema: User }) user: unknown) {
    return user;
  }

  @Post('upper')
  @SerializeOptions({ schema: Upper })
  upper(@Body({ schema: Upper }) body: unknown) {
    return { name: 'out' + JSON.stringify(body) };
  }

  @Post('pair')
  @SerializeOptions({ schema: Pair })
  pair(@Body({ schema: Pair }) body: unknown) {
    return body;
  }

  @Get('query')
  @SerializeOptions({ schema: Upper })
  query(@Query({ schema: Upper }) query: unknown) {
    return query;
  }
}
