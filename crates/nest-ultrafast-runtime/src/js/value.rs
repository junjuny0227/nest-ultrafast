//! [`Value`]: a JavaScript value and the abstract operations handlers use on it.

use std::{
    cell::RefCell,
    fmt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use super::{JsString, class::Class, number, promise::Promise, rx::Observable};

/// What V8 would throw as a `TypeError`. Nest answers it with a 500.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeError(pub String);

/// Marks a [`TypeError`] that stands for a refusal ([`Thrown::Unsupported`](crate::exception::Thrown)):
/// the conversions (`ToString`, `ToPrimitive`) return `TypeError`, and one of them, a
/// `Date`'s local-time `toString()`, can need a refusal instead.
const REFUSAL: &str = "\u{0}refusal:";

/// Marks a [`TypeError`] that stands for V8's stack overflow, a `RangeError`: a nested
/// array is converted to a string by recursion.
const OVERFLOW: &str = "\u{0}overflow";

impl TypeError {
    /// A refusal carried through a conversion; `Thrown::from` turns it back.
    pub fn refusal(thrown: &crate::exception::Thrown) -> TypeError {
        match thrown {
            crate::exception::Thrown::Unsupported(what) => TypeError(format!("{REFUSAL}{what}")),
            other => TypeError(format!("{REFUSAL}{other:?}")),
        }
    }

    /// V8's stack overflow carried through a conversion; `Thrown::from` turns it back.
    pub fn overflow() -> TypeError {
        TypeError(OVERFLOW.to_owned())
    }

    pub fn is_overflow(&self) -> bool {
        self.0 == OVERFLOW
    }

    /// What a refusal carried by [`TypeError::refusal`] does not support.
    pub fn refused(&self) -> Option<&str> {
        self.0.strip_prefix(REFUSAL)
    }
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_overflow() {
            return f.write_str("RangeError: Maximum call stack size exceeded");
        }
        write!(f, "TypeError: {}", self.0)
    }
}

#[derive(Clone, Debug)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(JsString),
    /// Arrays are dense here: nothing a handler can build has holes. Like every
    /// JavaScript object, an array is shared by reference and mutable in place.
    Array(Arc<Shared<Vec<Value>>>),
    Object(Arc<Shared<Object>>),
    /// A promise ([`super::promise`]): from an `async` method, `Promise.resolve()` or
    /// `Promise.all()`. It has no own properties.
    Promise(Arc<Promise>),
    /// An RxJS Observable ([`super::rx`]): what `next.handle()` returns in an
    /// interceptor. The frontend never lets one be printed, serialized or stored.
    Observable(Arc<Observable>),
}

/// The heap cell behind a JavaScript array or object.
///
/// JavaScript code runs on one thread at a time (the realm lock, [`crate::realm`]), as in
/// Node, so this lock is never contended. It is what lets several requests share one
/// mutable value soundly. Never hold a borrow while running other JavaScript code (a
/// callback), and check for cycles before borrowing a nested value.
///
/// A value nests as deep as a request says, so freeing one never recurses: the last
/// owner takes the arrays and objects out of it and frees them one after another.
pub struct Shared<T: Holder>(Mutex<T>);

/// What a [`Shared`] cell holds: something with values in it.
pub trait Holder {
    /// Moves the arrays and objects directly in it to `into`.
    fn take_nested(&mut self, into: &mut Vec<Value>);

    /// Frees the values in it.
    fn free(&mut self);
}

/// How many levels of a value are freed by plain recursion, the faster way for what
/// nests as values usually do.
const FREED_BY_RECURSION: usize = 64;

thread_local! {
    /// How many [`Shared`] cells around this one the thread is freeing.
    static FREEING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Holder for Value {
    fn take_nested(&mut self, into: &mut Vec<Value>) {
        if matches!(self, Value::Array(_) | Value::Object(_)) {
            into.push(std::mem::replace(self, Value::Undefined));
        }
    }

    fn free(&mut self) {
        *self = Value::Undefined;
    }
}

impl Holder for Vec<Value> {
    fn take_nested(&mut self, into: &mut Vec<Value>) {
        for item in self {
            item.take_nested(into);
        }
    }

    fn free(&mut self) {
        self.clear();
    }
}

impl Holder for Object {
    fn take_nested(&mut self, into: &mut Vec<Value>) {
        for (_, value) in &mut self.properties {
            value.take_nested(into);
        }
        if let Some(table) = self.collection_mut() {
            table.take_nested(into);
        }
    }

    fn free(&mut self) {
        self.properties.clear();
        if let Some(table) = self.collection_mut() {
            table.clear();
        }
    }
}

impl<T: Holder> Drop for Shared<T> {
    fn drop(&mut self) {
        // (`try_with`: a value can be freed while the thread ends.)
        let level = FREEING.try_with(std::cell::Cell::get);
        if let Ok(level) = level
            && level < FREED_BY_RECURSION
        {
            FREEING.set(level + 1);
            self.0
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner)
                .free();
            FREEING.set(level);
            return;
        }
        fn take<T: Holder>(cell: &mut Mutex<T>, into: &mut Vec<Value>) {
            cell.get_mut()
                .unwrap_or_else(PoisonError::into_inner)
                .take_nested(into);
        }
        let mut nested = Vec::new();
        take(&mut self.0, &mut nested);
        while let Some(value) = nested.pop() {
            // Of a value something else still holds, only this reference goes.
            match value {
                Value::Array(items) => {
                    if let Some(mut items) = Arc::into_inner(items) {
                        take(&mut items.0, &mut nested);
                    }
                }
                Value::Object(object) => {
                    if let Some(mut object) = Arc::into_inner(object) {
                        take(&mut object.0, &mut nested);
                    }
                }
                _ => {}
            }
        }
    }
}

