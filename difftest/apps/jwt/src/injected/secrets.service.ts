import { Injectable } from '@nestjs/common';

// An application provider that a registerAsync() factory injects and calls.
@Injectable()
export class SecretsService {
  private readonly prefix = 'provider';

  secret(): string {
    return `${this.prefix}-secret`;
  }

  ttl(): number {
    return 600;
  }

  async secretAsync(): Promise<string> {
    return `${this.prefix}-async-secret`;
  }
}
