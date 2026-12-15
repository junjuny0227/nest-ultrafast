import { Body, Controller, Post } from '@nestjs/common';
import { URL as NodeURL } from 'node:url';

/**
 * `new URL(input, base)` with every getter, `toString`/`toJSON`/JSON, `Invalid URL`,
 * `URL.canParse`, `URLSearchParams` from a string, a record and pairs with
 * `append/set/delete/get/getAll/has/toString/size`, and `url.searchParams` writing back
 * into the URL.
 */
@Controller('urls')
export class UrlsController {
  @Post('parse')
  parse(@Body() body: { input: string; base?: string }) {
    try {
      const url = body.base === undefined ? new URL(body.input) : new NodeURL(body.input, body.base);
      return {
        href: url.href,
        origin: url.origin,
        protocol: url.protocol,
        username: url.username,
        password: url.password,
        host: url.host,
        hostname: url.hostname,
        port: url.port,
        pathname: url.pathname,
        search: url.search,
        hash: url.hash,
        string: url.toString(),
        json: url.toJSON(),
        template: `${url}`,
        params: url.searchParams.toString(),
        size: url.searchParams.size,
        same: url.searchParams === url.searchParams,
        canParse: URL.canParse(body.input, body.base),
      };
    } catch (e) {
      return { error: e instanceof TypeError ? e.message : 'other', canParse: URL.canParse(body.input, body.base) };
    }
  }

  @Post('raw')
  raw(@Body() body: { input: string }) {
    return { url: new URL(body.input), list: [new URL(body.input)] };
  }

  @Post('params')
  params(@Body() body: { init?: any; ops: any[] }) {
    const params = body.init === undefined ? new URLSearchParams() : new URLSearchParams(body.init);
    const results: any[] = [];
    for (const op of body.ops) {
      switch (op[0]) {
        case 'append':
          params.append(op[1], op[2]);
          break;
        case 'set':
          params.set(op[1], op[2]);
          break;
        case 'delete':
          if (op.length > 2) params.delete(op[1], op[2]);
          else params.delete(op[1]);
          break;
        case 'get':
          results.push(params.get(op[1]));
          break;
        case 'getAll':
          results.push(params.getAll(op[1]));
          break;
        default:
          results.push(op.length > 2 ? params.has(op[1], op[2]) : params.has(op[1]));
      }
    }
    return { results, string: params.toString(), template: `${params}`, size: params.size, json: JSON.stringify(params), copy: new URLSearchParams(params).toString() };
  }

  @Post('search')
  search(@Body() body: { input: string; ops: any[] }) {
    const url = new URL(body.input);
    const steps: string[] = [];
    for (const op of body.ops) {
      if (op[0] === 'set') url.searchParams.set(op[1], op[2]);
      else if (op[0] === 'append') url.searchParams.append(op[1], op[2]);
      else url.searchParams.delete(op[1]);
      steps.push(url.href);
    }
    return { steps, search: url.search, href: url.toString() };
  }

  @Post('query')
  query(@Body() body: { from: string; to: string; extra?: string }) {
    const query = new URLSearchParams({ from: body.from, to: body.to });
    if (body.extra !== undefined) query.append('extra', body.extra);
    return `/api/report?${query}`;
  }
}
