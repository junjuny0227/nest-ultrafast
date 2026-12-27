import { Controller, Get, Module, OnApplicationBootstrap, OnModuleInit } from '@nestjs/common';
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

@Module({
  imports: [ChatModule],
  controllers: [AppController],
  providers: [AlertsGateway, PortGateway, RootGateway, AdminGateway, MetricsGateway],
})
export class AppModule implements OnModuleInit, OnApplicationBootstrap {
  onModuleInit(): void {
    console.log('onModuleInit');
  }

  onApplicationBootstrap(): void {
    console.log('onApplicationBootstrap');
  }
}
