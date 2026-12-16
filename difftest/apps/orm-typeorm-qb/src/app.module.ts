import { Module } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { TypeOrmModule } from '@nestjs/typeorm';
import { Article } from './article.entity.js';
import { ArticleService } from './article.service.js';
import { ArticlesController } from './articles.controller.js';
import { Blog } from './blog.entity.js';
import { Category } from './category.entity.js';
import { QbController } from './qb.controller.js';
import { RunEntity } from './run.entity.js';
import { RunsController } from './runs.controller.js';
import { UserEntity } from './user.entity.js';
import { UsersController } from './users.controller.js';
import { VariableEntity } from './variable.entity.js';
import { VariablesController } from './variables.controller.js';
import { VariablesService } from './variables.service.js';

@Module({
  imports: [
    ConfigModule.forRoot(),
    TypeOrmModule.forRootAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: (config: ConfigService) => ({
        type: 'postgres',
        url: config.getOrThrow<string>('DATABASE_URL'),
        entities: [Category, Blog, Article, VariableEntity, RunEntity, UserEntity],
        synchronize: false,
      }),
    }),
    TypeOrmModule.forFeature([Category, Blog, Article, VariableEntity, RunEntity, UserEntity]),
  ],
  controllers: [ArticlesController, VariablesController, RunsController, UsersController, QbController],
  providers: [ArticleService, VariablesService],
})
export class AppModule {}