impl<T: Holder> Shared<T> {
    pub fn new(value: T) -> Self {
        Shared(Mutex::new(value))
    }

    pub fn borrow(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T: Holder + fmt::Debug> fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if crate::stack::full() {
            return f.write_str("<nested>");
        }
        match self.0.try_lock() {
            Ok(value) => value.fmt(f),
            // Borrowed further up: a cycle.
            Err(_) => f.write_str("<cycle>"),
        }
    }
}

/// A plain object. Properties are kept in JavaScript's order: array-index keys first in
/// ascending order, then the other keys in insertion order.
#[derive(Clone, Debug, Default)]
pub struct Object {
    properties: Vec<(JsString, Value)>,
    /// `Object.create(null)` (Node's query string, Express route params): it has no
    /// `toString`, so converting it to a string throws. The text is what `console.log`
    /// prints before the braces.
    null_prototype: Option<&'static str>,
    /// An instance of a class of the application: `console.log` prints the class name
    /// before the braces.
    class: Option<ClassRef>,
}

/// The class of an object that is an instance of one of the application's classes.
#[derive(Clone, Debug)]
pub enum ClassRef {
    /// A DTO that `ValidationPipe` built: only its name is observable.
    Named(Arc<str>),
    /// An entity created with `new`, with its getters and serializer metadata.
    Class(&'static Class),
    /// A caught error (`catch (e)`): the frontend lets code only throw it again, test
    /// it with `instanceof` and read an HttpException's status, response, message
    /// and name.
    Thrown(Arc<crate::exception::Thrown>),
    /// `e.stack` of a caught error whose text is exact: only a `Logger` line prints it,
    /// as a stack without V8's frames.
    Stack(Arc<crate::exception::Thrown>),
    /// The response object of `@Res()` ([`crate::response`]).
    Response(crate::request::ResponseRef),
    /// A class instance a factory's `inject` gave it (`useFactory: (config:
    /// ConfigService) => ...`): the frontend lets code only call its methods by name.
    Injected(crate::di::Injected),
    /// A `Date`, with its time value (`[[DateValue]]`: milliseconds since the epoch,
    /// `NaN` for an invalid date). It has no own properties.
    Date(f64),
    /// A `Map` (`set: false`) or a `Set`, with its entries ([`super::collections`]).
    Collection {
        set: bool,
        table: super::collections::Table,
    },
    /// An iterator of a `Map` or a `Set` (`map.keys()`, `set.values()`, ...).
    Iterator(super::collections::Cursor),
    /// A built-in object of Node: a `Buffer`, a `Hash`, a `URL`, ... ([`super::node`]).
    Node(super::node::NodeObject),
    /// A function of the application passed to a package ([`super::function`]).
    Function(super::function::Function),
    /// The application `NestFactory.create()` returned ([`crate::boot`]): the frontend
    /// lets code only call its methods, which are operations of the runtime.
    /// `selected`: a standalone application context `app.select()` returned, which Nest
    /// does not wrap in its exception proxy (no `ExceptionsZone` around its methods).
    App { selected: bool },
    /// The request object of Express or Fastify, or a copy of one (`{ ...request }`): it
    /// has the properties that are reproduced and the application's own, and reading any
    /// other of the framework's is refused ([`crate::request::missing`]).
    Request { fastify: bool },
}

impl Object {
    /// What `console.log` prints before an object made by `Object.create(null)`.
    const NULL_PROTOTYPE: &'static str = "[Object: null prototype]";

    pub fn new() -> Self {
        Object::default()
    }

