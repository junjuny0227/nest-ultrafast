import { createParamDecorator, ExecutionContext, ForbiddenException, UnauthorizedException } from '@nestjs/common';

/** The user a guard set, or one of its properties (`data`). */
export const CurrentUser = createParamDecorator((data: string | undefined, ctx: ExecutionContext) => {
  const request = ctx.switchToHttp().getRequest();
  const user = request.user;
  if (!user) {
    return null;
  }
  return data ? user[data] : user;
});

/** An expression body. */
export const RequestUser = createParamDecorator(
  (_data: unknown, context: ExecutionContext) => context.switchToHttp().getRequest().user,
);

/** Appends `data` to the request's trace: shows when and in which order factories run. */
export const Trace = createParamDecorator((data: string, ctx: ExecutionContext): string => {
  const req = ctx.switchToHttp().getRequest<{ trace: string }>();
  req.trace = req.trace + '>' + data;
  return req.trace;
});

/** A request header named by `data`. */
export const HeaderValue = createParamDecorator((data: string, ctx: ExecutionContext) => {
  return ctx.switchToHttp().getRequest().headers[data];
});

/** A function expression that reads the context's class and handler. */
export const HandlerName = createParamDecorator(function (data: unknown, ctx: ExecutionContext) {
  return `${ctx.getType()} ${ctx.getClass().name}.${ctx.getHandler().name}`;
});

/** Throws a TypeError without a user. */
export const UserEmail = createParamDecorator((_data: unknown, ctx: ExecutionContext) => ctx.switchToHttp().getRequest().user.email);

/** Throws an HttpException without a user. */
export const RequiredUser = createParamDecorator((_data: unknown, ctx: ExecutionContext) => {
  const user = ctx.switchToHttp().getRequest().user;
  if (!user) {
    throw new UnauthorizedException('sign in first');
  }
  return user.name;
});

/** Always throws. */
export const Denied = createParamDecorator(() => {
  throw new ForbiddenException('denied by decorator');
});
