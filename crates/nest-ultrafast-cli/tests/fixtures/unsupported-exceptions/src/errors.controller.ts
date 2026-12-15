// Forms of try/catch and throw that stay diagnostics: each uses a caught error in a way
// nest-ultrafast does not reproduce (a property other than its text, the error as a value,
// its stack outside `logger.error(message, e.stack)`), or throws a value Nest would print.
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
      return (e as any).code;
    }
  }

  @Get('error-message')
  errorMessage() {
    try {
      return 'ok';
    } catch (e) {
      if (e instanceof Error) return typeof e;
      return 'other';
    }
  }

  @Get('logged')
  logged() {
    try {
      return 'ok';
    } catch (e: any) {
      this.logger.warn('failed', e.stack);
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
