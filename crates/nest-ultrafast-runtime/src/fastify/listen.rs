//! `FastifyAdapter.listen()`: the port as it reads it, and the addresses Fastify binds.
//! Without a host, that is every address of `localhost`, not every interface.

use std::{io, net::SocketAddr};

use tokio::net::TcpListener;

use crate::js::{self, Value};

/// The port of `app.listen(port)`: `+port`, a string that is no number being a Unix
/// socket's path. An error is the message of the start that fails.
pub(crate) fn port(value: &Value) -> Result<u16, String> {
    if let Value::Null = value {
        return Err("TypeError: Cannot read properties of null (reading 'host')".to_owned());
    }
    if let Value::Array(_) | Value::Object(_) = value {
        return Err(
            "an object as the port of `app.listen()` is not supported on Fastify".to_owned(),
        );
    }
    let number = match js::to_number(value) {
        Ok(Value::Number(number)) => number,
        _ => f64::NAN,
    };
    if let Value::String(text) = value
        && number.is_nan()
    {
        return Err(format!(
            "the port {:?} is no number, so Fastify would listen on a Unix socket of that name, which the binary does not do",
            text.to_string_lossy()
        ));
    }
    if number.fract() == 0.0 && (0.0..=65535.0).contains(&number) {
        return Ok(number as u16);
    }
    Err(format!(
        "RangeError [ERR_SOCKET_BAD_PORT]: Options.port should be >= 0 and < 65536. Received {}.",
        Value::Number(number)
            .to_js_string()
            .map(|text| text.to_string_lossy())
            .unwrap_or_default()
    ))
}

/// The listeners of `app.listen(port, host)`, the server's own first. `localhost` binds
/// each of its addresses, the later ones as far as they can be bound.
pub(crate) async fn bind(port: u16, host: Option<&str>) -> io::Result<Vec<TcpListener>> {
    let host = host.unwrap_or("localhost");
    if host != "localhost" {
        return Ok(vec![TcpListener::bind((host, port)).await?]);
    }
    let mut addresses: Vec<SocketAddr> = Vec::new();
    for address in tokio::net::lookup_host((host, port)).await? {
        if !addresses.contains(&address) {
            addresses.push(address);
        }
    }
    let mut addresses = addresses.into_iter();
    let first = addresses
        .next()
        .ok_or_else(|| io::Error::other("localhost has no address"))?;
    let main = TcpListener::bind(first).await?;
    let port = main.local_addr()?.port();
    let mut listeners = vec![main];
    for mut address in addresses {
        address.set_port(port);
        listeners.extend(TcpListener::bind(address).await);
    }
    Ok(listeners)
}
