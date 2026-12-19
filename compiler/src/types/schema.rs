//! `schema(Recipe)`, `schema([Recipe])`, `schema({total: number})` and `schema(weatherIn)`: a
//! type (a shape, a model's row, a list or a record of them), or a fn's parameters, as a JSON
//! Schema, worked out when the program is compiled and written into it as a literal. What a
//! model is told to answer in (structured outputs), what a tool the model may call takes, and
//! what another service is told a value is, are then the program's own types, said once. The
//! comment above a shape's field (and above the shape, and above the fn) is its `description`
//! (`build.rs`, `schema_docs`). `check(value, Recipe)` (outside.rs) holds a value to the same
//! type as the program runs.
//!
//! What is written: every object `additionalProperties: false`, its fields all in `properties`,
//! those that are not `T?` (nor `json`) in `required` (with `{strict: true}`, every one, as the
//! strict structured outputs of model services ask: a `T?` is then said as may-be-null); `T?` as
//! `anyOf: [T, null]`; `T[]` as an array; `json` as `{}` (anything); bytes as a base64 string. A
//! shape inside is written out where it stands, so the schema needs no `$ref`, but for a shape
//! that holds itself, written once under `$defs` and named by `$ref`. A fn has no JSON Schema
//! (H313).

use super::*;
use crate::api::Json;

fn st(text: &str) -> Json {
    Json::Str(text.to_string())
}

fn ty1(name: &str) -> Json {
    Json::Obj(vec![("type".into(), st(name))])
}

impl Checker {
    /// `{strict: true}` written out as `schema`'s options.
    pub(super) fn strict_of(o: Option<&Expr>) -> bool {
        matches!(o, Some(Expr::Object(fs)) if fs.iter().any(|(k, v)| k == "strict" && matches!(v, Expr::Bool(true))))
    }

    /// `schema(weatherIn)`: a fn's parameters, kept for the emitter by where `schema` stands.
    pub(super) fn schema_of_fn(&mut self, name: &str, at: Pos, strict: bool, p: Pos) {
        let (Some(Y::Fn(pt, _)), Some(names)) =
            (self.lookup(name).map(|v| v.declared.clone()), self.fparams.get(name).cloned())
        else {
            return;
        };
        // (A parameter of a fn's type is the program's to pass, not the model's to write.)
        let fields: Vec<(String, Type)> =
            names.into_iter().zip(pt).filter(|((_, a_fn), _)| !a_fn).map(|((n, _), t)| (n, t)).collect();
        let mut inside = Vec::new();
        let mut defs = Vec::new();
        let made = self
            .record_schema(&fields, None, strict, &mut inside, &mut defs)
            .map(|s| self.described(s, &format!("fn:{name}")));
        let made = made.and_then(|s| self.with_defs(s, defs, strict));
        self.schema_kept(made, name, at, p);
    }

    /// `schema(T)`: a type's schema (`shape`: the shape's name, for its description).
    pub(super) fn schema_of_type(&mut self, t: &Type, shape: Option<&str>, at: Pos, strict: bool, p: Pos) {
        let mut inside = Vec::new();
        let mut defs = Vec::new();
        let made = self.schema_of(t, strict, &mut inside, &mut defs);
        let made = match shape {
            Some(n) => made.map(|s| self.described(s, &format!("shape:{n}"))),
            None => made,
        };
        let made = made.and_then(|s| self.with_defs(s, defs, strict));
        let shown = shape.map(|n| n.to_string()).unwrap_or_else(|| self.show(t));
        self.schema_kept(made, &shown, at, p);
    }

