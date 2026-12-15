import { Injectable } from '@nestjs/common';

@Injectable()
export class SecretsService {
  secret(): string {
    return 'secret';
  }
}
