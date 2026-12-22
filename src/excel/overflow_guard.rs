//! # Bloqueio de transbordamento visual em passagem única (zero alocação)
//!
//! Quando uma célula vazia está imediatamente à direita de uma coluna
//! [`ColumnFormat::Text`] não vazia, o escritor grava `" "` na mesma passagem da
//! escrita, impedindo que o texto longo transborde sobre a célula vizinha no Excel.
//! O espaço injetado não propaga o bloqueio em cadeia.

use std::fmt::Write;

use serde::ser::{
    self, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant, SerializeTuple,
    SerializeTupleStruct, SerializeTupleVariant, Serializer,
};
use serde::{Deserialize, Serialize};

use super::auto_fit::ColumnFormat;

/// Classificação mínima de um campo para fins de transbordamento (1 byte na stack).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldKind {
    Empty,
    NonEmptyText,
    Other,
}

impl FieldKind {
    /// Classifica um texto sem alocar memória.
    #[inline]
    pub fn from_str_value(s: &str) -> Self {
        if s.trim().is_empty() {
            Self::Empty
        } else {
            Self::NonEmptyText
        }
    }
}

/// Estado de uma linha: registra apenas se a célula anterior era texto não vazio.
#[derive(Debug, Default)]
pub struct OverflowGuard {
    texto_anterior: bool,
}

impl OverflowGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Decide se a célula atual (vazia) deve receber `" "` para bloquear o
    /// transbordamento do texto à esquerda; atualiza o estado da linha.
    #[inline]
    pub fn bloquear(&mut self, esquerda_e_texto: bool, atual: FieldKind) -> bool {
        let bloquear = esquerda_e_texto && self.texto_anterior && atual == FieldKind::Empty;
        self.texto_anterior = atual == FieldKind::NonEmptyText;
        bloquear
    }
}

/// Envolve uma fatia de structs para serializá-la no `Worksheet` bloqueando
/// transbordamentos de texto em uma única passagem e sem alocações no heap.
pub struct SheetGuard<'a, T> {
    lines: &'a [T],
    column_names: &'a [&'static str],
    kinds: &'a [ColumnFormat],
}

impl<'a, T> SheetGuard<'a, T> {
    pub const fn new(
        lines: &'a [T],
        column_names: &'a [&'static str],
        kinds: &'a [ColumnFormat],
    ) -> Self {
        Self {
            lines,
            column_names,
            kinds,
        }
    }
}

impl<T: Serialize> Serialize for SheetGuard<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.lines.len()))?;
        for line in self.lines {
            seq.serialize_element(&RowGuard::new(line, self.column_names, self.kinds))?;
        }
        seq.end()
    }
}

/// Envolve uma única linha para serializá-la no `Worksheet` com bloqueio de transbordamento.
pub struct RowGuard<'a, T> {
    line: &'a T,
    column_names: &'a [&'static str],
    kinds: &'a [ColumnFormat],
}

impl<'a, T> RowGuard<'a, T> {
    pub const fn new(
        line: &'a T,
        column_names: &'a [&'static str],
        kinds: &'a [ColumnFormat],
    ) -> Self {
        Self {
            line,
            column_names,
            kinds,
        }
    }
}

impl<T: Serialize> Serialize for RowGuard<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.line.serialize(GuardSerializer {
            inner: serializer,
            column_names: self.column_names,
            kinds: self.kinds,
        })
    }
}

#[derive(Debug)]
struct ClassifyError;

impl std::fmt::Display for ClassifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("erro na classificação de campo")
    }
}

impl std::error::Error for ClassifyError {}

impl ser::Error for ClassifyError {
    fn custom<T: std::fmt::Display>(_msg: T) -> Self {
        Self
    }
}

/// Classificador zero-sized que inspeciona um campo Serde sem alocar memória.
#[derive(Clone, Copy)]
struct FieldClassifier;

impl Serializer for FieldClassifier {
    type Ok = FieldKind;
    type Error = ClassifyError;

