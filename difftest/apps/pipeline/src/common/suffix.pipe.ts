import { ArgumentMetadata, Injectable, PipeTransform } from '@nestjs/common';

/** A parameter pipe instance (`new SuffixPipe()`). */
@Injectable()
export class SuffixPipe implements PipeTransform<string> {
  transform(value: string, metadata: ArgumentMetadata) {
    return `${value}+${metadata.type}:${metadata.data}`;
  }
}
