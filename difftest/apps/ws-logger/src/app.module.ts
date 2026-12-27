import { Controller, Get, Module, OnApplicationBootstrap, OnModuleInit, Post } from '@nestjs/common';
import { OnGatewayInit, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';

@Controller('cats')
class CatsController {
  @Get()
  all(): string[] {
    return [];
  }

  @Post()
  create(): string {
    return 'created';
  }
}

@WebSocketGateway({ path: '/cats' })
class CatsGateway implements OnGatewayInit {
  afterInit(): void {
    console.log('cats afterInit');
  }

  @SubscribeMessage('find')
  find(): string {
    return 'cat';
  }

  @SubscribeMessage('lose')
  lose(): string {
    throw new Error('no cat');
  }
}

@WebSocketGateway({ path: '/dogs' })
class DogsGateway {
  @SubscribeMessage('find')
  find(): string {
    return 'dog';
  }
}

@Module({ controllers: [CatsController], providers: [DogsGateway, CatsGateway] })
export class AppModule implements OnModuleInit, OnApplicationBootstrap {
  onModuleInit(): void {
    console.log('onModuleInit');
  }

  onApplicationBootstrap(): void {
    console.log('onApplicationBootstrap');
  }
}
