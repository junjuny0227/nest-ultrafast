//! `Namespace` and `BroadcastOperator` of socket.io, over socket.io-adapter's in-memory
//! `Adapter`.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use super::{
    Gateway, Server,
    client::{Client, Flags},
    engine::{Ready, lock},
    ordered::Ordered,
    parser::{self, Kind, Packet},
    socket::{AckCallback, Socket},
    timers,
};
use crate::{
    Thrown, Value,
    js::{
        JsString, Object as JsObject,
        collections::Table,
        promise::{next_tick, queue_microtask},
    },
};

/// A room's name: a string mostly, but any value is one (`SameValueZero`, as in a `Set`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Room(Key);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Text(Vec<u16>),
    /// The bits of a number.
    Number(u64),
    Bool(bool),
    Undefined,
    Null,
    /// An object is itself only; it is kept, so its address stays its own.
    Object(Object),
}

#[derive(Clone, Debug)]
struct Object(Value);

impl PartialEq for Object {
    fn eq(&self, other: &Object) -> bool {
        self.0.address() == other.0.address()
    }
}

impl Eq for Object {}

impl std::hash::Hash for Object {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.address().hash(state);
    }
}

impl From<&Value> for Room {
    fn from(value: &Value) -> Room {
        Room(match value {
            Value::String(text) => Key::Text(text.units().to_vec()),
            Value::Number(n) if n.is_nan() => Key::Number(f64::NAN.to_bits()),
            // `-0` and `0` are one.
            Value::Number(n) => Key::Number((n + 0.0).to_bits()),
            Value::Bool(b) => Key::Bool(*b),
            Value::Undefined => Key::Undefined,
            Value::Null => Key::Null,
            object => Key::Object(Object(object.clone())),
        })
    }
}

impl From<&str> for Room {
    fn from(name: &str) -> Room {
        Room(Key::Text(name.encode_utf16().collect()))
    }
}

impl Room {
    /// The value it was made of.
    pub fn value(&self) -> Value {
        match &self.0 {
            Key::Text(units) => Value::String(JsString::from_units(units.clone())),
            Key::Number(bits) => Value::Number(f64::from_bits(*bits)),
            Key::Bool(b) => Value::Bool(*b),
            Key::Undefined => Value::Undefined,
            Key::Null => Value::Null,
            Key::Object(object) => object.0.clone(),
        }
    }

    /// `Array.isArray(rooms) ? rooms : [rooms]`
    pub fn list(rooms: &Value) -> Vec<Room> {
        match rooms {
            Value::Array(items) => items.borrow().iter().map(Room::from).collect(),
            room => vec![Room::from(room)],
        }
    }
}

/// `server.of(name)`, which `@WebSocketServer()` gives to a gateway with a `namespace`.
pub struct Namespace {
    server: Weak<Server>,
    name: JsString,
    gateway: Mutex<Option<Arc<dyn Gateway>>>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// The connected ones.
    sockets: Ordered<String, Arc<Socket>>,
    /// The next id of a packet that wants an acknowledgement.
    ids: u64,
    /// The adapter's `rooms` and `sids`.
    rooms: Ordered<Room, Ordered<String, ()>>,
    joined: Ordered<String, Ordered<Room, ()>>,
    /// The two as the application sees them, from the first time it looks.
    shown: Option<Shown>,
}

/// `adapter.rooms` and `adapter.sids`: a `Map` of `Set`s each, which change with every
/// `join()` and `leave()` while the application holds them.
struct Shown {
    rooms: Value,
    sids: Value,
}

fn collection(set: bool) -> Value {
    Value::from_object(JsObject::new_collection(set))
}

/// Changes a `Map` or a `Set` that this module made.
fn change<T>(collection: &Value, change: impl FnOnce(&mut Table) -> T) -> Option<T> {
    let Value::Object(object) = collection else {
        return None;
    };
    object.borrow().collection_mut().map(change)
}

