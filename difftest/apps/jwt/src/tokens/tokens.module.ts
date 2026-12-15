import { Module } from '@nestjs/common';
import { JwtModule } from '@nestjs/jwt';
import { TOKENS_SECRET } from '../secrets';
import { TokensController } from './tokens.controller';

@Module({
  imports: [
    JwtModule.register({
      secret: TOKENS_SECRET,
      signOptions: { expiresIn: '1h', issuer: 'difftest' },
      verifyOptions: { issuer: 'difftest' },
    }),
  ],
  controllers: [TokensController],
  // Re-exports the JwtModule it imports: an importing module gets this JwtService.
  exports: [JwtModule],
})
export class TokensModule {}
