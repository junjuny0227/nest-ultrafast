import { Controller, createParamDecorator, ExecutionContext, Get } from '@nestjs/common';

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

@Controller('passed')
export class PassedController {
  @Get(':id')
  passed(@Passed() passed: any) {
    return passed;
  }
}
