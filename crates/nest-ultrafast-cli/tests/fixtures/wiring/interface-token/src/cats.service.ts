import { Injectable } from '@nestjs/common';

export interface Store {
  name: string;
}

@Injectable()
export class CatsService {
  constructor(private readonly store: Store) {}
}
