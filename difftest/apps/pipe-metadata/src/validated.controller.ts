import { Body, Controller, Post, UsePipes, ValidationPipe } from '@nestjs/common';
import type { TypeOnlyDto } from './dto';

/** `ValidationPipe` makes a `new Function()` for a DTO that is imported as a type. */
@Controller('validated')
export class ValidatedController {
  @Post('fields')
  fields(@Body(new ValidationPipe({ transform: true })) dto: TypeOnlyDto) {
    return { type: typeof dto, age: dto.age, own: Object.keys(dto), copy: { ...dto } };
  }

  // Without the list's own keys: before 12.5.0 Nest leaves `constructor` among them.
  @Post('list')
  list(@Body(new ValidationPipe({ transform: true })) dto: TypeOnlyDto) {
    return { type: typeof dto, dto, list: [dto] };
  }

  @UsePipes(new ValidationPipe({ whitelist: true, transform: true }))
  @Post('whole')
  whole(@Body() dto: TypeOnlyDto) {
    return dto;
  }

  @Post('inside')
  inside(@Body(new ValidationPipe({ transform: true })) dto: TypeOnlyDto) {
    console.log(dto, [dto]);
    return { dto, list: [dto], json: JSON.stringify({ dto }), text: String(dto) };
  }

  @Post('whitelist')
  whitelist(@Body(new ValidationPipe({ whitelist: true })) dto: TypeOnlyDto) {
    return { type: typeof dto, age: dto.age };
  }

  @Post('unknown-values')
  unknownValues(@Body(new ValidationPipe({ forbidUnknownValues: true })) dto: TypeOnlyDto) {
    return dto;
  }

  // Only what TypeScript calls a global class: made, looked at and dropped.
  @Post('map')
  map(@Body(new ValidationPipe()) value: Map<string, number>) {
    return value;
  }

  @Post('error')
  error(@Body(new ValidationPipe()) value: Error) {
    return value;
  }
}
