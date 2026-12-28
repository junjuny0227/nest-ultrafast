import { CanActivate, Controller, createParamDecorator, ExecutionContext, Get, Headers, Injectable, Post, Query, Req, UseGuards } from '@nestjs/common';
import type { Request } from 'express';

/** The request passed on: nothing says here that `query` and `path` are Express's getters. */
const Passed = createParamDecorator((_data: unknown, context: ExecutionContext) => {
  context.switchToHttp().getRequest().mine = { set: true };
  return [
    read(context.switchToHttp().getRequest()),
    pattern(context.switchToHttp().getRequest()),
    copy(context.switchToHttp().getRequest()),
  ];
});

function read(request: any) {
  return [request.query, request.query.a, request.path, request.url, request.params.id, request.query === request.query, request.unknown];
}

function pattern({ query, path, unknown = 'a default' }: any) {
  return { query, path, unknown };
}

function copy(request: Record<string, any>) {
  const { method, ...rest } = request;
  const copied: any = { ...request };
  return [method, rest.mine, copied.mine === request.mine];
}

/** The same by its place among the arguments. */
const Arguments = createParamDecorator((_data: unknown, context: ExecutionContext) => {
  const [request, response, next] = context.getArgs();
  return [request.query, request.method, response.statusCode, typeof next, context.getArgs().length, context.getArgByIndex(0).path, context.getArgByIndex(9) === undefined];
});

/** Changes the request where nothing says that it is one. */
@Injectable()
export class ChangingGuard implements CanActivate {
  canActivate(context: ExecutionContext) {
    this.change(context.switchToHttp().getRequest(), context.switchToHttp().getRequest().query.what);
    return true;
  }

  private change(request: any, what: string) {
    if (what === 'method') request.method = 'PATCH';
    if (what === 'url') request.url = '/other/path?b=2';
    if (what === 'headers') request.headers = { ...request.headers, 'x-tenant': 'new' };
    if (what === 'only') request.headers = { 'x-tenant': 'only' };
    if (what === 'match') request.headers['if-none-match'] = '*';
    if (what === 'all') request.headers = { 'if-none-match': '*' };
    if (what === 'stale') request.headers['if-none-match'] = '"other"';
    if (what === 'route') request.route = { path: 'mine' };
    if (what === 'assign') Object.assign(request, { url: '/assigned?c=3', tenant: 't' });
  }
}

@UseGuards(ChangingGuard)
@Controller('changed')
export class ChangedController {
  @Get()
  read(@Req() request: Request, @Headers('x-tenant') tenant: string, @Query() query: object) {
    return [request.method, request.url, request.originalUrl, request.path, request.query, tenant, query];
  }

  @Post()
  write(@Req() request: Request, @Headers('x-tenant') tenant: string) {
    return [request.method, request.url, tenant];
  }
}

@Controller('passed')
export class PassedController {
  @Get('arguments/:id')
  arguments(@Arguments() passed: any) {
    return passed;
  }

  @Get(':id')
  passed(@Passed() passed: any) {
    return passed;
  }
}
