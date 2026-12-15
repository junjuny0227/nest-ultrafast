import { Controller, Get, Post, Req, UseGuards } from '@nestjs/common';
import { AuthGuard } from '@nestjs/passport';
import { AnyNestedGuard, AnyRawGuard } from '../guards/lenient-edge.guard';

/** Payloads and fields that make jsonwebtoken or passport-local throw, or not. */
@Controller('edge')
export class EdgeController {
  @UseGuards(AuthGuard('raw'))
  @Get('raw')
  raw(@Req() req: any) {
    return req.user;
  }

  @UseGuards(AnyRawGuard)
  @Get('raw-any')
  rawAny(@Req() req: any) {
    return req.user;
  }

  @UseGuards(AuthGuard('string-algorithms'))
  @Get('string-algorithms')
  stringAlgorithms(@Req() req: any) {
    return req.user;
  }

  @UseGuards(AuthGuard('nested-local'))
  @Post('nested')
  nested(@Req() req: any) {
    return req.user;
  }

  @UseGuards(AnyNestedGuard)
  @Post('nested-any')
  nestedAny(@Req() req: any) {
    return req.user;
  }
}
