//! Both template and programmable plugins produce data for the same preview.
//! Scripts have no host callbacks, module loader, filesystem or process API.
mod script;
use crate::*;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
pub type Arguments = BTreeMap<String, f64>;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plugin {
    version: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub parameters: BTreeMap<String, Parameter>,
    #[serde(default)]
    commands: Vec<Value>,
    #[serde(default)]
    script: Vec<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parameter {
    pub label: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
}
impl Plugin {
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = storage::read_bytes(path, 256 * 1024)?;
        if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("rhai"))
        {
            let code = std::str::from_utf8(&bytes).map_err(storage::err)?;
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Design script");
            return Self::parse(
                &serde_json::to_vec(&serde_json::json!({"version":2,"name":name,"script":[code]}))
                    .map_err(storage::err)?,
            );
        }
        Self::parse(&bytes)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 256 * 1024 {
            return Err("Plugin is larger than 256 KiB".into());
        }
        let spec: Self = serde_json::from_slice(bytes).map_err(storage::err)?;
        if !matches!(spec.version, 1 | 2)
            || spec.name.trim().is_empty()
            || spec.name.len() > 128
            || spec.description.len() > 1024
            || (spec.version == 1 && (spec.commands.is_empty() || !spec.script.is_empty()))
            || (spec.version == 2
                && (spec.script.is_empty()
                    || !spec.commands.is_empty()
                    || spec.script.len() > 1024))
            || spec.commands.len() > 512
            || spec.parameters.len() > 32
        {
            return Err(
                "Use version 1 commands or a version 2 script with up to 32 parameters".into(),
            );
        }
        for (k, v) in &spec.parameters {
            if k.is_empty()
                || k.len() > 64
                || k == "selection"
                || !k.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                || v.label.len() > 100
                || !(-1e6..=1e6).contains(&v.min)
                || !(-1e6..=1e6).contains(&v.max)
                || !(v.min..=v.max).contains(&v.default)
            {
                return Err(format!("Invalid plugin parameter {k}"));
            }
        }
        // Verify command shapes before opening the parameter panel.
        if spec.version == 1 {
            spec.expand(&Arguments::new(), Some(1))?;
        } else {
            script::verify(&spec.script.join("\n"))?;
        }
        Ok(spec)
    }
    pub fn defaults(&self) -> Arguments {
        self.parameters
            .iter()
            .map(|(key, p)| (key.clone(), p.default))
            .collect()
    }
    fn values(&self, args: &Arguments) -> Result<Arguments> {
        let mut values = self.defaults();
        for (key, &value) in args {
            let spec = self
                .parameters
                .get(key)
                .ok_or_else(|| format!("Unknown parameter {key}"))?;
            if !(spec.min..=spec.max).contains(&value) {
                return Err(format!(
                    "{} must be between {} and {}",
                    spec.label, spec.min, spec.max
                ));
            }
            values.insert(key.clone(), value);
        }
        Ok(values)
    }
    pub fn run(
        &self,
        p: &Project,
        level: usize,
        args: &Arguments,
        selection: Option<Id>,
    ) -> Result<Vec<Command>> {
        let commands = if self.version == 1 {
            self.expand(args, selection)?
        } else {
            script::run(
                &self.script.join("\n"),
                p,
                level,
                &self.values(args)?,
                selection,
            )?
        };
        p.preview(level, &commands)?;
        Ok(commands)
    }
    pub fn expand(&self, args: &Arguments, selection: Option<Id>) -> Result<Vec<Command>> {
        if self.version != 1 {
            return Err("Use run with the current project for a script.".into());
        }
        let values = self.values(args)?;
        fn substitute(v: &mut Value, values: &Arguments, selection: Option<Id>) -> Result<()> {
            match v {
                Value::String(s) if s == "$selection" => {
                    *v = Value::from(selection.ok_or("Select an object first.")?)
                }
                Value::String(s) if s.starts_with('$') => {
                    let n = *values
                        .get(&s[1..])
                        .ok_or_else(|| format!("Undefined parameter {s}"))?;
                    *v = if n.fract() == 0. {
                        Value::from(n as i64)
                    } else {
                        Value::from(n)
                    }
                }
                Value::Array(a) => {
                    for item in a {
                        substitute(item, values, selection)?
                    }
                }
                Value::Object(o) => {
                    for item in o.values_mut() {
                        substitute(item, values, selection)?
                    }
                }
                _ => (),
            }
            Ok(())
        }
        self.commands
            .iter()
            .map(|raw| {
                let mut command = raw.clone();
                substitute(&mut command, &values, selection)?;
                serde_json::from_value(command).map_err(storage::err)
            })
            .collect()
    }
}
