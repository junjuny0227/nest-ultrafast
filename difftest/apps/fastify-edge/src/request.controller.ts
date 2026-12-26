import type { FastifyRequest } from 'fastify';
import { type Observable, map } from 'rxjs';
import {
  CallHandler,
  CanActivate,
  Controller,
  ExecutionContext,
  Get,
  Headers,
  HttpCode,
  Injectable,
  Ip,
  NestInterceptor,
  Param,
  Post,
  Query,
  Req,
  UseGuards,
  UseInterceptors,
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

/** `response.statusCode` before Nest sets the route's status, and a request property. */
@Injectable()
export class EarlyGuard implements CanActivate {
  canActivate(context: ExecutionContext): boolean {
    const request = context.switchToHttp().getRequest();
    const response = context.switchToHttp().getResponse();
    request.user = { early: response.statusCode, path: request.path, host: request.host };
    return true;
  }
}

@Injectable()
export class StatusInterceptor implements NestInterceptor {
  intercept(context: ExecutionContext, next: CallHandler): Observable<any> {
    const request = context.switchToHttp().getRequest();
    const response = context.switchToHttp().getResponse();
    const status = response.statusCode;
    return next.handle().pipe(map((data) => ({ data, status, user: request.user })));
  }
}

@Controller('request')
export class RequestController {
  @UseGuards(EarlyGuard)
  @UseInterceptors(StatusInterceptor)
  @Post('status')
  status(@Req() request: FastifyRequest) {
    return [request.method, request.url, request.hostname, request.ip];
  }

  @UseGuards(EarlyGuard)
  @UseInterceptors(StatusInterceptor)
  @HttpCode(202)
  @Get('status')
  accepted() {
    return 'accepted';
  }

  @Get('later/:id')
  async later(@Param('id') id: string) {
    await new Promise((resolve) => setTimeout(resolve, 30));
    if (id === 'x') throw new Error('late');
    return { later: id };
  }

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
