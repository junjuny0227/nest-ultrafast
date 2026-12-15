import { Body, Controller, Post } from '@nestjs/common';

@Controller('setters')
export class SettersController {
  /** `date[op](...a)` on `new Date(t)`: what it returns and the date it leaves. */
  @Post()
  set(@Body() body: { t: any; op: string; a: any[] }) {
    const date = new Date(body.t);
    const a = body.a;
    let result = -1;
    switch (`${body.op}/${a.length}`) {
      case 'setTime/1':
        result = date.setTime(a[0]);
        break;
      case 'setMilliseconds/1':
        result = date.setMilliseconds(a[0]);
        break;
      case 'setUTCMilliseconds/1':
        result = date.setUTCMilliseconds(a[0]);
        break;
      case 'setSeconds/1':
        result = date.setSeconds(a[0]);
        break;
      case 'setSeconds/2':
        result = date.setSeconds(a[0], a[1]);
        break;
      case 'setUTCSeconds/1':
        result = date.setUTCSeconds(a[0]);
        break;
      case 'setUTCSeconds/2':
        result = date.setUTCSeconds(a[0], a[1]);
        break;
      case 'setMinutes/1':
        result = date.setMinutes(a[0]);
        break;
      case 'setMinutes/2':
        result = date.setMinutes(a[0], a[1]);
        break;
      case 'setMinutes/3':
        result = date.setMinutes(a[0], a[1], a[2]);
        break;
      case 'setUTCMinutes/1':
        result = date.setUTCMinutes(a[0]);
        break;
      case 'setUTCMinutes/2':
        result = date.setUTCMinutes(a[0], a[1]);
        break;
      case 'setUTCMinutes/3':
        result = date.setUTCMinutes(a[0], a[1], a[2]);
        break;
      case 'setHours/1':
        result = date.setHours(a[0]);
        break;
      case 'setHours/2':
        result = date.setHours(a[0], a[1]);
        break;
      case 'setHours/3':
        result = date.setHours(a[0], a[1], a[2]);
        break;
      case 'setHours/4':
        result = date.setHours(a[0], a[1], a[2], a[3]);
        break;
      case 'setUTCHours/1':
        result = date.setUTCHours(a[0]);
        break;
      case 'setUTCHours/2':
        result = date.setUTCHours(a[0], a[1]);
        break;
      case 'setUTCHours/3':
        result = date.setUTCHours(a[0], a[1], a[2]);
        break;
      case 'setUTCHours/4':
        result = date.setUTCHours(a[0], a[1], a[2], a[3]);
        break;
      case 'setDate/1':
        result = date.setDate(a[0]);
        break;
      case 'setUTCDate/1':
        result = date.setUTCDate(a[0]);
        break;
      case 'setMonth/1':
        result = date.setMonth(a[0]);
        break;
      case 'setMonth/2':
        result = date.setMonth(a[0], a[1]);
        break;
      case 'setUTCMonth/1':
        result = date.setUTCMonth(a[0]);
        break;
      case 'setUTCMonth/2':
        result = date.setUTCMonth(a[0], a[1]);
        break;
      case 'setFullYear/1':
        result = date.setFullYear(a[0]);
        break;
      case 'setFullYear/2':
        result = date.setFullYear(a[0], a[1]);
        break;
      case 'setFullYear/3':
        result = date.setFullYear(a[0], a[1], a[2]);
        break;
      case 'setUTCFullYear/1':
        result = date.setUTCFullYear(a[0]);
        break;
      case 'setUTCFullYear/2':
        result = date.setUTCFullYear(a[0], a[1]);
        break;
      case 'setUTCFullYear/3':
        result = date.setUTCFullYear(a[0], a[1], a[2]);
        break;
    }
    return { result: String(result), time: String(date.getTime()), json: date.toJSON() };
  }
}
