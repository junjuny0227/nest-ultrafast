import { BeforeApplicationShutdown, Body, Controller, Get, HttpCode, Injectable, MessageEvent, Module, OnApplicationShutdown, OnModuleDestroy, Param, Post, Sse } from '@nestjs/common';
import { interval, map, Observable, take } from 'rxjs';

@Injectable()
class Slow implements OnModuleDestroy, BeforeApplicationShutdown, OnApplicationShutdown {
  async onModuleDestroy(): Promise<void> {
    console.log('onModuleDestroy begins');
    await new Promise((resolve) => setTimeout(resolve, 1500));
    console.log('onModuleDestroy ends');
  }

  async beforeApplicationShutdown(signal?: string): Promise<void> {
    console.log(`beforeApplicationShutdown ${signal} begins`);
    await new Promise((resolve) => setTimeout(resolve, 1500));
    console.log('beforeApplicationShutdown ends');
  }

  onApplicationShutdown(signal?: string): void {
    console.log(`onApplicationShutdown ${signal}`);
  }
}

// `row` names the request, so that a handler that ran can be told from one that did not.
@Controller()
class AppController {
  @Get('now/:row')
  now(@Param('row') row: string): string {
    console.log(`RAN ${row}`);
    return 'now';
  }

  @Get('after/:ms/:row')
  async after(@Param('ms') ms: string, @Param('row') row: string): Promise<string> {
    console.log(`RAN ${row}`);
    await new Promise((resolve) => setTimeout(resolve, Number(ms)));
    return 'after';
  }

  @HttpCode(204)
  @Get('nothing')
  nothing(): void {}

  @Post('body')
  body(@Body() body: any): string {
    return JSON.stringify(body);
  }

  // `count` events, one every 100 ms.
  @Sse('events/:count')
  events(@Param('count') count: string): Observable<MessageEvent> {
    return interval(100).pipe(
      take(Number(count)),
      map((i) => ({ data: `${i}` })),
    );
  }
}

@Module({ controllers: [AppController], providers: [Slow] })
export class AppModule {}
