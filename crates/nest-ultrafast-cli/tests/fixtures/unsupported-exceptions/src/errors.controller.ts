// Forms of try/catch and throw that stay diagnostics: each reads or prints a caught
// error whose text may be V8's or a package's, or throws a value Nest would print
// differently.
import { Controller, Get, HttpException, Logger } from '@nestjs/common';

export class AppError extends Error {}

@Controller('errors')
export class ErrorsController {
  private readonly logger = new Logger(ErrorsController.name);

  @Get('message')
  message() {
    try {
      return 'ok';
    } catch (e) {
      return (e as Error).message;
    }
  }

  @Get('error-message')
  errorMessage() {
    try {
      return 'ok';
    } catch (e) {
      if (e instanceof Error) return e.message;
      return 'other';
    }
  }

  @Get('logged')
  logged() {
    try {
      return 'ok';
    } catch (e) {
      this.logger.error('failed', e);
      return 'logged';
    }
  }

  @Get('value')
  value() {
    try {
      return 'ok';
    } catch (e) {
      return { error: e };
    }
  }

  @Get('stack')
  stack() {
    try {
      return 'ok';
    } catch (e) {
      if (e instanceof HttpException) return e.stack;
      return 'other';
    }
  }

  @Get('asserted')
  asserted() {
    try {
      return 'ok';
    } catch (e) {
      return (e as HttpException).getStatus();
    }
  }

  @Get('pattern')
  pattern() {
    try {
      return 'ok';
    } catch ({ message }: any) {
      return 'caught';
    }
  }

  @Get('cause')
  cause() {
    throw new Error('wrapped', { cause: 'x' });
  }

  @Get('string')
  string() {
    throw 'text';
  }

  @Get('own-error')
  ownError() {
    throw new AppError('mine');
  }

  @Get('reassigned')
  reassigned() {
    try {
      return 'ok';
    } catch (e) {
      e = 'other';
      throw e;
    }
  }
}
