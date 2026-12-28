//! The gateways of the native backend ([`lir::Gateway`]): `boot::Plan::gateways`.

use nest_ultrafast_lir as lir;

use super::{Enhancers, Functions, Names, metadata_code, params_code};
use crate::packages;

/// The field `gateways` of the runtime's `boot::Plan`. What `main()` made and the routes
/// need too (the DTOs, the schemas, the `new X()` enhancers) is cloned, so this comes
/// before the field `routes`.
pub(super) fn plan_code(
    program: &lir::Program,
    names: &Names,
    functions: &Functions<'_>,
) -> Result<String, String> {
    let Some(releases) = &program.gateway_releases else {
        return Ok("        gateways: None,".to_owned());
    };
    let mut enhancers = Enhancers {
        names,
        program,
        made: Vec::new(),
        lines: Vec::new(),
    };
    let mut gateways = Vec::new();
    for gateway in &program.gateways {
        gateways.push(gateway_code(gateway, &mut enhancers, names, functions)?);
    }
    let shared = (0..program.dtos.len())
        .map(|i| format!("dto_{i}"))
        .chain((0..program.schemas.len()).map(|i| format!("schema_{i}")))
        .chain((0..program.instances.len()).map(|i| format!("new_{i}")));
    let shared: String = shared
        .map(|name| format!("let {name} = Arc::clone(&{name}); "))
        .collect();
    let mut out = format!(
        "        gateways: {{ {shared}Some(Box::new(move |container: &Container| -> Result<(Vec<gateway::Gateway>, gateway::Releases), Thrown> {{\n"
    );
    for line in &enhancers.lines {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(&format!(
        "            Ok((vec![{}], {}))\n        }})) }},",
        gateways.join(", "),
        releases_code(releases)
    ));
    Ok(out)
}

fn gateway_code<'a>(
    gateway: &'a lir::Gateway,
    enhancers: &mut Enhancers<'a>,
    names: &Names,
    functions: &Functions<'_>,
) -> Result<String, String> {
    let instance = format!(
        "container.provider::<{}>({}, {})",
        names.types[gateway.class as usize], gateway.module, gateway.class
    );
    // `move |args: Vec<Value>| instance.method(args[0], ...)`: Rust checks the number of
    // arguments, and Nest passes more or fewer than the method takes.
    let method = |id: lir::FuncId| -> Result<String, String> {
        let ident = names.methods[id as usize]
            .as_deref()
            .ok_or("a function of a gateway that is not a method")?;
        let args: Vec<String> = (0..functions.function(id).params)
            .map(|i| format!("args.get({i}).cloned().unwrap_or(Value::Undefined)"))
            .collect();
        Ok(format!(
            "{{ let e = {instance}; Box::new(move |args: Vec<Value>| {{ let _ = &args; e.{ident}({}) }}) }}",
            args.join(", ")
        ))
    };
    let argument = |id: Option<lir::FuncId>| match id {
        Some(id) => Ok(format!("{}?", functions.thunk(id)?)),
        None => Ok::<_, String>("Value::Undefined".to_owned()),
    };
    let hook = |hook: &lir::GatewayHook, enhancers: &Enhancers<'_>| {
        Ok::<_, String>(format!(
            "Some(gateway::Hook {{ call: {}, filters: {} }})",
            method(hook.function)?,
            filters_code(&hook.filters, enhancers)?
        ))
    };
    let optional = |given: &Option<lir::GatewayHook>, enhancers: &Enhancers<'_>| match given {
        Some(given) => hook(given, enhancers),
        None => Ok("None".to_owned()),
    };
    let after_init = gateway.after_init.map(|function| lir::GatewayHook {
        function,
        filters: Vec::new(),
    });
    let set_server = match gateway.set_server {
        Some(id) => format!(
            "{{ let set: Box<dyn Fn(Vec<Value>) -> Outcome + Send + Sync> = {}; Box::new(move |server: &Value| set(vec![server.clone()]).map(drop)) }}",
            method(id)?
        ),
        None => "Box::new(|_: &Value| Ok(()))".to_owned(),
    };
    let mut handlers = Vec::new();
    for handler in &gateway.handlers {
        // One by one: LLVM's time for a list literal grows with the square of its length.
        handlers.push(format!(
            "handlers.push(gateway::MessageHandler {{ message: {}?, handler: Arc::new(Handler {{ route: Arc::new(RouteInfo {{ class_name: {:?}, handler_name: {:?}, class_metadata: {}, handler_metadata: {} }}), guards: {}, interceptors: {}, params: {}, arity: {}, call: {} }}), filters: {}, acknowledges: {} }});",
            functions.thunk(handler.message)?,
            gateway.name,
            handler.handler_name,
            metadata_code(&handler.class_metadata, functions)?,
            metadata_code(&handler.handler_metadata, functions)?,
            enhancers.list(packages::Kind::Guard, &handler.guards)?,
            enhancers.list(packages::Kind::Interceptor, &handler.interceptors)?,
            params_code(&handler.params, enhancers, functions)?,
            handler.arity,
            method(handler.handler)?,
            filters_code(&handler.filters, enhancers)?,
            handler.acknowledges
        ));
    }
    let handlers = match handlers.as_slice() {
        [] => "Vec::new()".to_owned(),
        list => format!(
            "{{ let mut handlers = Vec::new(); {} handlers }}",
            list.join(" ")
        ),
    };
    Ok(format!(
        "gateway::Gateway {{ name: {:?}, port: {}, options: {}, set_server: {set_server}, after_init: {}, handle_connection: {}, handle_disconnect: {}, handlers: {} }}",
        gateway.name,
        argument(gateway.port)?,
        argument(gateway.options)?,
        optional(&after_init, enhancers)?,
        optional(&gateway.handle_connection, enhancers)?,
        optional(&gateway.handle_disconnect, enhancers)?,
        handlers
    ))
}

