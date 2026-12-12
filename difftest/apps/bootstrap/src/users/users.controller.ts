import {
  Body,
  ClassSerializerInterceptor,
  Controller,
  Get,
  NotFoundException,
  Param,
  ParseIntPipe,
  Post,
  UseInterceptors,
} from '@nestjs/common';
import { RoleEntity } from './role.entity';
import { UserEntity } from './user.entity';
import { UsersService } from './users.service';

@Controller('users')
@UseInterceptors(ClassSerializerInterceptor)
export class UsersController {
  constructor(private readonly users: UsersService) {}

  @Get()
  all() {
    return this.users.all();
  }

  @Get('plain')
  plain() {
    return { constructor: 0, kept: [1, null, { nested: true }], missing: undefined };
  }

  @Get('classy')
  classy() {
    return { constructor: 'not a class', a: 1 };
  }

  @Get('text')
  text() {
    return 'a string is not serialized';
  }

  @Get('nothing')
  nothing() {
    return null;
  }

  @Get('wrapped')
  wrapped() {
    return { owner: new UserEntity({ id: 9, firstName: 'Ada', lastName: 'Lovelace', password: 'x' }) };
  }

  @Get('role')
  role() {
    return new RoleEntity({ id: 3, name: 'guest' });
  }

  @Get(':id')
  findOne(@Param('id', ParseIntPipe) id: number) {
    const user = this.users.find(id);
    if (!user) {
      throw new NotFoundException(`User ${id} not found`);
    }
    return user;
  }

  @Post()
  create(
    @Body('firstName') firstName: string,
    @Body('lastName') lastName: string,
    @Body('role') role: string,
    @Body('nickname') nickname: string,
  ) {
    return this.users.create(firstName, lastName, role, nickname);
  }
}

/** Without the interceptor: `res.json()` of the instance, own properties only. */
@Controller('raw-users')
export class RawUsersController {
  constructor(private readonly users: UsersService) {}

  @Get()
  all() {
    return this.users.all();
  }

  @Get('full-name')
  fullName() {
    const user = new UserEntity({ firstName: 'Grace', lastName: 'Hopper' });
    return { fullName: user.fullName, spread: { ...user } };
  }
}
