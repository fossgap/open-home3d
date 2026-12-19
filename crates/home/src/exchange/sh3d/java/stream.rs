//! Data-only subset of the Java serialization wire format. References are
//! integer offsets in an arena, including cycles between neighbouring walls.
//! Class names are metadata. There is no VM, class loading or method dispatch.
use crate::{Result, storage::err};
use std::sync::Arc;

const LIMIT: usize = 1_500_000;
const DEPTH: usize = 128;
const NULL: usize = 0;
#[derive(Clone, Copy, Default)]
enum Value {
    #[default]
    Empty,
    Bool(bool),
    Int(i64),
    Real(f64),
    Ref(usize),
}
#[derive(Default)]
struct Record {
    name: Arc<str>,
    fields: Vec<(Arc<str>, Value)>,
    items: Vec<Value>,
}
struct Descriptor {
    name: Arc<str>,
    flags: u8,
    fields: Vec<(u8, Arc<str>)>,
    parent: usize,
}
enum Slot {
    Reserved,
    Text(String),
    Class(Arc<Descriptor>),
    Object(Record),
}

struct Reader<'a> {
    bytes: &'a [u8],
    slots: Vec<Slot>,
    budget: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (part, rest) = self
            .bytes
            .split_at_checked(n)
            .ok_or("Truncated legacy Home data.")?;
        self.bytes = rest;
        Ok(part)
    }
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?.try_into().map_err(err)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn short(&mut self) -> Result<usize> {
        Ok(u16::from_be_bytes(self.bytes()?) as usize)
    }
    fn word(&mut self) -> Result<usize> {
        Ok(u32::from_be_bytes(self.bytes()?) as usize)
    }
    fn string(&mut self, long: bool) -> Result<String> {
        let len = if long {
            usize::try_from(u64::from_be_bytes(self.bytes()?)).map_err(err)?
        } else {
            self.short()?
        };
        if len > 1024 * 1024 {
            return Err("Oversized string in legacy Home.".into());
        }
        let mut bytes = self.take(len)?;
        if let Ok(text) = std::str::from_utf8(bytes) {
            return Ok(text.to_owned());
        }
        // Modified UTF-8 represents NUL as c0 80 and encodes supplementary
        // characters as two surrogate code units.
        let mut units = Vec::with_capacity(bytes.len());
        while let Some((&lead, rest)) = bytes.split_first() {
            bytes = rest;
            let (mut value, count) = match lead {
                0..=127 => (lead as u16, 0),
                0xc0..=0xdf => ((lead & 31) as u16, 1),
                0xe0..=0xef => ((lead & 15) as u16, 2),
                _ => return Err("Invalid legacy text encoding.".into()),
            };
            for _ in 0..count {
                let (&b, rest) = bytes.split_first().ok_or("Truncated legacy text.")?;
                if b & 0xc0 != 0x80 {
                    return Err("Invalid legacy text encoding.".into());
                }
                bytes = rest;
                value = (value << 6) | (b & 63) as u16;
            }
            units.push(value);
        }
        String::from_utf16(&units).map_err(err)
    }
    fn spend(&mut self, n: usize) -> Result<()> {
        self.budget = self
            .budget
            .checked_sub(n)
            .ok_or("Too many fields in legacy Home.")?;
        Ok(())
    }
    fn slot(&mut self, slot: Slot) -> Result<usize> {
        let id = self.slots.len();
        if id > 250_000 {
            return Err("Too many objects in legacy Home.".into());
        }
        self.slots.push(slot);
        Ok(id)
    }
    fn reference(&mut self) -> Result<usize> {
        let id = self
            .word()?
            .checked_sub(0x7e0000)
            .ok_or("Invalid legacy reference.")?
            + 1;
        if id >= self.slots.len() {
            return Err("Unknown legacy reference.".into());
        }
        Ok(id)
    }
    fn class(&self, id: usize) -> Result<Arc<Descriptor>> {
        match self.slots.get(id) {
            Some(Slot::Class(desc)) => Ok(Arc::clone(desc)),
            _ => Err("Invalid legacy class descriptor.".into()),
        }
    }
    fn descriptor(&mut self, depth: usize) -> Result<usize> {
        if depth > DEPTH {
            return Err("Excessive nesting in legacy class data.".into());
        }
        match self.byte()? {
            0x70 => Ok(NULL),
            0x71 => {
                let id = self.reference()?;
                self.class(id)?;
                Ok(id)
            }
            0x72 => {
                let name = self.string(false)?.into();
                self.take(8)?; // serialVersionUID
                let id = self.slot(Slot::Reserved)?;
                let flags = self.byte()?;
                if flags & 4 != 0 {
                    return Err("Externalizable records are unsupported in legacy Home.".into());
                }
                let count = self.short()?;
                if count > 1024 {
                    return Err("Oversized legacy class descriptor.".into());
                }
                self.spend(count)?;
                let mut fields = Vec::with_capacity(count);
                for _ in 0..count {
                    let k = self.byte()?;
                    let field = self.string(false)?.into();
                    if matches!(k, b'L' | b'[') {
                        let value = self.object(depth + 1)?;
                        if !matches!(self.slots[value], Slot::Text(_)) {
                            return Err("Missing legacy field type.".into());
                        }
                    }
                    fields.push((k, field))
                }
                self.annotations(depth, &mut Vec::new())?;
                let parent = self.descriptor(depth + 1)?;
                self.slots[id] = Slot::Class(Arc::new(Descriptor {
                    name,
                    flags,
                    fields,
                    parent,
                }));
                Ok(id)
            }
            _ => Err("Unsupported legacy class descriptor.".into()),
        }
    }
    fn annotations(&mut self, depth: usize, items: &mut Vec<Value>) -> Result<()> {
        loop {
            match self.bytes.first() {
                Some(0x78) => {
                    self.take(1)?;
                    break;
                }
                Some(0x77) => {
                    self.take(1)?;
                    let count = self.byte()?;
                    self.take(count as usize)?;
                }
                Some(0x7a) => {
                    self.take(1)?;
                    let count = self.word()?;
                    self.take(count)?;
                }
                _ => {
                    self.spend(1)?;
                    items.push(Value::Ref(self.object(depth + 1)?));
                }
            }
        }
        Ok(())
    }
    fn value(&mut self, ty: u8, depth: usize) -> Result<Value> {
        Ok(match ty {
            b'Z' => Value::Bool(self.byte()? != 0),
            b'B' => Value::Int(self.byte()? as i8 as i64),
            b'C' => Value::Int(self.short()? as i64),
            b'S' => Value::Int(i16::from_be_bytes(self.bytes()?) as i64),
            b'I' => Value::Int(i32::from_be_bytes(self.bytes()?) as i64),
            b'J' => Value::Int(i64::from_be_bytes(self.bytes()?)),
            b'F' => Value::Real(f32::from_be_bytes(self.bytes()?) as f64),
            b'D' => Value::Real(f64::from_be_bytes(self.bytes()?)),
            b'L' | b'[' => Value::Ref(self.object(depth + 1)?),
            _ => return Err("Unknown legacy field type.".into()),
        })
    }
    fn object(&mut self, depth: usize) -> Result<usize> {
        if depth > DEPTH {
            return Err("Excessive nesting in legacy Home.".into());
        }
        let ty = self.byte()?;
        match ty {
            0x70 => Ok(NULL),
            0x71 => self.reference(),
            0x74 | 0x7c => {
                let s = self.string(ty == 0x7c)?;
                self.slot(Slot::Text(s))
            }
            0x73 | 0x75 | 0x76 | 0x7e => {
                let cid = self.descriptor(depth + 1)?;
                let class = self.class(cid)?;
                let id = self.slot(Slot::Reserved)?;
                let mut out = Record {
                    name: class.name.clone(),
                    ..Record::default()
                };
                match ty {
                    0x75 => {
                        let Some([b'[', key, ..]) = out.name.as_bytes().get(..) else {
                            return Err("Invalid legacy array.".into());
                        };
                        let count = self.word()?;
                        self.spend(count)?;
                        if count > self.bytes.len() {
                            return Err("Truncated legacy array.".into());
                        }
                        for _ in 0..count {
                            out.items.push(self.value(*key, depth)?);
                        }
                    }
                    0x76 => (),
                    0x7e => out.items.push(Value::Ref(self.object(depth + 1)?)),
                    _ => {
                        let mut chain = vec![class];
                        while let Some(c) = chain.last().filter(|c| c.parent != NULL) {
                            if chain.len() > 64 {
                                return Err("Too many legacy base classes.".into());
                            }
                            chain.push(self.class(c.parent)?);
                        }
                        self.spend(chain.len())?;
                        for c in chain.into_iter().rev() {
                            self.spend(c.fields.len())?;
                            for (ty, field) in &c.fields {
                                out.fields.push((field.clone(), self.value(*ty, depth)?));
                            }
                            if c.flags & 1 != 0 {
                                self.annotations(depth, &mut out.items)?;
                            }
                        }
                    }
                }
                self.slots[id] = Slot::Object(out);
                Ok(id)
            }
            _ => Err(format!("Unsupported legacy Home data marker {ty:#x}.")),
        }
    }
}

