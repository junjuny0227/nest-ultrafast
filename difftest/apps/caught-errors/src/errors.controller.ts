import { BadRequestException, Controller, Get, HttpException, Logger, Param } from '@nestjs/common';
import { JsonWebTokenError, TokenExpiredError } from '@nestjs/jwt';
import { ErrorsService } from './errors.service';

@Controller()
export class ErrorsController {
  private readonly logger = new Logger(ErrorsController.name);

  constructor(private readonly errors: ErrorsService) {}

  /** Every text read of a caught error. */
  @Get('read/:kind')
  read(@Param('kind') kind: string) {
    try {
      return { result: this.errors.fail(kind) };
    } catch (e: any) {
      return {
        message: e.message,
        name: e.name,
        string: String(e),
        template: `${e}`,
        toString: e.toString(),
        optional: e?.message,
        composed: `failed (${e.name}): ${e.message}`,
        long: e.message.length,
      };
    }
  }

  /** Reads after `instanceof` narrowing an `unknown` binding. */
  @Get('narrowed/:kind')
  narrowed(@Param('kind') kind: string) {
    try {
      return this.errors.fail(kind);
    } catch (e) {
      const text = e instanceof Error ? e.message : String(e);
      if (e instanceof HttpException) return { status: e.getStatus(), text };
      if (e instanceof TokenExpiredError) return { expired: true, name: e.name, text };
      if (e instanceof JsonWebTokenError) return { jwt: e.name, text };
      if (e instanceof TypeError) return { typeError: true };
      return { text };
    }
  }

  /** The message carried into an HttpException's body, or a new error. */
  @Get('rethrow/:kind')
  rethrow(@Param('kind') kind: string) {
    try {
      return this.errors.fail(kind);
    } catch (e: any) {
      throw new BadRequestException(e.message);
    }
  }

  @Get('wrap/:kind')
  wrap(@Param('kind') kind: string) {
    try {
      return this.errors.fail(kind);
    } catch (e: any) {
      throw new Error(e.message);
    }
  }

  /** A caught error that is only tested, then thrown again. */
  @Get('tested/:kind')
  tested(@Param('kind') kind: string) {
    try {
      return this.errors.fail(kind);
    } catch (e) {
      if (e instanceof TypeError) return 'a TypeError';
      throw e;
    }
  }

  /** Logger lines of `error` level with the error, then `console.error`. */
  @Get('log/:kind')
  log(@Param('kind') kind: string) {
    try {
      return this.errors.fail(kind);
    } catch (e: any) {
      this.logger.error('it failed', e);
      this.logger.error(e);
      this.logger.error(`it failed: ${e.message}`, e.stack);
      Logger.error(e);
      Logger.error('static', e.stack);
      console.error(e);
      console.error('caught', e);
      return 'logged';
    }
  }

  /** A `warn` line with the error (stdout in Nest). */
  @Get('warn/:kind')
  warn(@Param('kind') kind: string) {
    try {
      return this.errors.fail(kind);
    } catch (e: any) {
      this.logger.warn(e);
      return 'warned';
    }
  }

  /** `console.log` of the error (stdout). */
  @Get('print/:kind')
  print(@Param('kind') kind: string) {
    try {
      return this.errors.fail(kind);
    } catch (e: any) {
      console.log(e);
      return 'printed';
    }
  }
}