/// The `Set` at `key`, if there is one.
fn set_at(map: &Value, key: &Value) -> Option<Value> {
    change(map, |table| table.get(key).cloned()).flatten()
}

/// Adds `item` to the `Set` at `key`, which is made if it is missing.
fn add_at(map: &Value, key: Value, item: Option<Value>) {
    let set = set_at(map, &key).unwrap_or_else(|| {
        let set = collection(true);
        change(map, |table| table.set(key, set.clone()));
        set
    });
    if let Some(item) = item {
        change(&set, |table| table.set(item.clone(), item));
    }
}

impl Shown {
    fn new(state: &State) -> Shown {
        let shown = Shown {
            rooms: collection(false),
            sids: collection(false),
        };
        for (room, ids) in state.rooms.iter() {
            for id in ids.keys() {
                add_at(&shown.rooms, room.value(), Some(Value::str(id)));
            }
        }
        for (id, rooms) in state.joined.iter() {
            add_at(&shown.sids, Value::str(id), None);
            for room in rooms.keys() {
                add_at(&shown.sids, Value::str(id), Some(room.value()));
            }
        }
        shown
    }

    /// `_del()`
    fn leave(&self, id: &str, room: &Value) {
        let Some(ids) = set_at(&self.rooms, room) else {
            return;
        };
        let empty = change(&ids, |table| {
            table.delete(&Value::str(id));
            table.is_empty()
        });
        if empty == Some(true) {
            change(&self.rooms, |table| table.delete(room));
        }
    }
}

impl Namespace {
    pub(super) fn new(server: &Arc<Server>, name: JsString) -> Arc<Namespace> {
        Arc::new(Namespace {
            server: Arc::downgrade(server),
            name,
            gateway: Mutex::new(None),
            state: Mutex::default(),
        })
    }

    /// `namespace.name`, with its slash.
    pub fn name(&self) -> &JsString {
        &self.name
    }

    pub fn server(&self) -> Option<Arc<Server>> {
        self.server.upgrade()
    }

    /// Who hears of the namespace's sockets. Without anybody they connect all the same.
    pub fn listen(&self, gateway: Arc<dyn Gateway>) {
        *self.gateway.lock().unwrap_or_else(PoisonError::into_inner) = Some(gateway);
    }

    pub(super) fn gateway(&self) -> Option<Arc<dyn Gateway>> {
        lock(&self.gateway).clone()
    }

    /// `namespace.sockets`, in the order they connected.
    pub fn sockets(&self) -> Vec<Arc<Socket>> {
        lock(&self.state).sockets.values().cloned().collect()
    }

    /// `namespace.sockets.get(id)`
    pub fn socket(&self, id: &str) -> Option<Arc<Socket>> {
        lock(&self.state).sockets.get(&id.to_owned()).cloned()
    }

    /// `_add()`: the socket is connected in `process.nextTick()` after a microtask, so what
    /// the client sends right behind its connect packet finds no socket.
    pub(super) fn add(self: &Arc<Self>, client: &Arc<Client>, auth: Value) {
        let (namespace, client) = (Arc::clone(self), Arc::clone(client));
        let socket = Socket::new(&namespace, &client, auth);
        queue_microtask(move || {
            let gateway = namespace.gateway();
            let (hears, asked) = (gateway.clone(), Arc::clone(&socket));
            let done = move |refusal: Option<super::Refusal>| {
                next_tick(move || {
                    if client.session.ready() == Ready::Open && refusal.is_none() {
                        return namespace.connect(&client, &socket);
                    }
                    socket.cleanup();
                    if let Some(gateway) = &hears {
                        gateway.turned_away(&socket);
                    }
                    if client.session.ready() == Ready::Open
                        && let Some((message, data)) = refusal
                    {
                        socket.refuse(message, data);
                    }
                });
            };
            match gateway {
                Some(gateway) => gateway.admit(&asked, Box::new(done)),
                None => done(None),
            }
        });
    }

