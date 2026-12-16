import { Body, Controller, Get, Post, Query } from '@nestjs/common';
import { VariablesService } from './variables.service.js';

@Controller('variables')
export class VariablesController {
  constructor(private readonly variables: VariablesService) {}

  @Get()
  getAll(@Query('scope') scope?: string, @Query('workflowId') workflowId?: string) {
    return this.variables.getAll(scope, workflowId);
  }

  @Get('secret-links')
  secretLinks() {
    return this.variables.secretLinks();
  }

  @Post()
  create(@Body() body: { name: string; scope: string; workflowId?: string }) {
    return this.variables.create(body);
  }
}
