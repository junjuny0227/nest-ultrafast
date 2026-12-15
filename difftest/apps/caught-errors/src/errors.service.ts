import { BadRequestException, ForbiddenException, HttpException, Injectable, NotFoundException, UnauthorizedException } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';

/** Throws the error `kind` names. */
@Injectable()
export class ErrorsService {
  constructor(private readonly jwt: JwtService) {}

  fail(kind: string): string {
    switch (kind) {
      // The application's own errors.
      case 'error':
        throw new Error('boom');
      case 'empty':
        throw new Error();
      case 'lines':
        throw new Error('line one\nline two');
      case 'colon':
        throw new Error('a: b');
      case 'type':
        throw new TypeError('bad type');
      case 'range':
        throw new RangeError('out of range');
      // Nest's exceptions.
      case 'not-found':
        throw new NotFoundException();
      case 'bad-request':
        throw new BadRequestException('x is wrong');
      case 'bad-list':
        throw new BadRequestException(['a', 'b']);
      case 'unauthorized':
        throw new UnauthorizedException('Session no longer valid');
      case 'forbidden-options':
        throw new ForbiddenException('no access', { description: 'Nope', cause: 'policy' });
      case 'http-object':
        throw new HttpException({ code: 7, detail: { deep: { deeper: { deepest: [1, 2] } } } }, 418);
      case 'http-string':
        throw new HttpException('teapot', 418);
      case 'http-empty':
        throw new HttpException('', 400);
      // jsonwebtoken's errors, through JwtService.
      case 'jwt-malformed':
        this.jwt.verify('not-a-token');
        break;
      case 'jwt-expired':
        this.jwt.verify(this.jwt.sign({ sub: 'u1', iat: 1600000000, exp: 1600000600 }));
        break;
      case 'jwt-nbf':
        this.jwt.verify(this.jwt.sign({ sub: 'u1', iat: 1600000000, nbf: 4102444800 }));
        break;
      case 'jwt-max-age':
        this.jwt.verify(this.jwt.sign({ sub: 'u1', iat: 1600000000 }), { maxAge: '1h' });
        break;
      case 'jwt-signature':
        this.jwt.verify(this.jwt.sign({ sub: 'u1' }), { secret: 'another-secret' });
        break;
      // A TypeError V8 throws (its text is V8's).
      case 'v8': {
        const items: { name: string }[] = [];
        return items[0].name;
      }
    }
    return `no error for ${kind}`;
  }
}