    fn connect(&self, client: &Client, socket: &Arc<Socket>) {
        lock(&self.state)
            .sockets
            .set(&socket.id, Arc::clone(socket));
        socket.on_connect();
        client.connected(socket);
        if let Some(gateway) = self.gateway() {
            gateway.connected(socket);
        }
    }

    pub(super) fn remove(&self, socket: &Socket) {
        lock(&self.state).sockets.remove(&socket.id);
    }

    pub(super) fn next_id(&self) -> u64 {
        let mut state = lock(&self.state);
        state.ids += 1;
        state.ids - 1
    }

    /// `adapter.addAll()`
    pub(super) fn join(&self, id: &String, rooms: &[Room]) {
        let mut state = lock(&self.state);
        state.joined.entry(id, Ordered::default);
        for room in rooms {
            state.joined.entry(id, Ordered::default).set(room, ());
            state.rooms.entry(room, Ordered::default).set(id, ());
        }
        if let Some(shown) = &state.shown {
            let id = Value::str(id);
            add_at(&shown.sids, id.clone(), None);
            for room in rooms {
                add_at(&shown.sids, id.clone(), Some(room.value()));
                add_at(&shown.rooms, room.value(), Some(id.clone()));
            }
        }
    }

    /// `adapter.del()`
    pub(super) fn leave(&self, id: &String, room: &Room) {
        let mut state = lock(&self.state);
        if state.joined.contains(id) {
            state.joined.entry(id, Ordered::default).remove(room);
        }
        if let Some(shown) = &state.shown
            && let Some(rooms) = set_at(&shown.sids, &Value::str(id))
        {
            change(&rooms, |table| table.delete(&room.value()));
        }
        state.leave(id, room);
    }

    /// `adapter.delAll()`
    pub(super) fn leave_all(&self, id: &String) {
        let mut state = lock(&self.state);
        if let Some(rooms) = state.joined.remove(id) {
            for room in rooms.keys() {
                state.leave(id, room);
            }
        }
        if let Some(shown) = &state.shown {
            change(&shown.sids, |table| table.delete(&Value::str(id)));
        }
    }

    /// `adapter.rooms`: the ids of the sockets by room.
    pub fn rooms_map(&self) -> Value {
        self.shown(|shown| shown.rooms.clone())
    }

    /// `adapter.sids`: the rooms by the id of a socket.
    pub fn sids_map(&self) -> Value {
        self.shown(|shown| shown.sids.clone())
    }

    /// `socket.rooms`, the `Set` that follows what the socket joins and leaves.
    pub(super) fn rooms_set(&self, id: &str) -> Value {
        let rooms = self.shown(|shown| set_at(&shown.sids, &Value::str(id)));
        rooms.unwrap_or_else(|| collection(true))
    }

    fn shown<T>(&self, read: impl FnOnce(&Shown) -> T) -> T {
        let mut state = lock(&self.state);
        if state.shown.is_none() {
            state.shown = Some(Shown::new(&state));
        }
        read(state.shown.as_ref().expect("just made"))
    }

    /// `socket.rooms` as a list.
    pub(super) fn rooms_of(&self, id: &String) -> Vec<Room> {
        let state = lock(&self.state);
        let rooms = state.joined.get(id);
        rooms.map_or_else(Vec::new, |rooms| rooms.keys().cloned().collect())
    }

    /// `adapter.apply()`: the sockets in one of `rooms` (or all), but for those in `except`.
    fn select(&self, rooms: &[Room], except: &[Room]) -> Vec<Arc<Socket>> {
        let state = lock(&self.state);
        let except = except.iter().filter_map(|room| state.rooms.get(room));
        let except = except.collect::<Vec<_>>();
        let excepted = |id: &String| except.iter().any(|ids| ids.contains(id));
        let connected = |id: &String| state.sockets.get(id).cloned();
        if rooms.is_empty() {
            let ids = state.joined.keys().filter(|id| !excepted(id));
            return ids.filter_map(connected).collect();
        }
        let mut seen = std::collections::HashSet::new();
        let mut selected = Vec::new();
        for ids in rooms.iter().filter_map(|room| state.rooms.get(room)) {
            for id in ids.keys() {
                if !seen.contains(id)
                    && !excepted(id)
                    && let Some(socket) = connected(id)
                {
                    seen.insert(id);
                    selected.push(socket);
                }
            }
        }
        selected
    }