    /// The shapes that hold themselves, written once each under `$defs` (each written with
    /// itself as the one it is inside, so that it names itself by `$ref`).
    fn with_defs(&self, root: Json, mut defs: Vec<String>, strict: bool) -> Result<Json, String> {
        let mut written = Vec::new();
        let mut i = 0;
        while i < defs.len() {
            let n = defs[i].clone();
            let mut inside = vec![n.clone()];
            let fs: Vec<(String, Type)> = self
                .shapes
                .get(&n)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|(k, _)| !k.starts_with('$'))
                .collect();
            let one = self.record_schema(&fs, Some(&n), strict, &mut inside, &mut defs)?;
            written.push((n.clone(), self.described(one, &format!("shape:{n}"))));
            i += 1;
        }
        if written.is_empty() {
            return Ok(root);
        }
        Ok(match root {
            Json::Obj(mut fs) => {
                fs.push(("$defs".into(), Json::Obj(written)));
                Json::Obj(fs)
            }
            other => Json::Obj(vec![("allOf".into(), Json::Arr(vec![other])), ("$defs".into(), Json::Obj(written))]),
        })
    }

    fn schema_kept(&mut self, made: Result<Json, String>, name: &str, at: Pos, p: Pos) {
        match made {
            Ok(s) => {
                self.outside.borrow_mut().insert(at, s.compact());
            }
            Err(why) => {
                let msg = format!("`{name}` cannot be written as a JSON Schema: {why}");
                let fix = "give it a shape of texts, numbers, bools, bytes, lists, `T?` and other shapes (`json` for anything), and keep fns out of it";
                self.err(p, "H313", &msg, Some(fix));
            }
        }
    }

    fn described(&self, s: Json, key: &str) -> Json {
        match (s, self.docs.get(key)) {
            (Json::Obj(mut fs), Some(d)) => {
                fs.insert(0, ("description".into(), st(d)));
                Json::Obj(fs)
            }
            (s, _) => s,
        }
    }

    fn schema_of(
        &self,
        t: &Type,
        strict: bool,
        inside: &mut Vec<String>,
        defs: &mut Vec<String>,
    ) -> Result<Json, String> {
        Ok(match t {
            Y::Num => ty1("number"),
            Y::Str => ty1("string"),
            Y::Bool => ty1("boolean"),
            Y::None => ty1("null"),
            Y::Unknown => Json::Obj(vec![]),
            Y::Bytes => Json::Obj(vec![("type".into(), st("string")), ("contentEncoding".into(), st("base64"))]),
            Y::TypedArray(_) => Json::Obj(vec![("type".into(), st("array")), ("items".into(), ty1("number"))]),
            Y::Fn(..) => return Err("a fn is not a value JSON can hold".into()),
            Y::Fail(t) => self.schema_of(t, strict, inside, defs)?,
            Y::Array(t) => Json::Obj(vec![
                ("type".into(), st("array")),
                ("items".into(), self.schema_of(t, strict, inside, defs)?),
            ]),
            Y::Opt(t) => Json::Obj(vec![(
                "anyOf".into(),
                Json::Arr(vec![self.schema_of(t, strict, inside, defs)?, ty1("null")]),
            )]),
            Y::Rec(fs) => self.record_schema(
                &fs.iter().filter(|(k, _)| !k.starts_with('$')).cloned().collect::<Vec<_>>(),
                None,
                strict,
                inside,
                defs,
            )?,
            Y::Shape(n) => {
                // (A shape that holds itself is the one kind written once, in `$defs`, and named there.)
                if inside.contains(n) {
                    if !defs.contains(n) {
                        defs.push(n.clone());
                    }
                    return Ok(Json::Obj(vec![("$ref".into(), st(&format!("#/$defs/{n}")))]));
                }
                let fs: Vec<(String, Type)> = self
                    .shapes
                    .get(n)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(k, _)| !k.starts_with('$'))
                    .collect();
                inside.push(n.clone());
                let s = self.record_schema(&fs, Some(n), strict, inside, defs)?;
                inside.pop();
                s
            }
        })
    }

    fn record_schema(
        &self,
        fs: &[(String, Type)],
        shape: Option<&str>,
        strict: bool,
        inside: &mut Vec<String>,
        defs: &mut Vec<String>,
    ) -> Result<Json, String> {
        let mut props = Vec::new();
        let mut required = Vec::new();
        for (k, t) in fs {
            let mut one = self.schema_of(t, strict, inside, defs)?;
            if let (Some(n), Json::Obj(f)) = (shape, &mut one) {
                if let Some(d) = self.docs.get(&format!("{n}.{k}")) {
                    f.insert(0, ("description".into(), st(d)));
                }
            }
            props.push((k.clone(), one));
            if strict || !matches!(t, Y::Opt(_) | Y::Unknown | Y::None) {
                required.push(st(k));
            }
        }
        Ok(Json::Obj(vec![
            ("type".into(), st("object")),
            ("properties".into(), Json::Obj(props)),
            ("required".into(), Json::Arr(required)),
            ("additionalProperties".into(), Json::Bool(false)),
        ]))
    }
}
