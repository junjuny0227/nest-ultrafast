import { Injectable } from '@nestjs/common';

@Injectable()
export class LimitsService {
  get(name: string) {
    if (name === 'uploads') return { maxSize: 10, maxParts: 4 };
    return undefined;
  }
}
