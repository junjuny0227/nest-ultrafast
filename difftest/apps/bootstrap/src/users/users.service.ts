import { Injectable } from '@nestjs/common';
import { AuditLog } from '../core/audit-log';
import { RoleEntity } from './role.entity';
import { UserEntity } from './user.entity';

@Injectable()
export class UsersService {
  private readonly users: UserEntity[] = [];

  constructor(private readonly audit: AuditLog) {}

  onModuleInit() {
    this.audit.record('UsersService.onModuleInit');
    this.users.push(
      new UserEntity({ id: 1, firstName: 'Kamil', lastName: 'Mysliwiec', password: 'secret', role: new RoleEntity({ id: 1, name: 'admin' }) }),
    );
  }

  onModuleDestroy() {
    console.log(`UsersService.onModuleDestroy users=${this.users.length}`);
  }

  onApplicationShutdown(signal?: string) {
    console.log(`UsersService.onApplicationShutdown ${signal}`);
  }

  create(firstName: string, lastName: string, role: string, nickname: string) {
    const user = new UserEntity({
      id: this.users.length + 1,
      lastName,
      firstName,
      password: `${firstName}-pw`,
      role: new RoleEntity({ name: role, id: 2 }),
      nickname,
    });
    this.users.push(user);
    return user;
  }

  all() {
    return this.users;
  }

  find(id: number) {
    return this.users.find((user) => user.id === id);
  }
}
