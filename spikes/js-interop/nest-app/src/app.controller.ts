import { BadRequestException, Body, Controller, Get, Post, Query } from '@nestjs/common';
import { z } from 'zod';
import { v5 as uuidv5 } from 'uuid';
import * as jwt from 'jsonwebtoken';

// The same schema, namespace, secret and issued-at as the spike's js/entry.js.
const NAMESPACE = '6ba7b811-9dad-11d1-80b4-00c04fd430c8';
const SECRET = 'spike-secret-0123456789abcdef';
const IAT = 1765000000;

const User = z.object({
  name: z.string().min(2).max(40),
  email: z.email(),
  age: z.number().int().min(0).max(150).optional(),
  tags: z.array(z.string().min(1)).max(3).default([]),
});

@Controller()
export class AppController {
  @Post('users')
  createUser(@Body() body: unknown) {
    const r = User.safeParse(body);
    if (!r.success) {
      throw new BadRequestException(r.error.issues.map((i) => `${i.path.join('.') || '(root)'}: ${i.message}`));
    }
    return { id: uuidv5(r.data.email, NAMESPACE), ...r.data };
  }

  @Get('token')
  token(@Query('sub') sub: string) {
    return { token: jwt.sign({ sub, scope: 'read', iat: IAT }, SECRET, { algorithm: 'HS256', expiresIn: '1h' }) };
  }
}