fn filters_code(filters: &[lir::Filter], enhancers: &Enhancers<'_>) -> Result<String, String> {
    let mut out = Vec::new();
    for filter in filters {
        let (instance, call) = enhancers.method_call(&filter.filter)?;
        let catches: Vec<String> = filter.catches.iter().map(|c| format!("{c:?}")).collect();
        out.push(format!(
            "gateway::Filter {{ catches: vec![{}], call: {{ let e = {instance}; Box::new(move |v: Value, ctx: &Arc<ExecutionContext>| {{ let _ = (&v, ctx); {call} }}) }} }}",
            catches.join(", ")
        ));
    }
    Ok(format!("vec![{}]", out.join(", ")))
}

fn releases_code(r: &lir::GatewayReleases) -> String {
    let ws = format!(
        "nest_ultrafast_runtime::ws::Releases {{ answers_426: {}, clean_refusals: {}, refused_close_stays_open: {}, pong_limit: {}, exact_version: {}, upgrade_on_426: {}, allow_on_405: {}, probes_send_buffer: {}, cuts_own_ports: {} }}",
        r.answers_426,
        r.clean_refusals,
        r.refused_close_stays_open,
        r.pong_limit,
        r.exact_version,
        r.upgrade_on_426,
        r.allow_on_405,
        r.probes_send_buffer,
        r.cuts_own_ports,
    );
    let socket_io = r.socket_io.map_or_else(
        || "None".to_owned(),
        |r| {
            format!(
                "Some(gateway::SocketIo {{ strict_payloads: {}, refuses_nested_paths: {}, remembers_disconnects: {} }})",
                r.strict_payloads, r.refuses_nested_paths, r.remembers_disconnects
            )
        },
    );
    format!(
        "gateway::Releases {{ plain_parameters: {}, direct_interceptors: {}, normalized_paths: {}, streams_drop_data: {}, skips_interceptors: {}, drops_waiting: {}, ws: {ws}, socket_io: {socket_io} }}",
        r.plain_parameters,
        r.direct_interceptors,
        r.normalized_paths,
        r.streams_drop_data,
        r.skips_interceptors,
        r.drops_waiting,
    )
}
