import {
  BadRequestException,
  Body,
  ConflictException,
  Controller,
  ForbiddenException,
  Get,
  HttpException,
  Logger,
  NotFoundException,
  Param,
  Post,
} from '@nestjs/common';
import { ExceptionsService } from './exceptions.service';

@Controller('try')
export class TryController {
  private readonly logger = new Logger(TryController.name);

  constructor(private readonly service: ExceptionsService) {}

  /** What a caught exception tells about itself. */
  @Get('status/:code')
  status(@Param('code') code: string) {
    try {
      return { result: this.service.nested(code) };
    } catch (e) {
      if (e instanceof HttpException) {
        return {
          http: true,
          status: e.getStatus(),
          response: e.getResponse(),
          message: e.message,
          name: e.name,
          notFound: e instanceof NotFoundException,
          badRequest: e instanceof BadRequestException,
          error: e instanceof Error,
        };
      }
      return { http: false, error: e instanceof Error, type: e instanceof TypeError, range: e instanceof RangeError };
    }
  }

  /** An exception of an awaited method, turned into another one or thrown again. */
  @Get('rethrow/:id')
  async rethrow(@Param('id') id: string) {
    try {
      return await this.service.find(id);
    } catch (e) {
      if (e instanceof NotFoundException && id === 'x') throw new BadRequestException(`no ${id}`);
      throw e;
    }
  }

  /** The order of `try`, `catch` and `finally`, each with an `await`. */
  @Get('finally/:mode')
  async finally(@Param('mode') mode: string) {
    const trace: string[] = [];
    try {
      trace.push('try');
      await this.service.tick();
      if (mode === 'throw') throw new ForbiddenException('stop');
      if (mode === 'return') return { trace, early: true };
      if (mode === 'error') this.service.fail('error');
      trace.push('end of try');
    } catch (e) {
      trace.push('catch');
      await this.service.tick();
      if (e instanceof ForbiddenException) {
        trace.push(`forbidden ${e.getStatus()}`);
        this.logger.warn(`caught: ${e.message}`);
      }
      if (mode === 'error') throw e;
    } finally {
      trace.push('finally');
      await this.service.tick();
      trace.push('after await in finally');
    }
    return { trace };
  }

  /** The awaits of the requests before, counted. */
  @Get('ticks')
  ticks() {
    return { ticks: this.service.count() };
  }

  /** A `return` in `finally` wins over the `try` block's return or exception. */
  @Get('override/:mode')
  override(@Param('mode') mode: string) {
    try {
      if (mode === 'throw') throw new NotFoundException('lost');
      return 'from try';
    } finally {
      if (mode !== 'keep') return 'from finally';
    }
  }

  /** An exception thrown in `finally` replaces the one before. */
  @Get('finally-throws')
  finallyThrows() {
    try {
      throw new NotFoundException('first');
    } finally {
      this.service.fail('description');
    }
  }

  /** `break`, `continue` and the end of the body in a loop, through `catch` and `finally`. */
  @Get('loop')
  loop() {
    const out: number[] = [];
    for (const n of [1, 2, 3, 4, 5, 6]) {
      try {
        if (n === 2) continue;
        if (n === 5) break;
        if (n === 3) throw new BadRequestException();
        out.push(n);
      } catch {
        out.push(-n);
        continue;
      } finally {
        out.push(100 + n);
      }
      out.push(1000 + n);
    }
    return out;
  }

  /** `continue` in `finally` drops the exception, until it does not. */
  @Get('jump-in-finally/:last')
  jumpInFinally(@Param('last') last: string) {
    const out: number[] = [];
    for (let i = 0; i < 3; i++) {
      try {
        out.push(i);
        throw new NotFoundException(`at ${i}`);
      } finally {
        out.push(10 + i);
        if (i < Number(last)) continue;
      }
    }
    return out;
  }

  /** A `try` in a `try`, in a loop with a `switch`. */
  @Get('nested/:stop')
  nested(@Param('stop') stop: string) {
    const out: string[] = [];
    let i = 0;
    while (i < 5) {
      i++;
      try {
        try {
          switch (i) {
            case 1:
              throw new NotFoundException('inner');
            case 2:
              continue;
            case 3:
              if (stop === 'return') return { out, i };
              break;
          }
          out.push(`inner body ${i}`);
        } catch (e) {
          if (e instanceof NotFoundException) out.push(`inner catch ${e.message}`);
          throw new ConflictException('outer');
        } finally {
          out.push(`inner finally ${i}`);
        }
        if (i === 4) break;
      } catch (e) {
        if (e instanceof ConflictException) out.push(`outer catch ${e.message} ${e.getStatus()}`);
      } finally {
        out.push(`outer finally ${i}`);
      }
    }
    return { out, i };
  }

  /** `catch` without a binding, around an awaited call. */
  @Get('fallback/:id')
  async fallback(@Param('id') id: string) {
    try {
      return await this.service.find(id);
    } catch {
      return 'fallback';
    }
  }

  /** A promise returned without `await`: its rejection is not the `try` block's. */
  @Get('returned/:id')
  async returned(@Param('id') id: string) {
    try {
      return this.service.find(id);
    } catch {
      return 'never';
    }
  }

  /** `Promise.all()` rejects with the first rejection. */
  @Get('all/:second')
  async all(@Param('second') second: string) {
    try {
      const found = await Promise.all([this.service.find('a'), this.service.find(second), this.service.find('zz')]);
      return { found };
    } catch (e) {
      if (e instanceof NotFoundException) {
        this.logger.error(`not found: ${e.message} (${e.getStatus()})`);
        return { message: e.message, response: e.getResponse() };
      }
      throw e;
    }
  }

  /** `getResponse()` is the object the exception was made with. */
  @Get('identity')
  identity() {
    const body = { reason: 'kept' };
    try {
      throw new BadRequestException(body);
    } catch (e) {
      if (e instanceof HttpException) {
        const same = e.getResponse() === body;
        body.reason = 'changed';
        return { same, response: e.getResponse() };
      }
      return { same: false };
    }
  }

  /** A `TypeError` of JavaScript itself, caught: only its class is read. */
  @Post('runtime')
  runtime(@Body() body: { value: string | null }) {
    try {
      return { length: body.value!.length };
    } catch (e) {
      return { caught: true, type: e instanceof TypeError, error: e instanceof Error, http: e instanceof HttpException };
    }
  }

  /** The same `TypeError`, thrown again: Nest's 500. */
  @Post('runtime-rethrow')
  runtimeRethrow(@Body() body: { value: string | null }) {
    try {
      return { length: body.value!.length };
    } catch (e) {
      throw e;
    }
  }

  /** An `Error` caught and turned into an HttpException. */
  @Get('wrap/:code')
  async wrap(@Param('code') code: string) {
    try {
      return await this.service.failLater(code);
    } catch (e) {
      if (e instanceof HttpException) throw e;
      if (e instanceof TypeError) throw new BadRequestException('a type error');
      throw new ConflictException('wrapped');
    }
  }
}
