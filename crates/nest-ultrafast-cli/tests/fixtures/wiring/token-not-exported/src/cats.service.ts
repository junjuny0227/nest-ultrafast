import { Inject, Injectable } from '@nestjs/common';

@Injectable()
export class CatsService {
  constructor(@Inject('CONFIG') private readonly config: { name: string }) {}

  name() {
    return this.config.name;
  }
}
