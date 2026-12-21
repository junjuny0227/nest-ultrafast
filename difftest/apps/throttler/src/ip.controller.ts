import { Controller, Get, Ip } from '@nestjs/common';
import { Throttle } from '@nestjs/throttler';

// One request per tracker: IPv6 addresses count per /64, IPv4-mapped and NAT64
// addresses as their IPv4 address.
@Throttle({ default: { limit: 1, ttl: 60_000 } })
@Controller('ip')
export class IpController {
  @Get('v6')
  v6(@Ip() ip: string) {
    return { ip };
  }

  @Get('mapped')
  mapped(@Ip() ip: string) {
    return { ip };
  }

  @Get('nat64')
  nat64(@Ip() ip: string) {
    return { ip };
  }

  @Get('other')
  other(@Ip() ip: string) {
    return { ip };
  }
}
