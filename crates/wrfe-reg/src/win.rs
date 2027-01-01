//! The real registry: `HKEY_CURRENT_USER`, seen from a 64-bit process (both the 64-bit and the 32-bit classes are there by name).

use crate::{Hive, Node, Res, Val};
use windows_registry::{CURRENT_USER, Key, Type};
use windows_result::Error;

/// The signed-in user's registry.
pub struct User;

const NOT_FOUND: [i32; 2] = [0x8007_0002_u32 as i32, 0x8007_0003_u32 as i32];

fn missing(e: &Error) -> bool {
    NOT_FOUND.contains(&e.code().0)
}

fn told(what: &str, path: &str) -> impl Fn(Error) -> String {
    let (what, path) = (what.to_string(), path.to_string());
    move |e| format!(r"{what} HKEY_CURRENT_USER\{path}: {e}")
}

fn number(t: Type) -> u32 {
    match t {
        Type::U32 => 4,
        Type::U64 => 11,
        Type::String => 1,
        Type::ExpandString => 2,
        Type::MultiString => 7,
        Type::Bytes => 3,
        Type::Other(n) => n,
    }
}

fn kind(n: u32) -> Type {
    match n {
        4 => Type::U32,
        11 => Type::U64,
        1 => Type::String,
        2 => Type::ExpandString,
        7 => Type::MultiString,
        3 => Type::Bytes,
        n => Type::Other(n),
    }
}

fn node(key: &Key) -> windows_registry::Result<Node> {
    let mut out = Node::default();
    for (name, v) in key.values()? {
        out.values.insert(name, Val { kind: number(v.ty()), data: v.to_vec() });
    }
    for name in key.keys()? {
        let sub = node(&key.open(&name)?)?;
        out.keys.insert(name, sub);
    }
    Ok(out)
}

impl Hive for User {
    fn read(&self, path: &str) -> Res<Option<Node>> {
        match CURRENT_USER.open(path) {
            Ok(k) => node(&k).map(Some).map_err(told("cannot read", path)),
            Err(e) if missing(&e) => Ok(None),
            Err(e) => Err(told("cannot open", path)(e)),
        }
    }

    fn exists(&self, path: &str) -> Res<bool> {
        match CURRENT_USER.open(path) {
            Ok(_) => Ok(true),
            Err(e) if missing(&e) => Ok(false),
            Err(e) => Err(told("cannot open", path)(e)),
        }
    }

    fn create(&self, path: &str) -> Res<()> {
        CURRENT_USER.create(path).map(drop).map_err(told("cannot make", path))
    }

    fn set(&self, path: &str, name: &str, val: &Val) -> Res<()> {
        let k = CURRENT_USER.create(path).map_err(told("cannot open", path))?;
        k.set_bytes(name, kind(val.kind), &val.data).map_err(told("cannot write", path))
    }

    fn get(&self, path: &str, name: &str) -> Res<Option<Val>> {
        let k = match CURRENT_USER.open(path) {
            Ok(k) => k,
            Err(e) if missing(&e) => return Ok(None),
            Err(e) => return Err(told("cannot open", path)(e)),
        };
        match k.get_value(name) {
            Ok(v) => Ok(Some(Val { kind: number(v.ty()), data: v.to_vec() })),
            Err(e) if missing(&e) => Ok(None),
            Err(e) => Err(told("cannot read", path)(e)),
        }
    }

    fn remove_value(&self, path: &str, name: &str) -> Res<()> {
        let k = match CURRENT_USER.options().read().write().open(path) {
            Ok(k) => k,
            Err(e) if missing(&e) => return Ok(()),
            Err(e) => return Err(told("cannot open", path)(e)),
        };
        match k.remove_value(name) {
            Ok(()) => Ok(()),
            Err(e) if missing(&e) => Ok(()),
            Err(e) => Err(told("cannot remove a value of", path)(e)),
        }
    }

    fn remove_tree(&self, path: &str) -> Res<()> {
        match CURRENT_USER.remove_tree(path) {
            Ok(()) => Ok(()),
            Err(e) if missing(&e) => Ok(()),
            Err(e) => Err(told("cannot remove", path)(e)),
        }
    }

    fn is_empty(&self, path: &str) -> Res<bool> {
        Ok(self.read(path)?.is_some_and(|n| n.values.is_empty() && n.keys.is_empty()))
    }
}
