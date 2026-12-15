import { Controller, Get, Param } from '@nestjs/common';
import { BaseRepository, LoudGreeter, UserRepository } from './repositories';
import { Cube, Shape, Square } from './shapes';

@Controller('inherit')
export class InheritController {
  constructor(
    private readonly users: UserRepository,
    private readonly greeter: LoudGreeter,
  ) {}

  @Get('users/:item')
  addUser(@Param('item') item: string) {
    return { added: this.users.add(item), described: this.users.describe(), instances: BaseRepository.instances, viaSubclass: UserRepository.instances };
  }

  @Get('base')
  base() {
    return this.users.viaBase();
  }

  @Get('greet/:name')
  greet(@Param('name') name: string) {
    return { text: this.greeter.greet(name) };
  }

  @Get('shapes')
  shapes() {
    const square = new Square(3);
    const cube = new Cube();
    const plain = new Shape('plain');
    return {
      square,
      cube,
      plain,
      squareIsShape: square instanceof Shape,
      cubeIsSquare: cube instanceof Square,
      cubeIsShape: cube instanceof Shape,
      plainIsSquare: plain instanceof Square,
      squareIsCube: square instanceof Cube,
      labels: [square.label, cube.label, plain.label],
      area: cube.area,
      kinds: Square.kinds,
    };
  }
}
