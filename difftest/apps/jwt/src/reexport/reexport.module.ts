import { Controller, Get, Module } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';
import { TokensModule } from '../tokens/tokens.module';

@Controller('reexport')
export class ReexportController {
  constructor(private readonly jwt: JwtService) {}

  @Get('sign')
  sign() {
    return { token: this.jwt.sign({ via: 'reexport' }) };
  }
}

// Imports TokensModule, which re-exports its JwtModule.register().
@Module({
  imports: [TokensModule],
  controllers: [ReexportController],
})
export class ReexportModule {}
