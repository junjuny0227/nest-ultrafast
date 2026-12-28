import { ArgumentsHost, BadRequestException, Catch, ExceptionFilter, HttpException, NotFoundException, UseFilters, UsePipes, ValidationPipe } from '@nestjs/common';
import { BaseWsExceptionFilter, MessageBody, SubscribeMessage, WebSocketGateway, WsException } from '@nestjs/websockets';
import { IsInt, IsString, Min } from 'class-validator';

class OrderDto {
  @IsString()
  item: string;

  @IsInt()
  @Min(1)
  count: number;
}

@Catch(WsException, HttpException)
class AnswerFilter implements ExceptionFilter {
  catch(exception: WsException | HttpException, host: ArgumentsHost): void {
    const socket = host.switchToWs();
    const client = socket.getClient();
    const error = exception instanceof WsException ? exception.getError() : exception.getResponse();
    client.send(JSON.stringify({ event: 'error', pattern: socket.getPattern(), kind: host.getType(), error, details: error instanceof Object ? { ...error } : { message: error }, message: exception.message }));
  }
}

@Catch(NotFoundException)
class NotFoundFilter extends BaseWsExceptionFilter {
  catch(exception: NotFoundException, host: ArgumentsHost): void {
    super.catch(new WsException(`not found: ${exception.message}`), host);
  }
}

@Catch()
class RestFilter extends BaseWsExceptionFilter {}

@UseFilters(RestFilter, AnswerFilter)
@WebSocketGateway({ path: '/errors' })
export class ErrorsGateway {
  @UsePipes(
    new ValidationPipe({
      whitelist: true,
      forbidNonWhitelisted: true,
      exceptionFactory: (errors) => {
        console.log(errors);
        return new WsException({ fields: errors.map((error) => ({ name: error.property, errors: Object.values(error.constraints ?? {}) })) });
      },
    }),
  )
  @SubscribeMessage('order')
  order(@MessageBody() order: OrderDto): string {
    return `${order.count} of ${order.item}`;
  }

  @UsePipes(new ValidationPipe({ whitelist: true }))
  @SubscribeMessage('stripped')
  stripped(@MessageBody() order: OrderDto): OrderDto {
    return order;
  }

  @SubscribeMessage('ws')
  ws(): void {
    throw new WsException('a text');
  }

  @SubscribeMessage('ws-object')
  wsObject(): void {
    throw new WsException({ message: 'an object', code: 5 });
  }

  @SubscribeMessage('http')
  http(): void {
    throw new BadRequestException(['a', 'b']);
  }

  @UseFilters(NotFoundFilter)
  @SubscribeMessage('missing')
  missing(): void {
    throw new NotFoundException('no order');
  }

  @SubscribeMessage('error')
  error(): void {
    throw new TypeError('a mistake');
  }

  @SubscribeMessage('caught')
  caught(@MessageBody() text: string): string {
    try {
      throw new WsException(text);
    } catch (error) {
      if (error instanceof WsException) return `${error.name}: ${error.message}, ${JSON.stringify(error.getError())}`;
      throw error;
    }
  }
}
