import { Injectable } from '@nestjs/common';
import { AuthGuard } from '@nestjs/passport';

@Injectable()
export class EmptyLocalGuard extends AuthGuard('local') {}
