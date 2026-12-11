import { Injectable } from '@nestjs/common';
import { AService } from './a.service';

@Injectable()
export class BService {
  constructor(private readonly a: AService) {}
}
