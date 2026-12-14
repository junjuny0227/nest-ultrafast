import { Injectable, InternalServerErrorException, OnApplicationBootstrap } from '@nestjs/common';

@Injectable()
export class HooksService implements OnApplicationBootstrap {
  onApplicationBootstrap() {
    console.log('HooksService.onApplicationBootstrap');
    if (process.env.FAIL_INIT === '1') {
      throw new InternalServerErrorException('the start failed on purpose');
    }
  }
}
