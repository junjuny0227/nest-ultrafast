import { Injectable, PipeTransform } from '@nestjs/common';
import { ShapeDto } from '../cycles/shape.dto';

/** Makes the body contain itself, as `kind` says, or hold one object twice. */
@Injectable()
export class CyclePipe implements PipeTransform {
  transform(body: ShapeDto): unknown {
    switch (body.kind) {
      case 'self':
        body.held = body;
        break;
      case 'list':
        body.held = [1, [body]];
        break;
      case 'set':
        body.held = new Set<unknown>([body]);
        break;
      case 'two': {
        const other: { name: string; back?: unknown } = { name: 'other' };
        other.back = { body };
        body.held = other;
        break;
      }
      case 'top': {
        const list: unknown[] = [body];
        list.push(list);
        return list;
      }
      case 'shared': {
        const shared = { n: [1, { deep: null }] };
        body.held = [shared, shared, { again: shared }];
        break;
      }
    }
    return body;
  }
}
