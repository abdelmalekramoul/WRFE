//! A registry in memory, for the tests of this crate and of the setup program.

use std::cell::RefCell;

use crate::{Hive, Node, Res, Val};

/// A registry in memory. `fail_after`: how many writes work before every further one fails.
#[derive(Default)]
pub struct Mem {
    root: RefCell<Node>,
    pub fail_after: RefCell<Option<usize>>,
}

impl Mem {
    fn count(&self) -> Res<()> {
        if let Some(n) = self.fail_after.borrow_mut().as_mut() {
            if *n == 0 {
                return Err("denied".into());
            }
            *n -= 1;
        }
        Ok(())
    }
    fn at<R>(&self, path: &str, f: impl FnOnce(Option<&mut Node>) -> R) -> R {
        let mut root = self.root.borrow_mut();
        let mut at: Option<&mut Node> = Some(&mut root);
        for part in path.split('\\').filter(|p| !p.is_empty()) {
            at = at.and_then(|n| {
                let name = n.keys.keys().find(|k| k.eq_ignore_ascii_case(part)).cloned()?;
                n.keys.get_mut(&name)
            });
        }
        f(at)
    }
    pub fn text(&self, path: &str, name: &str, text: &str) {
        self.create(path).unwrap();
        self.set(path, name, &Val::text(text)).unwrap();
    }
    pub fn state(&self) -> Node {
        self.root.borrow().clone()
    }
}

impl Hive for Mem {
    fn read(&self, path: &str) -> Res<Option<Node>> {
        Ok(self.at(path, |n| n.map(|n| n.clone())))
    }
    fn exists(&self, path: &str) -> Res<bool> {
        Ok(self.at(path, |n| n.is_some()))
    }
    fn create(&self, path: &str) -> Res<()> {
        self.count()?;
        let mut root = self.root.borrow_mut();
        let mut at: &mut Node = &mut root;
        for part in path.split('\\') {
            let name = at.keys.keys().find(|k| k.eq_ignore_ascii_case(part)).cloned().unwrap_or_else(|| part.to_string());
            at = at.keys.entry(name).or_default();
        }
        Ok(())
    }
    fn set(&self, path: &str, name: &str, val: &Val) -> Res<()> {
        self.count()?;
        self.at(path, |n| n.unwrap().values.insert(name.to_string(), val.clone()));
        Ok(())
    }
    fn get(&self, path: &str, name: &str) -> Res<Option<Val>> {
        Ok(self.at(path, |n| n.and_then(|n| n.values.get(name).cloned())))
    }
    fn remove_value(&self, path: &str, name: &str) -> Res<()> {
        self.at(path, |n| n.map(|n| n.values.remove(name)));
        Ok(())
    }
    fn remove_tree(&self, path: &str) -> Res<()> {
        let (up, last) = path.rsplit_once('\\').unwrap();
        self.at(up, |n| {
            if let Some(n) = n {
                n.keys.retain(|k, _| !k.eq_ignore_ascii_case(last));
            }
        });
        Ok(())
    }
    fn is_empty(&self, path: &str) -> Res<bool> {
        Ok(self.at(path, |n| n.is_some_and(|n| n.values.is_empty() && n.keys.is_empty())))
    }
}
