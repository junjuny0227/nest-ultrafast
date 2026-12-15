import { Injectable } from '@nestjs/common';

export interface User {
  id: string;
  email: string;
  password: string;
  name: string;
}

@Injectable()
export class UsersService {
  private readonly users: User[] = [
    { id: 'u1', email: 'ann@example.com', password: 'secret-1', name: 'Ann' },
    { id: 'u2', email: 'bob@example.com', password: 'secret-2', name: 'Bob' },
  ];

  findByEmail(email: string): User | undefined {
    return this.users.find((user) => user.email === email);
  }
}
