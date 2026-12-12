import { ArgumentMetadata, Injectable, PipeTransform } from '@nestjs/common';
import { TraceService } from '../core/trace.service';

/** A pipe class with a dependency: records each value it sees and tags query values. */
@Injectable()
export class TagPipe implements PipeTransform {
  constructor(private readonly trace: TraceService) {}

  transform(value: unknown, metadata: ArgumentMetadata) {
    this.trace.add(`pipe:tag ${metadata.type} ${metadata.data}`);
    return metadata.type === 'query' ? `${value}#` : value;
  }
}