pub(super) struct Home {
    slots: Vec<Slot>,
    root: usize,
}
#[derive(Clone, Copy)]
pub(super) struct Object<'a> {
    home: &'a Home,
    pub id: usize,
}
impl Home {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let bytes = bytes
            .strip_prefix(&[0xac, 0xed, 0, 5])
            .ok_or("Unknown legacy Home header.")?;
        let mut r = Reader {
            bytes,
            slots: vec![Slot::Reserved],
            budget: LIMIT,
        };
        let root = r.object(0)?;
        let home = Self {
            slots: r.slots,
            root,
        };
        if home.root().name() != "com.eteks.sweethome3d.model.Home" {
            return Err("The legacy record does not contain a Sweet Home 3D home.".into());
        }
        Ok(home)
    }
    pub fn root(&self) -> Object<'_> {
        Object {
            home: self,
            id: self.root,
        }
    }
}
impl<'a> Object<'a> {
    fn record(self) -> Option<&'a Record> {
        match self.home.slots.get(self.id)? {
            Slot::Object(record) => Some(record),
            _ => None,
        }
    }
    pub fn name(self) -> &'a str {
        self.record().map_or("", |r| &r.name)
    }
    fn value(self, key: &str) -> Value {
        self.record()
            .and_then(|r| {
                r.fields
                    .iter()
                    .rev()
                    .find(|(k, _)| &**k == key)
                    .map(|p| p.1)
            })
            .unwrap_or_default()
    }
    fn object(self, value: Value) -> Self {
        if let Value::Ref(id) = value {
            Self {
                home: self.home,
                id,
            }
        } else {
            Self {
                home: self.home,
                id: NULL,
            }
        }
    }
    pub fn child(self, key: &str) -> Self {
        self.object(self.value(key))
    }
    pub fn present(self) -> bool {
        self.id != NULL && self.record().is_some()
    }
    pub fn text(self, key: &str) -> Option<&'a str> {
        match &self.home.slots[self.child(key).id] {
            Slot::Text(s) => Some(s),
            _ => None,
        }
    }
    pub fn bool(self, key: &str) -> Option<bool> {
        match self.value(key) {
            Value::Bool(v) => Some(v),
            _ => None,
        }
    }
    fn unpack(self, value: Value) -> Option<f64> {
        let obj = self.object(value);
        let value = if obj.present() {
            if obj.name() == "java.math.BigDecimal" {
                let int = obj.child("intVal");
                let Value::Int(scale) = obj.value("scale") else {
                    return None;
                };
                let Value::Int(sign) = int.value("signum") else {
                    return None;
                };
                if !(-20..=20).contains(&scale) {
                    return None;
                }
                let bytes = int.child("magnitude").values();
                if bytes.len() > 8 {
                    return None;
                }
                let mut n = 0u64;
                for b in bytes {
                    let Value::Int(b) = b else { return None };
                    n = (n << 8) | (*b as u8 as u64);
                }
                return Some(n as f64 * sign as f64 * 10f64.powi(-(scale as i32)));
            }
            obj.value("value")
        } else {
            value
        };
        match value {
            Value::Int(n) => Some(n as f64),
            Value::Real(x) => Some(x),
            _ => None,
        }
    }
    pub fn number(self, key: &str) -> Option<f64> {
        self.unpack(self.value(key))
    }
    pub fn at(self, n: usize) -> Option<f64> {
        self.unpack(*self.values().get(n)?)
    }
    fn values(self) -> &'a [Value] {
        self.record().map_or(&[], |r| r.items.as_slice())
    }
    pub fn strings(self) -> impl Iterator<Item = &'a str> {
        self.values()
            .iter()
            .filter_map(move |v| match self.home.slots.get(self.object(*v).id)? {
                Slot::Text(s) => Some(s.as_str()),
                _ => None,
            })
    }
    pub fn members(self) -> impl Iterator<Item = Self> {
        // List implementations with an array backing store or a wrapper
        // around another list. Limit unwrapping even for cyclic streams.
        let mut list = self;
        for _ in 0..4 {
            if !list.values().is_empty() {
                break;
            }
            let Some(inner) = ["a", "array", "elementData", "list", "c", "delegate"]
                .into_iter()
                .map(|s| list.child(s))
                .find(|v| v.present())
            else {
                break;
            };
            list = inner;
        }
        list.values()
            .iter()
            .map(move |v| self.object(*v))
            .filter(|obj| obj.present())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modified_utf8_and_invalid_handle() {
        let mut r = Reader {
            bytes: &[0, 8, 0xc0, 0x80, 0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x8a],
            slots: vec![],
            budget: 10,
        };
        assert_eq!(r.string(false).unwrap(), "\0😊");
        for bad in [
            &[0xac, 0xed, 0, 5, 0x71, 0, 0x7e, 0, 0][..],
            &[0xac, 0xed, 0, 5, 0x74, 0, 3, 97],
            &[0xac, 0xed, 0, 5, 0x73, 0x70],
            &[0xac, 0xed, 0, 5, 0x72, 0, 0],
        ] {
            assert!(Home::parse(bad).is_err());
        }
    }
}
