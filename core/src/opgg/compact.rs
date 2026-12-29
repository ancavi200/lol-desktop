//! Lector del formato de texto del MCP de OP.GG: unas líneas
//! `class Nombre: campo,campo` y después una expresión `Nombre(valor,...)`.

use std::collections::HashMap;

use anyhow::{Context, bail, ensure};
use serde_json::{Map, Value};

const MAX_DEPTH: u8 = 32;

/// Convierte la respuesta en JSON con nombres de campo.
pub fn parse(text: &str) -> anyhow::Result<Value> {
    let (header, body) = text
        .split_once("\n\n")
        .context("respuesta sin formato reconocido")?;

    let mut classes = HashMap::new();
    for line in header.lines() {
        let (name, fields) = line
            .strip_prefix("class ")
            .and_then(|rest| rest.split_once(": "))
            .with_context(|| format!("definición no reconocida: {line}"))?;
        classes.insert(name, fields.split(',').collect::<Vec<_>>());
    }

    let mut parser = Parser {
        rest: body.trim(),
        classes,
    };
    let value = parser.value(0)?;
    ensure!(parser.rest.is_empty(), "sobra texto al final");
    Ok(value)
}

struct Parser<'a> {
    rest: &'a str,
    classes: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Parser<'a> {
    fn eat(&mut self, expected: char) -> bool {
        match self.rest.trim_start().strip_prefix(expected) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn list(&mut self, end: char, depth: u8) -> anyhow::Result<Vec<Value>> {
        let mut values = Vec::new();
        while !self.eat(end) {
            if !values.is_empty() {
                ensure!(self.eat(','), "falta una coma");
            }
            values.push(self.value(depth + 1)?);
        }
        Ok(values)
    }

    fn value(&mut self, depth: u8) -> anyhow::Result<Value> {
        ensure!(depth < MAX_DEPTH, "respuesta demasiado anidada");
        self.rest = self.rest.trim_start();
        if self.eat('[') {
            return Ok(Value::Array(self.list(']', depth)?));
        }
        if self.rest.starts_with('"') {
            let mut stream = serde_json::Deserializer::from_str(self.rest).into_iter::<String>();
            let text = stream.next().context("cadena vacía")??;
            self.rest = &self.rest[stream.byte_offset()..];
            return Ok(Value::String(text));
        }

        let end = self
            .rest
            .find([',', ')', ']', '('])
            .unwrap_or(self.rest.len());
        let token = self.rest[..end].trim();
        self.rest = &self.rest[end..];
        if !self.eat('(') {
            return serde_json::from_str(token)
                .with_context(|| format!("valor no reconocido: {token}"));
        }

        let values = self.list(')', depth)?;
        let Some(fields) = self.classes.get(token) else {
            bail!("clase sin definir: {token}");
        };
        ensure!(
            fields.len() == values.len(),
            "{token}: número de campos distinto"
        );
        let object: Map<String, Value> = fields
            .iter()
            .map(|field| (*field).to_owned())
            .zip(values)
            .collect();
        Ok(Value::Object(object))
    }
}