    /// `io.to(...)` and the like start here.
    pub fn broadcast(self: &Arc<Self>) -> Broadcast {
        Broadcast {
            namespace: Arc::clone(self),
            rooms: Vec::new(),
            except: Vec::new(),
            flags: Flags::default(),
        }
    }

    /// `namespace.emit(event, ...args)`
    pub fn emit(self: &Arc<Self>, event: &Value, args: Vec<Value>) -> Result<(), Thrown> {
        self.broadcast().emit(event, args)
    }

    /// `server.close()`: the sockets hear of it before their connections end.
    pub(super) fn shut_down(&self) {
        for socket in self.sockets() {
            socket.on_close("server shutting down");
        }
    }
}

impl State {
    /// `_del()`
    fn leave(&mut self, id: &String, room: &Room) {
        if self.rooms.contains(room) {
            let ids = self.rooms.entry(room, Ordered::default);
            ids.remove(id);
            if ids.is_empty() {
                self.rooms.remove(room);
            }
        }
        if let Some(shown) = &self.shown {
            shown.leave(id, &room.value());
        }
    }
}

/// `[event, ...args]` of an `emit()`.
pub(super) fn event_data(event: &Value, args: Vec<Value>) -> Result<Value, Thrown> {
    if let Value::String(name) = event
        && parser::is_reserved(name)
    {
        let name = name.to_string_lossy();
        return Err(Thrown::exact_error(format!(
            "Error: \"{name}\" is a reserved event name"
        )));
    }
    let mut data = vec![event.clone()];
    data.extend(args);
    Ok(Value::array(data))
}

/// `BroadcastOperator`: whom an `emit()` goes to. Every method that narrows it gives
/// another, as in socket.io.
#[derive(Clone)]
pub struct Broadcast {
    namespace: Arc<Namespace>,
    rooms: Vec<Room>,
    except: Vec<Room>,
    flags: Flags,
}

/// The callback of a broadcast that wants acknowledgements: `(error, responses)`.
pub type BroadcastCallback = Box<dyn FnOnce(Option<Thrown>, Value) + Send>;

struct Responses {
    callback: Option<BroadcastCallback>,
    came: Vec<Value>,
    expected: Option<usize>,
    timer: Option<timers::Timer>,
}

impl Broadcast {
    pub(super) fn from_socket(socket: &Socket, flags: Flags) -> Broadcast {
        Broadcast {
            except: vec![Room::from(&*socket.id)],
            flags,
            ..socket.namespace.broadcast()
        }
    }

    /// `to(rooms)`, `in(rooms)`: a room or an array of them.
    #[must_use]
    pub fn to(mut self, rooms: &Value) -> Broadcast {
        add(&mut self.rooms, rooms);
        self
    }

    /// `except(rooms)`
    #[must_use]
    pub fn except(mut self, rooms: &Value) -> Broadcast {
        add(&mut self.except, rooms);
        self
    }

    /// `volatile`, `compress(false)`, `timeout(ms)`
    #[must_use]
    pub fn with(mut self, change: impl FnOnce(&mut Flags)) -> Broadcast {
        change(&mut self.flags);
        self
    }

    /// The sockets of its rooms, also those of `except()` (`allSockets()`).
    pub fn in_rooms(&self) -> Vec<Arc<Socket>> {
        self.namespace.select(&self.rooms, &[])
    }

    /// The sockets it reaches (`fetchSockets()`).
    pub fn selected(&self) -> Vec<Arc<Socket>> {
        self.namespace.select(&self.rooms, &self.except)
    }

    /// `emit(event, ...args)`
    pub fn emit(&self, event: &Value, args: Vec<Value>) -> Result<(), Thrown> {
        let _turn = super::enter();
        self.send(event_data(event, args)?, None).map(|_| ())
    }

