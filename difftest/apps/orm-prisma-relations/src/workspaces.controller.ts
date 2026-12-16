import { Controller, Get, Param, ParseIntPipe, Query } from '@nestjs/common';
import { WorkspacesService } from './workspaces.service.js';

@Controller('workspaces')
export class WorkspacesController {
  constructor(private readonly workspaces: WorkspacesService) {}

  @Get('counts')
  counts() {
    return this.workspaces.counts();
  }

  @Get('latest-sessions')
  latestSessions() {
    return this.workspaces.latestSessions();
  }

  @Get('member-pages/:cursor')
  memberPages(@Param('cursor') cursor: string) {
    return this.workspaces.memberPages(cursor);
  }

  @Get('role-sets')
  roleSets() {
    return this.workspaces.roleSets();
  }

  @Get('shared-users')
  sharedUsers() {
    return this.workspaces.sharedUsers();
  }

  @Get('count-all')
  countAll() {
    return this.workspaces.countAll();
  }

  @Get('role-stats')
  roleStats() {
    return this.workspaces.roleStats();
  }

  @Get('distinct-roles')
  distinctRoles() {
    return this.workspaces.distinctRoles();
  }

  @Get('distinct-page/:take')
  distinctPage(@Param('take', ParseIntPipe) take: number) {
    return this.workspaces.distinctPage(take);
  }

  @Get('after/:cursor')
  after(@Param('cursor') cursor: string, @Query('take') take = '2') {
    return this.workspaces.pageAfter(cursor, Number(take));
  }

  @Get('filters/:kind')
  filters(@Param('kind') kind: string) {
    return this.workspaces.filters(kind);
  }

  @Get('accounts/:id')
  account(@Param('id') id: string) {
    return this.workspaces.account(id);
  }

  @Get('owned/:userId')
  owned(@Param('userId') userId: string) {
    return this.workspaces.owned(userId);
  }

  @Get('shares/:a/:b')
  shares(@Param('a') a: string, @Param('b') b: string) {
    return this.workspaces.shares(a, b);
  }

  @Get('invitations/:id')
  invitation(@Param('id') id: string) {
    return this.workspaces.invitation(id);
  }

  @Get('invitations/:id/brief')
  invitationBrief(@Param('id') id: string) {
    return this.workspaces.invitationBrief(id);
  }

  @Get('projects/:id')
  project(@Param('id') id: string, @Query('user') user: string) {
    return this.workspaces.project(id, user);
  }

  @Get(':id')
  workspace(@Param('id') id: string) {
    return this.workspaces.workspace(id);
  }

  @Get(':id/members')
  members(@Param('id') id: string, @Query('page') page = '1', @Query('limit') limit = '10') {
    return this.workspaces.members(id, Number(page), Number(limit));
  }

  @Get(':id/members-by-name')
  membersByName(@Param('id') id: string) {
    return this.workspaces.membersByName(id);
  }

  @Get(':id/administrators')
  administrators(@Param('id') id: string) {
    return this.workspaces.administrators(id);
  }

  @Get(':id/projects')
  projects(@Param('id') id: string, @Query('members') members?: string) {
    return this.workspaces.projects(id, members === 'yes');
  }

  @Get(':id/invitations')
  invitations(@Param('id') id: string) {
    return this.workspaces.invitations(id);
  }

  @Get(':id/memberships')
  memberships(@Param('id') id: string) {
    return this.workspaces.memberships(id);
  }
}
