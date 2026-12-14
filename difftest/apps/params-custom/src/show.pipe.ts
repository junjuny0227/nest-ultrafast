import { ArgumentMetadata, Injectable, PipeTransform } from '@nestjs/common';

/** Shows what a pipe gets for a custom decorator's value. */
@Injectable()
export class ShowPipe implements PipeTransform {
  transform(value: unknown, metadata: ArgumentMetadata) {
    return { value, type: metadata.type, data: metadata.data ?? 'none' };
  }
}
