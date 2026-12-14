import { Injectable } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';

@Injectable()
export class AppService {
  constructor(private readonly config: ConfigService) {}

  greeting(): string {
    return `Hello from ${this.config.get<string>('APP_NAME')} on ${this.config.get('database.host')}`;
  }

  direct() {
    return { appName: process.env.APP_NAME, shared: process.env.SHARED, missing: process.env.NOT_SET_ANYWHERE, empty: process.env['EMPTY'] };
  }
}