    type SerializeSeq = SeqClassifier;
    type SerializeTuple = SeqClassifier;
    type SerializeTupleStruct = SeqClassifier;
    type SerializeTupleVariant = SeqClassifier;
    type SerializeMap = SeqClassifier;
    type SerializeStruct = SeqClassifier;
    type SerializeStructVariant = SeqClassifier;

    #[inline]
    fn serialize_bool(self, _v: bool) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_i8(self, _v: i8) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_i16(self, _v: i16) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_i32(self, _v: i32) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_i64(self, _v: i64) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_i128(self, _v: i128) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_u8(self, _v: u8) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_u16(self, _v: u16) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_u32(self, _v: u32) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_u64(self, _v: u64) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_u128(self, _v: u128) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_f32(self, _v: f32) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_f64(self, _v: f64) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Other)
    }
    #[inline]
    fn serialize_char(self, v: char) -> Result<FieldKind, ClassifyError> {
        Ok(if v.is_whitespace() {
            FieldKind::Empty
        } else {
            FieldKind::NonEmptyText
        })
    }
    #[inline]
    fn serialize_str(self, v: &str) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::from_str_value(v))
    }
    #[inline]
    fn serialize_bytes(self, v: &[u8]) -> Result<FieldKind, ClassifyError> {
        Ok(if v.is_empty() {
            FieldKind::Empty
        } else {
            FieldKind::Other
        })
    }
    #[inline]
    fn serialize_none(self) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Empty)
    }
    #[inline]
    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<FieldKind, ClassifyError> {
        value.serialize(self)
    }
    #[inline]
    fn serialize_unit(self) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Empty)
    }
    #[inline]
    fn serialize_unit_struct(self, _name: &'static str) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::Empty)
    }
    #[inline]
    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<FieldKind, ClassifyError> {
        Ok(FieldKind::from_str_value(variant))
    }
    #[inline]
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<FieldKind, ClassifyError> {
        value.serialize(self)
    }
    #[inline]
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        value: &T,
    ) -> Result<FieldKind, ClassifyError> {
        value.serialize(self)
    }
    #[inline]
    fn serialize_seq(self, _len: Option<usize>) -> Result<SeqClassifier, ClassifyError> {
        Ok(SeqClassifier { has_items: false })
    }
    #[inline]
    fn serialize_tuple(self, _len: usize) -> Result<SeqClassifier, ClassifyError> {
        Ok(SeqClassifier { has_items: false })
    }
    #[inline]
    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<SeqClassifier, ClassifyError> {
        Ok(SeqClassifier { has_items: false })
    }
    #[inline]
    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<SeqClassifier, ClassifyError> {
        Ok(SeqClassifier { has_items: true })
    }
    #[inline]
    fn serialize_map(self, _len: Option<usize>) -> Result<SeqClassifier, ClassifyError> {
        Ok(SeqClassifier { has_items: false })
    }
    #[inline]
    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<SeqClassifier, ClassifyError> {
        Ok(SeqClassifier { has_items: true })
    }
    #[inline]
    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<SeqClassifier, ClassifyError> {
        Ok(SeqClassifier { has_items: true })
    }
    #[inline]
    fn collect_str<T: ?Sized + std::fmt::Display>(
        self,
        value: &T,
    ) -> Result<FieldKind, ClassifyError> {
        struct WsScanner {
            has_non_ws: bool,
        }
        impl Write for WsScanner {
            #[inline]
            fn write_str(&mut self, s: &str) -> std::fmt::Result {
                if !self.has_non_ws && !s.trim().is_empty() {
                    self.has_non_ws = true;
                }
                Ok(())
            }
        }
        let mut scanner = WsScanner { has_non_ws: false };
        let _ = write!(scanner, "{value}");
        Ok(if scanner.has_non_ws {
            FieldKind::NonEmptyText
        } else {
            FieldKind::Empty
        })
    }
}

struct SeqClassifier {
    has_items: bool,
}

impl SeqClassifier {
    #[inline]
    fn finish(self) -> Result<FieldKind, ClassifyError> {
        Ok(if self.has_items {
            FieldKind::Other
        } else {
            FieldKind::Empty
        })
    }
}