    pub fn with_null_prototype() -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: Some(Object::NULL_PROTOTYPE),
            class: None,
        }
    }

    /// An instance of a function whose `prototype` has none itself, as fast-querystring
    /// and find-my-way make theirs: like [`Object::with_null_prototype`], but printed
    /// with the function's `name`.
    pub fn with_null_prototype_of(name: &'static str) -> Self {
        Object {
            null_prototype: Some(name),
            ..Object::with_null_prototype()
        }
    }

    /// An empty instance of the application's class `name` (`new Name()`).
    pub fn instance_of(name: &str) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Named(Arc::from(name))),
        }
    }

    /// The function object of a function value ([`super::function`]).
    pub fn of_function(function: super::function::Function) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Function(function)),
        }
    }

    /// The function this object is, if it is one.
    pub fn function(&self) -> Option<&super::function::Function> {
        match &self.class {
            Some(ClassRef::Function(function)) => Some(function),
            _ => None,
        }
    }

    /// An empty instance of an entity class, before its constructor runs.
    pub fn instance_of_class(class: &'static Class) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Class(class)),
        }
    }

    pub fn class_name(&self) -> Option<&str> {
        match &self.class {
            Some(ClassRef::Named(name)) => Some(name),
            Some(ClassRef::Class(class)) => Some(class.name),
            Some(
                ClassRef::Thrown(_)
                | ClassRef::Stack(_)
                | ClassRef::Response(_)
                | ClassRef::Injected(_)
                | ClassRef::Date(_)
                | ClassRef::Collection { .. }
                | ClassRef::Iterator(_)
                | ClassRef::Node(_)
                | ClassRef::Function(_)
                | ClassRef::App { .. }
                | ClassRef::Request { .. },
            )
            | None => None,
        }
    }

    /// The object a `catch (e)` binding holds for `thrown`.
    pub fn caught(thrown: Arc<crate::exception::Thrown>) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Thrown(thrown)),
        }
    }

    /// The value of `e.stack` for the caught `thrown`.
    pub fn caught_stack(thrown: Arc<crate::exception::Thrown>) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Stack(thrown)),
        }
    }

    /// A `Date` with time value `time` (already `TimeClip`ped).
    pub fn date(time: f64) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Date(time)),
        }
    }

    /// The time value of a `Date`, if the object is one.
    pub fn date_value(&self) -> Option<f64> {
        match self.class {
            Some(ClassRef::Date(time)) => Some(time),
            _ => None,
        }
    }

    /// Whether it is an instance of something: a class, a `Date`, a `Map`, a `Buffer`, ...
    pub(crate) fn has_class(&self) -> bool {
        self.class.is_some()
    }

    /// Sets the time value of a `Date` (`setTime()` and the other setters).
    pub fn set_date_value(&mut self, time: f64) {
        if let Some(ClassRef::Date(value)) = &mut self.class {
            *value = time;
        }
    }

    /// A new, empty `Map` (`set: false`) or `Set`.
    pub fn new_collection(set: bool) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Collection {
                set,
                table: super::collections::Table::default(),
            }),
        }
    }

    /// An iterator object of a `Map` or a `Set`.
    pub fn iterator(cursor: super::collections::Cursor) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Iterator(cursor)),
        }
    }

    /// A built-in object of Node ([`super::node`]).
    pub fn node_object(node: super::node::NodeObject) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Node(node)),
        }
    }

    /// The internal slot of a built-in object of Node, if the object is one.
    pub fn node(&self) -> Option<&super::node::NodeObject> {
        match &self.class {
            Some(ClassRef::Node(node)) => Some(node),
            _ => None,
        }
    }

    pub fn node_mut(&mut self) -> Option<&mut super::node::NodeObject> {
        match &mut self.class {
            Some(ClassRef::Node(node)) => Some(node),
            _ => None,
        }
    }

    /// The entries of a `Map` or a `Set`, if the object is one.
    pub fn collection(&self) -> Option<&super::collections::Table> {
        match &self.class {
            Some(ClassRef::Collection { table, .. }) => Some(table),
            _ => None,
        }
    }

    pub fn collection_mut(&mut self) -> Option<&mut super::collections::Table> {
        match &mut self.class {
            Some(ClassRef::Collection { table, .. }) => Some(table),
            _ => None,
        }
    }

    /// Whether the object is a `Set`.
    pub fn is_set(&self) -> bool {
        matches!(self.class, Some(ClassRef::Collection { set: true, .. }))
    }

    /// The state of a `Map` or `Set` iterator, if the object is one.
    pub fn cursor(&self) -> Option<&super::collections::Cursor> {
        match &self.class {
            Some(ClassRef::Iterator(cursor)) => Some(cursor),
            _ => None,
        }
    }

    /// The next value of the iterator the object is (`None`: done, or no iterator).
    pub fn cursor_mut_step(&mut self) -> Option<Value> {
        match &mut self.class {
            Some(ClassRef::Iterator(cursor)) => cursor.step(),
            _ => None,
        }
    }

    /// Whether the iterator the object is has a next value.
    pub fn cursor_has_next(&mut self) -> bool {
        match &mut self.class {
            Some(ClassRef::Iterator(cursor)) => cursor.has_next(),
            _ => false,
        }
    }

    /// `Object.prototype.toString`'s tag of a built-in object with an internal slot.
    pub fn builtin_tag(&self) -> Option<&'static str> {
        match &self.class {
            Some(ClassRef::Collection { set: false, .. }) => Some("[object Map]"),
            Some(ClassRef::Collection { set: true, .. }) => Some("[object Set]"),
            Some(ClassRef::Iterator(cursor)) if cursor.of_set() => Some("[object Set Iterator]"),
            Some(ClassRef::Iterator(_)) => Some("[object Map Iterator]"),
            _ => None,
        }
    }

    /// The error whose `e.stack` the object is, if it is one.
    pub fn stack_of(&self) -> Option<&Arc<crate::exception::Thrown>> {
        match &self.class {
            Some(ClassRef::Stack(thrown)) => Some(thrown),
            _ => None,
        }
    }

    /// The response object of `@Res()` for `request`.
    pub fn response(request: Arc<crate::request::Request>) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Response(crate::request::ResponseRef(request))),
        }
    }

    /// Whether the runtime holds every own property of the object: not for the values it
    /// keeps by reference (an injected instance, the `@Res()` object, a caught error).
    pub fn own_properties_known(&self) -> bool {
        !matches!(
            self.class,
            Some(
                ClassRef::Thrown(_)
                    | ClassRef::Stack(_)
                    | ClassRef::Response(_)
                    | ClassRef::Injected(_)
                    | ClassRef::Request { .. }
                    // A `Buffer` has its indices, a `Hash` the properties of a stream.
                    | ClassRef::Node(
                        super::node::NodeObject::Buffer(_)
                            | super::node::NodeObject::Hash(_)
                            | super::node::NodeObject::Decimal(_)
                            | super::node::NodeObject::Uint8Array(_)
                            | super::node::NodeObject::Sql(_)
                            | super::node::NodeObject::Opaque(_)
                            | super::node::NodeObject::Timeout(_)
                            | super::node::NodeObject::DateTime(_)
                            | super::node::NodeObject::Class(_)
                    )
            )
        )
    }

    /// Whether the object's prototype is `Object.prototype` or `null`: it is no instance
    /// of a class, whose prototype could have methods of any name.
    pub fn is_plain(&self) -> bool {
        self.class.is_none()
    }

    /// Makes the object a request object ([`ClassRef::Request`]).
    pub(crate) fn make_request(&mut self, fastify: bool) {
        self.class = Some(ClassRef::Request { fastify });
    }

    /// Whether the object is a request object, and then whether it is Fastify's.
    pub fn request(&self) -> Option<bool> {
        match self.class {
            Some(ClassRef::Request { fastify }) => Some(fastify),
            _ => None,
        }
    }

    /// The application object `NestFactory.create()` resolves to.
    pub fn app() -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::App { selected: false }),
        }
    }

    /// The context `app.select(module)` of a standalone application context returns.
    pub fn selected_context() -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::App { selected: true }),
        }
    }

    /// Whether this is a context `app.select()` returned ([`Object::selected_context`]).
    pub fn is_selected_context(&self) -> bool {
        matches!(self.class, Some(ClassRef::App { selected: true }))
    }

    /// The object a factory's parameter holds for a class instance it injects.
    pub fn injected(injected: crate::di::Injected) -> Self {
        Object {
            properties: Vec::new(),
            null_prototype: None,
            class: Some(ClassRef::Injected(injected)),
        }
    }

    /// The injected instance the object stands for, if it is one.
    pub fn injected_instance(&self) -> Option<&crate::di::Injected> {
        match &self.class {
            Some(ClassRef::Injected(injected)) => Some(injected),
            _ => None,
        }
    }

    /// What the object stands for when its properties are not here to be read or set: an
    /// instance of the container, or the application itself.
    pub(crate) fn behind_a_reference(&self) -> Option<&'static str> {
        match &self.class {
            Some(ClassRef::Injected(_)) => Some(
                "an object nest-ultrafast holds by reference (an injected instance, a package's object)",
            ),
            Some(ClassRef::App { .. }) => Some("the application"),
            _ => None,
        }
    }

    /// The request whose response the object is, if it is one.
    pub fn response_request(&self) -> Option<Arc<crate::request::Request>> {
        match &self.class {
            Some(ClassRef::Response(response)) => Some(Arc::clone(&response.0)),
            _ => None,
        }
    }

    /// The error the object is, if it is a caught one.
    pub fn thrown(&self) -> Option<&Arc<crate::exception::Thrown>> {
        match &self.class {
            Some(ClassRef::Thrown(thrown)) => Some(thrown),
            _ => None,
        }
    }

    /// The entity class of the object, if it is an instance of one.
    pub fn class(&self) -> Option<&'static Class> {
        match self.class {
            Some(ClassRef::Class(class)) => Some(class),
            _ => None,
        }
    }

    /// `delete object[key]`: whether there was such a property.
    pub fn remove(&mut self, key: &JsString) -> bool {
        let before = self.properties.len();
        self.properties.retain(|(k, _)| k != key);
        self.properties.len() != before
    }

    pub fn has_null_prototype(&self) -> bool {
        self.null_prototype.is_some()
    }

    /// Whether the object's prototype is an object of its own that inherits nothing
    /// ([`Object::with_null_prototype_of`]), so that neither `Object.prototype` nor `null`
    /// is its prototype: what lodash's `isPlainObject` refuses.
    pub fn has_bare_prototype(&self) -> bool {
        self.null_prototype
            .is_some_and(|name| name != Object::NULL_PROTOTYPE)
    }

    /// What `console.log` prints before the braces of an object without a prototype.
    pub fn null_prototype_name(&self) -> Option<&'static str> {
        self.null_prototype
    }

    /// `object[key] = value` (a data property; there are no setters here).
    pub fn set(&mut self, key: JsString, value: Value) {
        if let Some(slot) = self.properties.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
            return;
        }
        let position = match key.array_index() {
            // After the last smaller index, before every string key.
            Some(index) => self
                .properties
                .iter()
                .position(|(k, _)| k.array_index().is_none_or(|other| other > index))
                .unwrap_or(self.properties.len()),
            None => self.properties.len(),
        };
        self.properties.insert(position, (key, value));
    }

    pub fn get(&self, key: &JsString) -> Option<&Value> {
        self.properties
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, key: &JsString) -> Option<&mut Value> {
        self.properties
            .iter_mut()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// Own enumerable properties in order (`Object.keys` order).
    pub fn entries(&self) -> impl Iterator<Item = (&JsString, &Value)> {
        self.properties.iter().map(|(k, v)| (k, v))
    }

    /// [`Object::entries`] without the first `start`.
    pub fn entries_from(&self, start: usize) -> impl Iterator<Item = (&JsString, &Value)> {
        self.properties[start..].iter().map(|(k, v)| (k, v))
    }

    pub fn len(&self) -> usize {
        self.properties.len()
    }

    pub fn is_empty(&self) -> bool {
        self.properties.is_empty()
    }
}

