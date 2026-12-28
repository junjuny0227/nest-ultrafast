import { ArgumentMetadata, BadRequestException, Injectable, PipeTransform } from '@nestjs/common';
import { CreateDto, ExtendedDto } from './dto';

/** Validates only where there is a type to validate against. */
@Injectable()
export class GuardedPipe implements PipeTransform {
  transform(value: any, { metatype }: ArgumentMetadata) {
    if (!metatype) return value;
    if (typeof value.age !== 'number') throw new BadRequestException('Validation failed');
    return value;
  }
}

/** The `toValidate()` of the ValidationPipe in Nest's documentation. */
@Injectable()
export class ToValidatePipe implements PipeTransform {
  transform(value: any, { metatype }: ArgumentMetadata) {
    if (!metatype || !this.toValidate(metatype)) return { skipped: value };
    return { validated: metatype.name };
  }

  private toValidate(metatype: Function): boolean {
    const types: Function[] = [String, Boolean, Number, Array, Object];
    return !types.includes(metatype);
  }
}

/** The type of the parameter and the metadata's keys, whatever way they are read. */
@Injectable()
export class NamePipe implements PipeTransform {
  transform(_value: any, { metatype, ...rest }: any) {
    return [typeof metatype, metatype?.name, Object.keys(rest)];
  }
}

export abstract class ReadingPipe {
  transform(_value: unknown, metadata: ArgumentMetadata) {
    const { metatype: type = null, data } = metadata;
    return this.read({ type, data, copy: { ...metadata }, metadata });
  }

  read(what: any) {
    return {
      same: [what.type === what.copy.metatype, what.metadata['metatype'] === what.type, helper(what.metadata)],
      json: JSON.stringify(what.copy),
      data: what.data,
    };
  }
}

function helper({ metatype }: ArgumentMetadata): string {
  switch (metatype) {
    case String:
      return 'a string';
    case Number:
      return 'a number';
    case CreateDto:
      return 'a CreateDto';
    default:
      return metatype === ExtendedDto ? 'an ExtendedDto' : 'something else';
  }
}

@Injectable()
export class InheritedPipe extends ReadingPipe implements PipeTransform {}

@Injectable()
export class PrintPipe implements PipeTransform {
  transform(value: unknown, metadata: ArgumentMetadata) {
    console.log(metadata);
    console.log(metadata.metatype, [metadata.metatype]);
    return value;
  }
}
