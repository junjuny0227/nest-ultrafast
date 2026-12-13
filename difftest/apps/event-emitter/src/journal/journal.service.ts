import { Injectable } from '@nestjs/common';

// What the listeners did, in order: printed as it happens and kept until read.
@Injectable()
export class JournalService {
  private lines: string[] = [];

  add(line: string) {
    console.log(line);
    this.lines.push(line);
  }

  take() {
    const lines = this.lines;
    this.lines = [];
    return lines;
  }
}
