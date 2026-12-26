import {
  CanActivate,
  Controller,
  ExecutionContext,
  Get,
  Headers,
  Injectable,
  Ip,
  Param,
  Post,
  Query,
  UseGuards,
} from '@nestjs/common';

/** Puts what `getRequest()` holds on the request, for the handler to answer. */
@Injectable()
export class SeenGuard implements CanActivate {
  canActivate(context: ExecutionContext): boolean {
    const request = context.switchToHttp().getRequest();
    if (request.headers['x-deny']) return false;
    request.headers['x-seen'] = [
      request.method,
      request.url,
      request.originalUrl,
      request.params.id,
      request.query.q,
      typeof request.body,
      request.ip,
      request.hostname,
      request.protocol,
    ].join(' ');
    return true;
  }
}

@Controller('request')
export class RequestController {
  @Get('query')
  query(@Query() query: any) {
    return query;
  }

  @Get('query-one')
  one(@Query('a') a: any) {
    return { a };
  }

  @Get('headers')
  headers(@Headers() headers: any, @Headers('X-One') one: string) {
    return { one, two: headers['x-two'], names: Object.keys(headers) };
  }

  @Get('ip')
  ip(@Ip() ip: string) {
    return { ip };
  }

  @UseGuards(SeenGuard)
  @Get('seen/:id')
  seen(@Headers('x-seen') seen: string, @Param('id') id: string) {
    return { seen, id };
  }

  @UseGuards(SeenGuard)
  @Post('seen/:id')
  seenBody(@Headers('x-seen') seen: string) {
    return { seen };
  }
}