impl SerializeSeq for SeqClassifier {
    type Ok = FieldKind;
    type Error = ClassifyError;
    #[inline]
    fn serialize_element<T: ?Sized + Serialize>(&mut self, _: &T) -> Result<(), ClassifyError> {
        self.has_items = true;
        Ok(())
    }
    #[inline]
    fn end(self) -> Result<FieldKind, ClassifyError> {
        self.finish()
    }
}

impl SerializeTuple for SeqClassifier {
    type Ok = FieldKind;
    type Error = ClassifyError;
    #[inline]
    fn serialize_element<T: ?Sized + Serialize>(&mut self, _: &T) -> Result<(), ClassifyError> {
        self.has_items = true;
        Ok(())
    }
    #[inline]
    fn end(self) -> Result<FieldKind, ClassifyError> {
        self.finish()
    }
}

impl SerializeTupleStruct for SeqClassifier {
    type Ok = FieldKind;
    type Error = ClassifyError;
    #[inline]
    fn serialize_field<T: ?Sized + Serialize>(&mut self, _: &T) -> Result<(), ClassifyError> {
        self.has_items = true;
        Ok(())
    }
    #[inline]
    fn end(self) -> Result<FieldKind, ClassifyError> {
        self.finish()
    }
}

impl SerializeTupleVariant for SeqClassifier {
    type Ok = FieldKind;
    type Error = ClassifyError;
    #[inline]
    fn serialize_field<T: ?Sized + Serialize>(&mut self, _: &T) -> Result<(), ClassifyError> {
        self.has_items = true;
        Ok(())
    }
    #[inline]
    fn end(self) -> Result<FieldKind, ClassifyError> {
        self.finish()
    }
}

impl SerializeMap for SeqClassifier {
    type Ok = FieldKind;
    type Error = ClassifyError;
    #[inline]
    fn serialize_key<T: ?Sized + Serialize>(&mut self, _: &T) -> Result<(), ClassifyError> {
        Ok(())
    }
    #[inline]
    fn serialize_value<T: ?Sized + Serialize>(&mut self, _: &T) -> Result<(), ClassifyError> {
        self.has_items = true;
        Ok(())
    }
    #[inline]
    fn serialize_entry<K: ?Sized + Serialize, V: ?Sized + Serialize>(
        &mut self,
        _: &K,
        _: &V,
    ) -> Result<(), ClassifyError> {
        self.has_items = true;
        Ok(())
    }
    #[inline]
    fn end(self) -> Result<FieldKind, ClassifyError> {
        self.finish()
    }
}

impl SerializeStruct for SeqClassifier {
    type Ok = FieldKind;
    type Error = ClassifyError;
    #[inline]
    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        _: &'static str,
        _: &T,
    ) -> Result<(), ClassifyError> {
        self.has_items = true;
        Ok(())
    }
    #[inline]
    fn end(self) -> Result<FieldKind, ClassifyError> {
        self.finish()
    }
}

impl SerializeStructVariant for SeqClassifier {
    type Ok = FieldKind;
    type Error = ClassifyError;
    #[inline]
    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        _: &'static str,
        _: &T,
    ) -> Result<(), ClassifyError> {
        self.has_items = true;
        Ok(())
    }
    #[inline]
    fn end(self) -> Result<FieldKind, ClassifyError> {
        self.finish()
    }
}

struct GuardSerializer<'a, S> {
    inner: S,
    column_names: &'a [&'static str],
    kinds: &'a [ColumnFormat],
}

impl<'a, S: Serializer> Serializer for GuardSerializer<'a, S> {
    type Ok = S::Ok;
    type Error = S::Error;

    type SerializeSeq = S::SerializeSeq;
    type SerializeTuple = S::SerializeTuple;
    type SerializeTupleStruct = S::SerializeTupleStruct;
    type SerializeTupleVariant = S::SerializeTupleVariant;
    type SerializeMap = S::SerializeMap;
    type SerializeStruct = GuardStruct<'a, S::SerializeStruct>;
    type SerializeStructVariant = S::SerializeStructVariant;

