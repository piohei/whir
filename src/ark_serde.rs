//! Workaround for `ark_ff` lacking Serde support.
//! See <https://github.com/arkworks-rs/algebra/pull/506>

use std::io::{Read, Write};
use ark_serialize::{CanonicalDeserialize, CanonicalSerialize, Compress, SerializationError, Valid, Validate};
use file_vec::{FileVec, FileVecUtil};
use serde::{de::Error as _, ser::Error as _, Deserialize as _, Deserializer, Serializer};

pub fn serialize<T, S>(obj: &T, serializer: S) -> Result<S::Ok, S::Error>
where
    T: CanonicalSerialize,
    S: Serializer,
{
    // Convert to bytes
    let mut buf = Vec::with_capacity(obj.compressed_size());
    obj.serialize_compressed(&mut buf)
        .map_err(|e| S::Error::custom(format!("Failed to serialize: {e}")))?;

    // Write bytes
    if serializer.is_human_readable() {
        // ark_serialize doesn't have human-readable serialization. And Serde
        // doesn't have good defaults for [u8]. So we manually implement hexadecimal
        // serialization.
        let hex = hex::encode(buf);
        serializer.serialize_str(&hex)
    } else {
        serializer.serialize_bytes(&buf)
    }
}

pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: CanonicalDeserialize,
    D: Deserializer<'de>,
{
    // Read bytes
    let bytes = if deserializer.is_human_readable() {
        let hex = String::deserialize(deserializer)?;
        hex::decode(hex).map_err(|e| D::Error::custom(format!("while deserializing bytes: {e}")))?
    } else {
        <Vec<u8>>::deserialize(deserializer)?
    };

    // Convert to object
    let mut reader = &*bytes;
    let obj = T::deserialize_compressed(&mut reader)
        .map_err(|e| D::Error::custom(format!("while deserializing: {e}")))?;
    if !reader.is_empty() {
        return Err(D::Error::custom("while deserializing: trailing bytes"));
    }

    Ok(obj)
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SerializableFileVec<T> {
    inner: FileVec<T>,
}

impl<T> SerializableFileVec<T> {
    pub fn new(inner: FileVec<T>) -> Self {
        Self { inner }
    }

    pub fn inner(self) -> FileVec<T> {
        self.inner
    }

    pub fn inner_ref(&self) -> &FileVec<T> {
        &self.inner
    }

    pub fn inner_mut_ref(&mut self) -> &mut FileVec<T> {
        &mut self.inner
    }
}

impl<T> Into<FileVec<T>> for SerializableFileVec<T> {
    fn into(self) -> FileVec<T> {
        self.inner
    }
}

impl<T: Valid> Valid for SerializableFileVec<T> {
    #[inline]
    fn check(&self) -> Result<(), SerializationError> {
        T::batch_check(self.inner.iter())
    }
}

impl<T: CanonicalDeserialize> CanonicalDeserialize for SerializableFileVec<T> {
    #[inline]
    fn deserialize_with_mode<R: Read>(
        mut reader: R,
        compress: Compress,
        validate: Validate,
    ) -> Result<Self, SerializationError> {
        let len = u64::deserialize_with_mode(&mut reader, compress, validate)?
            .try_into()
            .map_err(|_| SerializationError::NotEnoughSpace)?;
        let mut values = FileVecUtil::with_capacity(len);
        for _ in 0..len {
            values.push(T::deserialize_with_mode(
                &mut reader,
                compress,
                Validate::No,
            )?);
        }

        if let Validate::Yes = validate {
            T::batch_check(values.iter())?
        }
        Ok(SerializableFileVec {
            inner: values
        })
    }
}

impl<T: CanonicalSerialize> CanonicalSerialize for SerializableFileVec<T> {
    #[inline]
    fn serialize_with_mode<W: Write>(
        &self,
        mut writer: W,
        compress: Compress,
    ) -> Result<(), SerializationError> {
        self.inner.as_slice().serialize_with_mode(&mut writer, compress)
    }

    #[inline]
    fn serialized_size(&self, compress: Compress) -> usize {
        self.inner.as_slice().serialized_size(compress)
    }
}