thread_local! {
    /// Arrays being joined by `Array.prototype.toString` on this thread. V8 joins an
    /// array that contains itself as an empty string instead of recursing.
    static JOINING: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

impl Value {
    pub fn str(text: &str) -> Value {
        Value::String(JsString::from(text))
    }

    pub fn array(items: Vec<Value>) -> Value {
        Value::Array(Arc::new(Shared::new(items)))
    }

    /// An object literal: `{ k1: v1, k2: v2 }` (a later duplicate key overwrites in place).
    pub fn object(properties: Vec<(&str, Value)>) -> Value {
        let mut object = Object::new();
        for (key, value) in properties {
            object.set(JsString::from(key), value);
        }
        Value::from_object(object)
    }

    pub fn from_object(object: Object) -> Value {
        Value::Object(Arc::new(Shared::new(object)))
    }

    /// A new `Date` with time value `time`.
    pub fn date(time: f64) -> Value {
        Value::from_object(Object::date(time))
    }

    /// The time value of a `Date`, if the value is one.
    pub fn date_value(&self) -> Option<f64> {
        match self {
            Value::Object(object) => object.borrow().date_value(),
            _ => None,
        }
    }

    /// Identity of an array or object (`===` and cycle checks).
    pub(crate) fn address(&self) -> Option<usize> {
        match self {
            Value::Array(items) => Some(Arc::as_ptr(items) as *const () as usize),
            Value::Object(object) => Some(Arc::as_ptr(object) as *const () as usize),
            Value::Promise(promise) => Some(Arc::as_ptr(promise) as *const () as usize),
            Value::Observable(observable) => Some(Arc::as_ptr(observable) as *const () as usize),
            _ => None,
        }
    }

    pub fn is_nullish(&self) -> bool {
        matches!(self, Value::Undefined | Value::Null)
    }

    /// Nest's `isObject`: not null and `typeof` is `"object"` (arrays included).
    pub fn is_object(&self) -> bool {
        self.address().is_some() && !super::function::is_function(self)
    }

    /// `ToBoolean` (`if (x)`, `!x`, `&&`, `||`).
    pub fn truthy(&self) -> bool {
        match self {
            Value::Undefined | Value::Null => false,
            Value::Bool(b) => *b,
            Value::Number(n) => !(*n == 0.0 || n.is_nan()),
            Value::String(s) => !s.is_empty(),
            Value::Array(_) | Value::Object(_) | Value::Promise(_) | Value::Observable(_) => true,
        }
    }

    /// `===`
    pub fn strict_equals(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Array(a), Value::Array(b)) => Arc::ptr_eq(a, b),
            (Value::Object(a), Value::Object(b)) => Arc::ptr_eq(a, b),
            (Value::Promise(a), Value::Promise(b)) => Arc::ptr_eq(a, b),
            (Value::Observable(a), Value::Observable(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// `ToPrimitive(value, number)` (`<`, `>`, ...): a `Date`'s `valueOf` gives its
    /// time value; anything else as [`Value::to_primitive`].
    pub fn to_primitive_number(&self) -> Result<Value, TypeError> {
        match self.date_value() {
            Some(time) => Ok(Value::Number(time)),
            None => self.to_primitive(),
        }
    }

    /// The time value of a luxon `DateTime` (its `valueOf()`), if the value is one.
    fn luxon_millis(&self) -> Option<f64> {
        match self {
            Value::Object(object) => match object.borrow().node() {
                Some(super::node::NodeObject::DateTime(dt)) => Some(dt.millis),
                _ => None,
            },
            _ => None,
        }
    }

    /// `ToPrimitive(value)` with no hint, for plain objects and arrays: `valueOf` returns
    /// the object itself, so `toString` decides (a `Date` too: its default hint is
    /// `string`).
    pub fn to_primitive(&self) -> Result<Value, TypeError> {
        // A luxon `DateTime` has a `valueOf()` of its own: its time value (`dt + ''`).
        if let Some(millis) = self.luxon_millis() {
            return Ok(Value::Number(millis));
        }
        match self {
            Value::Array(_) | Value::Object(_) | Value::Promise(_) | Value::Observable(_) => {
                Ok(Value::String(self.to_js_string()?))
            }
            primitive => Ok(primitive.clone()),
        }
    }

    /// `ToString` (`String(x)`, template literals, string concatenation).
    pub fn to_js_string(&self) -> Result<JsString, TypeError> {
        Ok(match self {
            Value::Undefined => JsString::from("undefined"),
            Value::Null => JsString::from("null"),
            Value::Bool(b) => JsString::from(if *b { "true" } else { "false" }),
            Value::Number(n) => JsString::from(number::to_string(*n)),
            Value::String(s) => s.clone(),
            // `Array.prototype.toString` is `join(',')`; null and undefined are empty,
            // and so is an array already being joined (a cycle).
            Value::Array(items) => join_array(items, &JsString::from(","))?,
            Value::Object(object) if object.borrow().has_null_prototype() => {
                return Err(TypeError(
                    "Cannot convert object to primitive value".to_owned(),
                ));
            }
            Value::Object(object) => {
                let object = object.borrow();
                if let Some(super::node::NodeObject::Timeout(_)) = object.node() {
                    // `Timeout.prototype[Symbol.toPrimitive]`: Node's async id.
                    return Err(TypeError::refusal(&crate::exception::Thrown::unsupported(
                        "a `Timeout` converted to a number or a string (Node gives its async id, which nest-ultrafast does not reproduce)".to_owned(),
                    )));
                }
                if let Some(super::node::NodeObject::Class(class)) = object.node()
                    && class.application()
                {
                    return Err(TypeError::refusal(&crate::exception::Thrown::unsupported(
                        "a class of the application converted to a string (V8 gives its source text)".to_owned(),
                    )));
                }
                if let Some(function) = object.function() {
                    return function
                        .source()
                        .map_err(|refused| TypeError::refusal(&refused));
                }
                // An own `toString` (a JSON body can have one) hides the prototype's, and
                // `valueOf` gives the object itself: no primitive.
                if let Some(own) = object.get(&JsString::from("toString")).cloned() {
                    // Released first: the object can be its own `toString`.
                    drop(object);
                    return Err(if own.as_function().is_some() {
                        TypeError::refusal(&crate::exception::Thrown::unsupported(
                            "converting an object with a `toString` function of its own to a string".to_owned(),
                        ))
                    } else {
                        TypeError("Cannot convert object to primitive value".to_owned())
                    });
                }
                if let Some(text) = super::node::to_string(&object) {
                    return Ok(text);
                }
                if let Some(thrown) = object.thrown() {
                    // `String(reason)` of a caught error held in a value.
                    return match thrown.read(crate::exception::CaughtRead::String) {
                        Ok(Value::String(text)) => Ok(text),
                        Ok(_) => Ok(JsString::new()),
                        Err(refused) => Err(TypeError::refusal(&refused)),
                    };
                }
                match object.date_value() {
                    // `Date.prototype.toString`: local time, reproduced in UTC only.
                    Some(time) => JsString::from(
                        super::date::local_string(time, true, true)
                            .map_err(|thrown| TypeError::refusal(&thrown))?
                            .as_str(),
                    ),
                    None => JsString::from(object.builtin_tag().unwrap_or("[object Object]")),
                }
            }
            Value::Promise(_) => JsString::from("[object Promise]"),
            Value::Observable(_) => JsString::from("[object Object]"),
        })
    }

    /// `ToNumber`
    pub fn to_number(&self) -> Result<f64, TypeError> {
        Ok(match self {
            Value::Undefined => f64::NAN,
            Value::Null => 0.0,
            Value::Bool(b) => f64::from(u8::from(*b)),
            Value::Number(n) => *n,
            Value::String(s) => number::from_js_string(s),
            Value::Object(object) if object.borrow().date_value().is_some() => {
                object.borrow().date_value().unwrap_or(f64::NAN)
            }
            Value::Array(_) | Value::Object(_) | Value::Promise(_) | Value::Observable(_) => {
                number::from_js_string(&self.to_js_string()?)
            }
        })
    }

    /// `value[key]` for a key that no prototype in reach defines (the frontend rejects
    /// `toString`, `constructor`, ...), so only own properties and `length` matter.
    pub fn get(&self, key: &JsString) -> Result<Value, TypeError> {
        match self {
            Value::Undefined | Value::Null => Err(TypeError(format!(
                "Cannot read properties of {} (reading '{}')",
                if matches!(self, Value::Null) {
                    "null"
                } else {
                    "undefined"
                },
                key
            ))),
            Value::String(s) => Ok(if key.eq_str("length") {
                Value::Number(s.len() as f64)
            } else {
                match key.array_index() {
                    Some(i) => s.units().get(i as usize).map_or(Value::Undefined, |&unit| {
                        Value::String(JsString::from_units(vec![unit]))
                    }),
                    None => Value::Undefined,
                }
            }),
            Value::Array(items) => {
                let items = items.borrow();
                Ok(if key.eq_str("length") {
                    Value::Number(items.len() as f64)
                } else {
                    key.array_index()
                        .and_then(|i| items.get(i as usize).cloned())
                        .unwrap_or(Value::Undefined)
                })
            }
            Value::Object(object) => {
                let object = object.borrow();
                match object.get(key) {
                    Some(value) => Ok(value.clone()),
                    None => match super::collections::property(&object, key) {
                        Some(read) => read.map_err(|thrown| TypeError::refusal(&thrown)),
                        None => match object.behind_a_reference() {
                            Some(what) => {
                                Err(TypeError::refusal(&crate::exception::Thrown::unsupported(
                                    format!("reading `{key}` of {what}"),
                                )))
                            }
                            None => Ok(Value::Undefined),
                        },
                    },
                }
            }
            Value::Bool(_) | Value::Number(_) | Value::Promise(_) | Value::Observable(_) => {
                Ok(Value::Undefined)
            }
        }
    }

    /// `Object.hasOwn(value, key)` for the values a request body can be.
    pub fn has_own(&self, key: &JsString) -> bool {
        match self {
            Value::Object(object) => {
                let object = object.borrow();
                object.get(key).is_some()
                    || object.function().is_some() && (key.eq_str("name") || key.eq_str("length"))
            }
            Value::Array(items) => {
                key.eq_str("length")
                    || key
                        .array_index()
                        .is_some_and(|i| (i as usize) < items.borrow().len())
            }
            Value::String(s) => {
                key.eq_str("length") || key.array_index().is_some_and(|i| (i as usize) < s.len())
            }
            _ => false,
        }
    }
}

/// `Array.prototype.join(separator)`: null and undefined are empty, and so is an array
/// already being joined on this thread (V8's join stack: a cycle).
pub(crate) fn join_array(
    items: &Arc<Shared<Vec<Value>>>,
    separator: &JsString,
) -> Result<JsString, TypeError> {
    let address = Arc::as_ptr(items) as *const () as usize;
    if JOINING.with(|joining| joining.borrow().contains(&address)) {
        return Ok(JsString::new());
    }
    let levels = JOINING.with(|joining| joining.borrow().len());
    if levels >= crate::stack::LEVELS || crate::stack::full() {
        return Err(TypeError::overflow());
    }
    let snapshot: Vec<Value> = items.borrow().clone();
    JOINING.with(|joining| joining.borrow_mut().push(address));
    let joined = crate::stack::room(|| join(&snapshot, separator));
    JOINING.with(|joining| joining.borrow_mut().pop());
    joined
}

fn join(items: &[Value], separator: &JsString) -> Result<JsString, TypeError> {
    let mut out = JsString::new();
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_js(separator);
        }
        if !item.is_nullish() {
            out.push_js(&item.to_js_string()?);
        }
    }
    Ok(out)
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Value::str(text)
    }
}