    fn serialize_bool(self, v: bool) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_bool(v)
    }
    fn serialize_i8(self, v: i8) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_i8(v)
    }
    fn serialize_i16(self, v: i16) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_i16(v)
    }
    fn serialize_i32(self, v: i32) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_i32(v)
    }
    fn serialize_i64(self, v: i64) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_i64(v)
    }
    fn serialize_i128(self, v: i128) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_i128(v)
    }
    fn serialize_u8(self, v: u8) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_u8(v)
    }
    fn serialize_u16(self, v: u16) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_u16(v)
    }
    fn serialize_u32(self, v: u32) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_u32(v)
    }
    fn serialize_u64(self, v: u64) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_u64(v)
    }
    fn serialize_u128(self, v: u128) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_u128(v)
    }
    fn serialize_f32(self, v: f32) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_f32(v)
    }
    fn serialize_f64(self, v: f64) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_f64(v)
    }
    fn serialize_char(self, v: char) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_char(v)
    }
    fn serialize_str(self, v: &str) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_str(v)
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_bytes(v)
    }
    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_none()
    }
    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_some(value)
    }
    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_unit()
    }
    fn serialize_unit_struct(self, name: &'static str) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_unit_struct(name)
    }
    fn serialize_unit_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner
            .serialize_unit_variant(name, variant_index, variant)
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_newtype_struct(name, value)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner
            .serialize_newtype_variant(name, variant_index, variant, value)
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        self.inner.serialize_seq(len)
    }
    fn serialize_tuple(self, len: usize) -> Result<Self::SerializeTuple, Self::Error> {
        self.inner.serialize_tuple(len)
    }
    fn serialize_tuple_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        self.inner.serialize_tuple_struct(name, len)
    }
    fn serialize_tuple_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        self.inner
            .serialize_tuple_variant(name, variant_index, variant, len)
    }
    fn serialize_map(self, len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        self.inner.serialize_map(len)
    }
    fn serialize_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        let inner = self.inner.serialize_struct(name, len)?;
        Ok(GuardStruct {
            inner,
            column_names: self.column_names,
            kinds: self.kinds,
            col: 0,
            guard: OverflowGuard::new(),
        })
    }
    fn serialize_struct_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        self.inner
            .serialize_struct_variant(name, variant_index, variant, len)
    }
    fn collect_str<T: ?Sized + std::fmt::Display>(
        self,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner.collect_str(value)
    }
    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

struct GuardStruct<'a, S> {
    inner: S,
    column_names: &'a [&'static str],
    kinds: &'a [ColumnFormat],
    col: usize,
    guard: OverflowGuard,
}

impl<S: SerializeStruct> GuardStruct<'_, S> {
    fn flush_skipped_until(&mut self, target_col: usize) -> Result<(), S::Error> {
        while self.col < target_col {
            let skipped = self.col;
            let esquerda_texto =
                skipped > 0 && self.kinds.get(skipped - 1) == Some(&ColumnFormat::Text);
            if self.guard.bloquear(esquerda_texto, FieldKind::Empty) {
                self.inner
                    .serialize_field(self.column_names[skipped], &" ")?;
            }
            self.col += 1;
        }
        Ok(())
    }
}

impl<S: SerializeStruct> SerializeStruct for GuardStruct<'_, S> {
    type Ok = S::Ok;
    type Error = S::Error;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        let col = if self.column_names.get(self.col) == Some(&key) {
            self.col
        } else if let Some(found) = self.column_names.iter().position(|&n| n == key) {
            found
        } else {
            return self.inner.serialize_field(key, value);
        };

        self.flush_skipped_until(col)?;

        let kind = value.serialize(FieldClassifier).unwrap_or(FieldKind::Other);
        let esquerda_texto = col > 0 && self.kinds.get(col - 1) == Some(&ColumnFormat::Text);

        if self.guard.bloquear(esquerda_texto, kind) {
            self.inner.serialize_field(key, &" ")?;
        } else {
            self.inner.serialize_field(key, value)?;
        }

        self.col = col + 1;
        Ok(())
    }

    fn end(mut self) -> Result<Self::Ok, Self::Error> {
        self.flush_skipped_until(self.column_names.len())?;
        self.inner.end()
    }
}

#[cfg(test)]
#[path = "../tests/overflow_guard_tests.rs"]
mod overflow_guard_tests;
