import { Body, Controller, Post } from '@nestjs/common';

// Receivers typed `any` (or typed `string` but holding something else, as a JSON body
// can): the method is looked up on the value at run time, as V8 does.
@Controller('dynamic')
export class DynamicController {
  @Post('trim')
  trim(@Body() body: any) {
    return { trimmed: body.v.trim() };
  }

  @Post('to-string')
  toStringOf(@Body() body: any) {
    return { text: body.v.toString(), radix: body.v.toString(2) };
  }

  @Post('fixed')
  fixed(@Body() body: any) {
    return { fixed: body.v.toFixed(2) };
  }

  @Post('typed')
  typed(@Body() body: { name: string }) {
    return { upper: body.name.toUpperCase() };
  }

  @Post('includes')
  includes(@Body() body: any) {
    return { has: body.v.includes('a') };
  }
}