impl From<JsString> for Value {
    fn from(text: JsString) -> Self {
        Value::String(text)
    }
}

impl From<f64> for Value {
    fn from(n: f64) -> Self {
        Value::Number(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::{add, json};

    /// The fields of an injected instance and of the application are no `undefined` that
    /// nobody wrote.
    #[test]
    fn an_object_held_by_reference_hides_no_field() {
        let instance = Value::from_object(Object::injected(crate::di::Injected::Object {
            instance: Arc::new(1),
            dispatch: None,
        }));
        for value in [instance, Value::from_object(Object::app())] {
            assert!(crate::js::get(&value, "name").is_err());
            assert!(value.get(&JsString::from("name")).is_err());
            assert!(crate::js::set(&value, "name", Value::Null).is_err());
        }
    }

    fn json_of(value: &Value) -> String {
        json::stringify(value).unwrap().unwrap().to_string_lossy()
    }

    /// `String()` of a nested array recurses, as in V8: a full stack is its `RangeError`.
    /// A chain of `Map`s is freed without recursion.
    #[test]
    fn a_full_stack_is_a_range_error() {
        let error = crate::realm::finishes(|| {
            let mut value = Value::array(Vec::new());
            let mut table = Value::Null;
            for _ in 0..1_000_000 {
                value = Value::array(vec![value]);
                let mut map = Object::new_collection(false);
                map.collection_mut().unwrap().set(Value::Null, table);
                table = Value::from_object(map);
            }
            drop(table);
            let error = value.to_js_string().unwrap_err();
            (
                error.to_string(),
                format!("{:?}", crate::Thrown::from(error).report()),
            )
        });
        let text = "RangeError: Maximum call stack size exceeded";
        assert_eq!(error.0, text);
        assert!(error.1.contains(text), "{}", error.1);
    }

    /// What JSON can have in an object's `toString`, and the object itself.
    #[test]
    fn an_own_to_string_is_no_text() {
        for error in crate::realm::finishes(|| {
            let own = Value::object(vec![("toString", Value::str("x"))]);
            let itself = Value::object(vec![]);
            crate::js::set(&itself, "toString", itself.clone()).unwrap();
            [own.to_js_string(), itself.to_js_string()]
        }) {
            assert_eq!(
                error,
                Err(TypeError(
                    "Cannot convert object to primitive value".to_owned()
                ))
            );
        }
    }

    /// The refusal names the object, which the lookup of its kind has borrowed.
    #[test]
    fn a_method_of_an_opaque_built_in_is_refused() {
        let refusal = crate::realm::finishes(|| {
            let bytes = crate::js::node::uint8_array(vec![1]);
            crate::js::node::method("at", &bytes, &[], "bytes.at").map(|_| ())
        });
        assert_eq!(
            refusal.unwrap_err().report(),
            "nest-ultrafast does not support `at()` of a `Uint8Array` yet"
        );
    }

    #[test]
    fn integer_keys_come_first() {
        let object = Value::object(vec![
            ("name", Value::str("x")),
            ("10", Value::Bool(true)),
            ("2", Value::Null),
            ("01", Value::Number(1.0)),
            ("name", Value::str("y")),
        ]);
        assert_eq!(
            json_of(&object),
            r#"{"2":null,"10":true,"name":"y","01":1}"#
        );
    }

    #[test]
    fn plus_follows_javascript() {
        let sum = |a: Value, b: Value| add(&a, &b).unwrap();
        assert!(sum(Value::Number(1.0), Value::Number(2.0)).strict_equals(&Value::Number(3.0)));
        assert!(sum(Value::str("1"), Value::Number(2.0)).strict_equals(&Value::str("12")));
        assert!(sum(Value::Bool(true), Value::Null).strict_equals(&Value::Number(1.0)));
        assert!(
            sum(Value::Undefined, Value::Number(1.0))
                .to_number()
                .unwrap()
                .is_nan()
        );
        let list = Value::array(vec![Value::Number(1.0), Value::Null, Value::array(vec![])]);
        assert!(sum(list, Value::str("!")).strict_equals(&Value::str("1,,!")));
        let object = Value::object(vec![]);
        assert!(sum(object, Value::Number(1.0)).strict_equals(&Value::str("[object Object]1")));
    }

    #[test]
    fn null_prototype_objects_cannot_become_strings() {
        let bare = Value::from_object(Object::with_null_prototype());
        assert!(bare.to_js_string().is_err());
        assert!(add(&bare, &Value::str("")).is_err());
        assert_eq!(json_of(&bare), "{}");
    }

    #[test]
    fn strict_equality() {
        let a = Value::array(vec![]);
        assert!(a.strict_equals(&a.clone()));
        assert!(!a.strict_equals(&Value::array(vec![])));
        assert!(!Value::Number(f64::NAN).strict_equals(&Value::Number(f64::NAN)));
        assert!(Value::Number(0.0).strict_equals(&Value::Number(-0.0)));
        assert!(!Value::str("1").strict_equals(&Value::Number(1.0)));
    }

    #[test]
    fn property_reads() {
        let key = JsString::from;
        assert!(Value::Undefined.get(&key("x")).is_err());
        assert!(
            Value::str("🦀")
                .get(&key("length"))
                .unwrap()
                .strict_equals(&Value::Number(2.0))
        );
        assert!(matches!(
            Value::Number(1.0).get(&key("x")).unwrap(),
            Value::Undefined
        ));
    }
}
