import { Body, Controller, Param, Patch } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import type { Repository } from 'typeorm';
import { UserEntity } from './user.entity.js';

@Controller('users')
export class UsersController {
  constructor(@InjectRepository(UserEntity) private readonly userRepository: Repository<UserEntity>) {}

  @Patch(':id/refresh-token')
  setRefreshTokenHash(@Param('id') userId: string, @Body() body: { tokenHash: string | null }) {
    return this.userRepository.createQueryBuilder().update(UserEntity).set({ refreshTokenHash: body.tokenHash }).where('id = :id', { id: userId }).execute();
  }

  @Patch(':id/mfa')
  async setMfaSecret(@Param('id') userId: string, @Body() body: { secret: string | null }) {
    await this.userRepository
      .createQueryBuilder()
      .update(UserEntity)
      .set({ mfaSecret: body.secret, mfaEnabled: false })
      .where('id = :id', { id: userId })
      .execute();
    return { ok: true };
  }

  @Patch(':id/mfa-enabled')
  async setMfaEnabled(@Param('id') userId: string, @Body() body: { enabled: boolean }) {
    const result = await this.userRepository.createQueryBuilder().update(UserEntity).set({ mfaEnabled: body.enabled }).where('id = :id', { id: userId }).execute();
    return { affected: result.affected };
  }
}
