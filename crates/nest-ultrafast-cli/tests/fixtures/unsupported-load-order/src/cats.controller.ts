import { Controller, Get, SetMetadata } from '@nestjs/common';
import { ROLES } from './roles';

const EARLY = ['reader'];

function tagOf() {
  return TAG;
}

@Controller('cats')
export class CatsController {
  @Get()
  @SetMetadata('roles', ROLES)
  list() {
    return 'list';
  }

  @Get('tagged')
  @SetMetadata('tag', tagOf())
  tagged() {
    return 'tagged';
  }

  @Get('early')
  @SetMetadata('roles', EARLY)
  early() {
    return 'early';
  }
}

const TAG = 'late';
