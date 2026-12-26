import {
  CanActivate,
  Controller,
  Delete,
  ExecutionContext,
  Get,
  HttpCode,
  Injectable,
  Module,
  Param,
  Query,
  UseGuards,
} from '@nestjs/common';

@Injectable()
export class CounterService {
  private count = 0;

  add() {
    this.count += 1;
    return this.count;
  }
}

/** Writes to Fastify's own `params`, `query` and `headers` objects, which the handler reads. */
@Injectable()
export class RewriteGuard implements CanActivate {
  canActivate(context: ExecutionContext): boolean {
    const request = context.switchToHttp().getRequest();
    request.params.id = `${request.params.id}!`;
    request.query.added = 'yes';
    return true;
  }
}

@Controller()
export class AppController {
  constructor(private readonly counter: CounterService) {}

  @Get('health')
  health() {
    return { ok: true };
  }

  @Get()
  root() {
    return 'root';
  }

  @Get('print/:id')
  print(@Param() params: any, @Query() query: any) {
    console.log(params);
    console.log(query);
    return { params, query };
  }

  @UseGuards(RewriteGuard)
  @Get('rewrite/:id')
  rewrite(@Param('id') id: string, @Query() query: any) {
    return { id, query };
  }

  @Get('items/:id')
  item(@Param('id') id: string) {
    return { id };
  }

  @Delete('items/:id')
  @HttpCode(204)
  remove() {}

  @Get('café')
  accent() {
    return 'accent';
  }

  @Get('with space')
  space() {
    return 'space';
  }

  @Get('p%20q')
  escaped() {
    return 'escaped';
  }

  @Get('slash/')
  slash() {
    return 'slash';
  }

  @Get('fail')
  fail() {
    throw new Error('failed');
  }
}

@Module({ controllers: [AppController], providers: [CounterService] })
export class AppModule {}
