import { Controller, Get, Injectable, Module, OnApplicationBootstrap, OnModuleInit } from '@nestjs/common';
import { AlertsGateway, RootGateway } from './alerts.gateway.js';
import { ChatModule } from './chat/chat.module.js';
import { AdminGateway, MetricsGateway, PortGateway } from './ports.gateway.js';

@Controller()
class AppController {
  @Get()
  hello(): string {
    return 'hello';
  }

  @Get('slow')
  async slow(): Promise<string> {
    await new Promise((resolve) => setTimeout(resolve, 100));
    return 'slow';
  }
}

@Injectable()
class Lifecycle implements OnModuleInit, OnApplicationBootstrap {
  onModuleInit(): void {
    console.log('onModuleInit');
  }

  onApplicationBootstrap(): void {
    console.log('onApplicationBootstrap');
  }
}

@Module({
  imports: [ChatModule],
  controllers: [AppController],
  providers: [Lifecycle, AlertsGateway, PortGateway, RootGateway, AdminGateway, MetricsGateway],
})
export class AppModule {}
