import { createParamDecorator, ExecutionContext } from '@nestjs/common';

export const AsyncUser = createParamDecorator(async (_data: unknown, ctx: ExecutionContext) => ctx.switchToHttp().getRequest().user);

export const ClientIp = createParamDecorator((_data: unknown, ctx: ExecutionContext) => ctx.switchToHttp().getRequest().subdomains);

export const Enhanced = createParamDecorator((data: unknown) => data, []);

export const Field = createParamDecorator((data: unknown, ctx: ExecutionContext) => ctx.switchToHttp().getRequest().user[data as string]);