    fn send(
        &self,
        data: Value,
        ack: Option<(u64, &dyn Fn() -> AckCallback)>,
    ) -> Result<usize, Thrown> {
        let messages = parser::encode(&Packet {
            kind: Kind::Event,
            namespace: self.namespace.name.clone(),
            id: ack.as_ref().map(|(id, _)| *id as f64),
            data: Some(data),
        })?;
        let sockets = self.selected();
        for socket in &sockets {
            if let Some((id, callback)) = &ack {
                socket.expect_ack(*id, callback());
            }
            socket.client.write(&messages, self.flags);
        }
        Ok(sockets.len())
    }

    /// `emit(event, ...args, callback)`: once every client answered, or the time is up
    /// (without a `timeout()` that is at once).
    pub fn emit_with_ack(
        &self,
        event: &Value,
        args: Vec<Value>,
        callback: BroadcastCallback,
    ) -> Result<(), Thrown> {
        let _turn = super::enter();
        let data = event_data(event, args)?;
        let id = self.namespace.next_id();
        let responses = Arc::new(Mutex::new(Responses {
            callback: Some(callback),
            came: Vec::new(),
            expected: None,
            timer: None,
        }));
        let timer = timers::set(self.flags.timeout.unwrap_or(1.0), {
            let (responses, namespace) = (Arc::clone(&responses), Arc::clone(&self.namespace));
            move || {
                for socket in namespace.sockets() {
                    socket.forget_ack(id);
                }
                let (callback, came) = {
                    let mut responses = lock(&responses);
                    let came = std::mem::take(&mut responses.came);
                    (responses.callback.take(), came)
                };
                if let Some(callback) = callback {
                    callback(Some(timed_out()), Value::array(came));
                }
            }
        });
        lock(&responses).timer = Some(timer);
        let answers = || -> AckCallback {
            let responses = Arc::clone(&responses);
            Box::new(move |answer| {
                if let Ok(args) = answer {
                    let first = args.into_iter().next().unwrap_or(Value::Undefined);
                    lock(&responses).came.push(first);
                    complete(&responses);
                }
            })
        };
        let sent = self.send(data, Some((id, &answers)));
        let count = match sent {
            Ok(count) => count,
            Err(thrown) => {
                // (socket.io's timer stays, and calls back too.)
                return Err(thrown);
            }
        };
        // `adapter.serverCount().then(...)`
        queue_microtask(move || {
            lock(&responses).expected = Some(count);
            complete(&responses);
        });
        Ok(())
    }

    /// `socketsJoin(rooms)`
    pub fn sockets_join(&self, rooms: &Value) {
        let _turn = super::enter();
        for socket in self.selected() {
            socket.join(rooms);
        }
    }

    /// `socketsLeave(rooms)`
    pub fn sockets_leave(&self, rooms: &Value) {
        let _turn = super::enter();
        let rooms = Room::list(rooms);
        for socket in self.selected() {
            for room in &rooms {
                socket.leave(&room.value());
            }
        }
    }

    /// `disconnectSockets(close)`
    pub fn disconnect_sockets(&self, close: bool) {
        let _turn = super::enter();
        for socket in self.selected() {
            socket.disconnect(close);
        }
    }
}

fn add(to: &mut Vec<Room>, rooms: &Value) {
    for room in Room::list(rooms) {
        if !to.contains(&room) {
            to.push(room);
        }
    }
}

pub(super) fn timed_out() -> Thrown {
    Thrown::exact_error("Error: operation has timed out")
}

/// `checkCompleteness()`
fn complete(responses: &Mutex<Responses>) {
    let (callback, came, timer) = {
        let mut responses = lock(responses);
        if responses.expected != Some(responses.came.len()) {
            return;
        }
        let came = std::mem::take(&mut responses.came);
        (responses.callback.take(), came, responses.timer.take())
    };
    timers::clear(timer);
    if let Some(callback) = callback {
        callback(None, Value::array(came));
    }
}
