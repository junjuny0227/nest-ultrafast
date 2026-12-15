import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { JwtModule } from '@nestjs/jwt';
import { AuthModule } from './auth/auth.module';
import { CallModule } from './call/call.module';
import { InjectedModule } from './injected/injected.module';
import { PlainModule } from './plain/plain.module';
import { ReexportModule } from './reexport/reexport.module';
import { GLOBAL_SECRET } from './secrets';
import { TokensModule } from './tokens/tokens.module';

@Module({
  imports: [
    ConfigModule.forRoot(),
    // Global: modules that do not import a JwtModule of their own get this JwtService.
    JwtModule.registerAsync({
      global: true,
      useFactory: async () => ({ secret: GLOBAL_SECRET, signOptions: { expiresIn: 120 } }),
    }),
    TokensModule,
    AuthModule,
    CallModule,
    PlainModule,
    ReexportModule,
    InjectedModule,
  ],
})
export class AppModule {}
