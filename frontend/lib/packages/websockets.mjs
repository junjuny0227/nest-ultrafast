// @nestjs/websockets (M24): what the application's code uses of it besides the decorators
// of a gateway (../gateways.mjs): `WsException` (thrown, `instanceof`, a caught one's
// `getError()`) and `BaseWsExceptionFilter`, whose `catch()` an exception filter of the
// application extends and calls (`super.catch(exception, host)`). Both are ported in
// crates/nest-ultrafast-runtime/src/gateway.rs.

import { FIXED_IN, WEBSOCKETS } from '../versions.mjs';

const HELP =
  'nest-ultrafast supports `throw new WsException(textOrObject)`, `instanceof WsException`, `getError()` of a caught one, and classes with `@Catch()` that extend `BaseWsExceptionFilter`';

export default {
  specifier: WEBSOCKETS.specifier,
  versions: WEBSOCKETS.versions,
  refusedBefore: { ...FIXED_IN.gateways, why: 'answers in other ways' },
  help: HELP,
  throwables: { WsException: { function: 'ws.exception', arguments: 1 } },
  errors: { WsException: [] },
  classBases: { BaseWsExceptionFilter: readFilter },
};

/** `class AllExceptionsFilter extends BaseWsExceptionFilter`. */
function readFilter(context, node) {
  const call = (exception, host) => ({ kind: 'baseWsFilter', exception, context: host });
  return {
    kind: 'filter',
    text: 'BaseWsExceptionFilter',
    className: 'BaseWsExceptionFilter',
    key: node.getText(),
    // Methods of the class that its `catch()` calls: replacing one changes what it does.
    members: new Set(['handleError', 'handleUnknownError', 'isExceptionObject']),
    requires: [],
    // Without a `catch()` of its own, the class has this one.
    methods: (id, own) =>
      own.has('catch')
        ? []
        : [{ name: 'catch', params: ['exception', 'host'], paramKinds: ['value', 'context'], async: false, body: [{ kind: 'expression', value: call({ kind: 'local', name: 'exception' }, 'host') }] }],
    superStatements: () => [],
    /** `super.catch(exception, host)`: the exception and the host that `catch()` got. */
    superCall(api, name, args, callee) {
      const [caught, host] = args.map((arg) => api.localOf(arg));
      const exception = caught?.kind === 'caught' ? { kind: 'local', name: caught.name } : args[0] && api.exception(args[0]);
      if (name !== 'catch' || args.length !== 2 || !exception || host?.kind !== 'context') {
        api.fail(callee, `\`super.${name}()\` of \`BaseWsExceptionFilter\` is supported as \`super.catch(exception, host)\` with the two parameters of \`catch()\`, or a \`new WsException(...)\` as the first, here`);
      }
      return call(exception, host.name);
    },
  };
}
