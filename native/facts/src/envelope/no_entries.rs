// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

/// A list that must be empty. No reader types its contents yet.
pub type NoEntries = [(); 0];

pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<NoEntries, D::Error> {
    struct Empty;
    impl<'de> serde::de::Visitor<'de> for Empty {
        type Value = NoEntries;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("an empty list")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<NoEntries, A::Error> {
            match seq.next_element::<serde::de::IgnoredAny>()? {
                None => Ok([]),
                Some(_) => Err(serde::de::Error::custom(
                    "the store does not read this part yet",
                )),
            }
        }
    }
    deserializer.deserialize_seq(Empty)
}
