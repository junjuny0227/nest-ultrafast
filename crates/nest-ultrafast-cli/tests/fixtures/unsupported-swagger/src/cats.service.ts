import { Injectable } from '@nestjs/common';
import { ApiTags } from '@nestjs/swagger';

@ApiTags('service')
@Injectable()
export class CatsService {
  list() {
    return [];
  }
}
