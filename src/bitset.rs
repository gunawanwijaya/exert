//! Inline-fast `SmallBitSet`, VM `NodeFlags(u8)`, lowercase tag interning, and `-F` filter compilation.

use crate::model::{ExertError, TagMap, TagValue};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// Compact bitset with an inline `u64` fast path (`0..64`) spilling to a boxed word slice for `>= 64`.
#[derive(Debug, Clone)]
pub enum SmallBitSet {
    /// Zero-allocation single-word storage for bit indices `0..64`.
    Inline(u64),
    /// Heap-allocated multi-word storage when bit indices `>= 64` are set.
    Heap(Box<[u64]>),
}

impl Default for SmallBitSet {
    fn default() -> Self {
        Self::Inline(0)
    }
}

impl SmallBitSet {
    /// Creates an empty bitset.
    pub const fn new() -> Self {
        Self::Inline(0)
    }

    fn word_len(&self) -> usize {
        match self {
            Self::Inline(_) => 1,
            Self::Heap(words) => words.len(),
        }
    }

    fn word_at(&self, idx: usize) -> u64 {
        match self {
            Self::Inline(w) => {
                if idx == 0 {
                    *w
                } else {
                    0
                }
            }
            Self::Heap(words) => words.get(idx).copied().unwrap_or(0),
        }
    }

    /// Sets bit `bit` to `1`.
    pub fn set(&mut self, bit: usize) {
        let word_idx = bit / 64;
        let mask = 1_u64 << (bit % 64);
        match self {
            Self::Inline(w) if word_idx == 0 => {
                *w |= mask;
            }
            Self::Inline(w) => {
                let mut words = vec![0_u64; word_idx + 1];
                words[0] = *w;
                words[word_idx] = mask;
                *self = Self::Heap(words.into_boxed_slice());
            }
            Self::Heap(words) => {
                if word_idx >= words.len() {
                    let mut next = vec![0_u64; word_idx + 1];
                    next[..words.len()].copy_from_slice(words);
                    next[word_idx] |= mask;
                    *words = next.into_boxed_slice();
                } else {
                    words[word_idx] |= mask;
                }
            }
        }
    }

    /// Returns `true` if `bit` is set.
    pub fn contains(&self, bit: usize) -> bool {
        let word_idx = bit / 64;
        (self.word_at(word_idx) & (1_u64 << (bit % 64))) != 0
    }

    /// Returns `true` when no bits are set.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Inline(w) => *w == 0,
            Self::Heap(words) => words.iter().all(|w| *w == 0),
        }
    }

    /// Returns the number of set bits.
    pub fn count_ones(&self) -> usize {
        match self {
            Self::Inline(w) => w.count_ones() as usize,
            Self::Heap(words) => words.iter().map(|w| w.count_ones() as usize).sum(),
        }
    }

    /// Returns `true` if `self` and `other` share at least one set bit.
    pub fn intersects(&self, other: &Self) -> bool {
        let len = self.word_len().min(other.word_len());
        for i in 0..len {
            if (self.word_at(i) & other.word_at(i)) != 0 {
                return true;
            }
        }
        false
    }

    /// Returns `true` if every bit set in `other` is also set in `self`.
    pub fn is_superset(&self, other: &Self) -> bool {
        let len = self.word_len().max(other.word_len());
        for i in 0..len {
            let o = other.word_at(i);
            if (self.word_at(i) & o) != o {
                return false;
            }
        }
        true
    }

    /// Unions all set bits from `other` into `self`.
    pub fn union_with(&mut self, other: &Self) {
        match other {
            Self::Inline(0) => {}
            Self::Inline(w) => match self {
                Self::Inline(dst) => *dst |= *w,
                Self::Heap(dst) => {
                    if let Some(first) = dst.first_mut() {
                        *first |= *w;
                    }
                }
            },
            Self::Heap(src) => {
                let mut max_non_zero = 0;
                for (i, w) in src.iter().enumerate() {
                    if *w != 0 {
                        max_non_zero = i + 1;
                    }
                }
                if max_non_zero == 0 {
                    return;
                }
                if max_non_zero == 1 {
                    self.union_with(&Self::Inline(src[0]));
                    return;
                }
                let needed = self.word_len().max(max_non_zero);
                let mut next = vec![0_u64; needed];
                for (i, slot) in next.iter_mut().enumerate() {
                    *slot = self.word_at(i) | other.word_at(i);
                }
                *self = Self::Heap(next.into_boxed_slice());
            }
        }
    }
}

impl PartialEq for SmallBitSet {
    fn eq(&self, other: &Self) -> bool {
        let len = self.word_len().max(other.word_len());
        for i in 0..len {
            if self.word_at(i) != other.word_at(i) {
                return false;
            }
        }
        true
    }
}

impl Eq for SmallBitSet {}

/// Closed 1-byte VM execution flag bitmask stored on compiled canon nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NodeFlags(u8);

impl NodeFlags {
    /// Node is enabled and active for execution.
    pub const ENABLED: u8 = 1 << 0;
    /// When disabled, node auto-passes as waived rather than auto-rejecting.
    pub const WAIVE_ON_DISABLE: u8 = 1 << 1;
    /// Record explicitly overrode an earlier declaration with the same ID.
    pub const OVERRIDE: u8 = 1 << 2;
    /// Executable node is a `gate` (predicate) rather than a `tool` (effect/producer).
    pub const IS_GATE: u8 = 1 << 3;
    /// Executable node specifies a `stdin` binding.
    pub const HAS_STDIN: u8 = 1 << 4;
    /// Executable node specifies one or more `env` bindings.
    pub const HAS_ENV: u8 = 1 << 5;

    /// Constructs a flag mask from raw bits.
    pub const fn new(bits: u8) -> Self {
        Self(bits)
    }

    /// Returns the underlying `u8` bitmask.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Returns `true` if all bits in `mask` are set.
    pub const fn has(self, mask: u8) -> bool {
        (self.0 & mask) == mask
    }

    /// Returns a copy with `mask` bits set.
    pub const fn with(self, mask: u8) -> Self {
        Self(self.0 | mask)
    }

    /// Returns a copy with `mask` bits cleared.
    pub const fn without(self, mask: u8) -> Self {
        Self(self.0 & !mask)
    }

    /// Returns `true` if `ENABLED` is set.
    pub const fn is_enabled(self) -> bool {
        self.has(Self::ENABLED)
    }

    /// Returns `true` if `WAIVE_ON_DISABLE` is set.
    pub const fn waives_on_disable(self) -> bool {
        self.has(Self::WAIVE_ON_DISABLE)
    }

    /// Returns `true` if `IS_GATE` is set.
    pub const fn is_gate(self) -> bool {
        self.has(Self::IS_GATE)
    }
}

/// Structural cardinality of a tag key inferred from row value types across the canon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagAxisKind {
    /// Mutually exclusive scalar string (`"speed": "fast"`).
    Mutex,
    /// Composite overlapping set of strings (`"stack": ["rust", "web"]`).
    Set,
}

/// Discovered metadata for one tag key across a compiled canon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagAxisMeta {
    /// Mutex scalar vs. composite set cardinality.
    pub kind: TagAxisKind,
    /// Sorted unique values observed for this tag key.
    pub values: BTreeSet<String>,
    /// First `file:line` coordinate where this axis was declared.
    pub first_loc: String,
}

/// Returns `true` if `raw` matches the canonical lowercase tag slug `^[a-z][a-z0-9_-]*$`.
pub fn is_valid_tag_slug(raw: &str) -> bool {
    let mut bytes = raw.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn slug_error(record_id: &str, loc: &str, role: &str, raw: &str) -> ExertError {
    let lower = raw.to_ascii_lowercase();
    let hint = if !raw.is_empty() && lower != raw && is_valid_tag_slug(&lower) {
        format!(" (did you mean '{lower}'?)")
    } else {
        String::new()
    };
    ExertError::new(
        "E_TAG_INVALID",
        Some(record_id.to_string()),
        format!("invalid tag {role} '{raw}' at {loc}: must match ^[a-z][a-z0-9_-]*${hint}"),
    )
}

/// Interns `(tag_key, tag_value)` pairs into dense `SmallBitSet` bit indices and guards axis consistency.
#[derive(Debug, Clone, Default)]
pub struct TagInterner {
    axes: BTreeMap<String, TagAxisMeta>,
    pair_to_bit: BTreeMap<(String, String), usize>,
    key_bits: BTreeMap<String, SmallBitSet>,
    next_bit: usize,
}

impl TagInterner {
    /// Creates an empty tag interner.
    pub fn new() -> Self {
        Self::default()
    }

    fn intern_pair(&mut self, key: &str, val: &str) -> usize {
        let pair = (key.to_string(), val.to_string());
        if let Some(&bit) = self.pair_to_bit.get(&pair) {
            return bit;
        }
        let bit = self.next_bit;
        self.next_bit += 1;
        self.pair_to_bit.insert(pair, bit);
        self.key_bits.entry(key.to_string()).or_default().set(bit);
        bit
    }

    /// Validates and interns all entries in `tags`, enforcing lowercase slugs and per-key mutex/set consistency.
    pub fn register_tags(
        &mut self,
        tags: &TagMap,
        loc: &str,
        record_id: &str,
    ) -> Result<SmallBitSet, Vec<ExertError>> {
        let mut errors = Vec::new();
        let mut bits = SmallBitSet::new();

        for (key, val) in tags {
            if !is_valid_tag_slug(key) {
                errors.push(slug_error(record_id, loc, "key", key));
                continue;
            }
            let (kind, values): (TagAxisKind, Vec<&str>) = match val {
                TagValue::Scalar(s) => (TagAxisKind::Mutex, vec![s.as_str()]),
                TagValue::Set(arr) => {
                    if arr.is_empty() {
                        errors.push(ExertError::new(
                            "E_TAG_EMPTY",
                            Some(record_id.to_string()),
                            format!("tag set '{key}' at {loc} must contain at least one value"),
                        ));
                        continue;
                    }
                    let mut seen = BTreeSet::new();
                    let mut out = Vec::with_capacity(arr.len());
                    for item in arr {
                        if !seen.insert(item.as_str()) {
                            errors.push(ExertError::new(
                                "E_TAG_DUP",
                                Some(record_id.to_string()),
                                format!("duplicate value '{item}' in tag set '{key}' at {loc}"),
                            ));
                        } else {
                            out.push(item.as_str());
                        }
                    }
                    (TagAxisKind::Set, out)
                }
            };

            if let Some(existing) = self.axes.get(key)
                && existing.kind != kind
            {
                errors.push(ExertError::new(
                    "E_TAG_TYPE_CONFLICT",
                    Some(record_id.to_string()),
                    format!(
                        "tag '{key}' at {loc} uses {:?} but was declared as {:?} at {}",
                        kind, existing.kind, existing.first_loc
                    ),
                ));
                continue;
            }

            let mut valid_vals = Vec::with_capacity(values.len());
            for v in values {
                if !is_valid_tag_slug(v) {
                    errors.push(slug_error(record_id, loc, "value", v));
                } else {
                    valid_vals.push(v);
                }
            }
            if valid_vals.is_empty() {
                continue;
            }

            {
                let meta = self.axes.entry(key.clone()).or_insert_with(|| TagAxisMeta {
                    kind,
                    values: BTreeSet::new(),
                    first_loc: loc.to_string(),
                });
                for &v in &valid_vals {
                    meta.values.insert(v.to_string());
                }
            }
            for v in valid_vals {
                let bit = self.intern_pair(key, v);
                bits.set(bit);
            }
        }

        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(bits)
    }

    /// Looks up the bit index for `(key, val)` if present in the canon.
    pub fn bit_of(&self, key: &str, val: &str) -> Option<usize> {
        self.pair_to_bit
            .get(&(key.to_string(), val.to_string()))
            .copied()
    }

    /// Returns the bitmask of all values registered under `key`.
    pub fn bits_for_key(&self, key: &str) -> Option<&SmallBitSet> {
        self.key_bits.get(key)
    }

    /// Returns all discovered tag axes and their observed values.
    pub fn axes(&self) -> &BTreeMap<String, TagAxisMeta> {
        &self.axes
    }
}

/// Comparison operator for a `-F / --filter` predicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterOp {
    /// Record matches at least one listed value.
    Eq,
    /// Record matches none of the listed values.
    Ne,
}

/// Parsed filter expression (`speed=fast`, `stack=rust,web`, `speed!=slow`, `@kind=gate`, `@id=x04.*`, `@enabled=true`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterExpr {
    /// Tag key or reserved `@kind` / `@id` / `@enabled` selector.
    pub key: String,
    /// Inclusion (`=`) or exclusion (`!=`).
    pub op: FilterOp,
    /// Comma-separated candidate values (evaluated with OR semantics).
    pub values: Vec<String>,
}

impl FilterExpr {
    /// Parses a CLI/API filter expression string.
    pub fn parse(raw: &str) -> Result<Self, ExertError> {
        let trimmed = raw.trim();
        let (key_raw, op, val_raw) = if let Some((k, v)) = trimmed.split_once("!=") {
            (k.trim(), FilterOp::Ne, v.trim())
        } else if let Some((k, v)) = trimmed.split_once('=') {
            (k.trim(), FilterOp::Eq, v.trim())
        } else {
            return Err(ExertError::new(
                "E_BAD_FILTER",
                None,
                format!("filter '{raw}' must use 'key=val[,val2]' or 'key!=val' syntax"),
            ));
        };

        if key_raw.is_empty() {
            return Err(ExertError::new(
                "E_BAD_FILTER",
                None,
                format!("filter '{raw}' has an empty key"),
            ));
        }

        let is_meta_key = matches!(key_raw, "@kind" | "@id" | "@enabled");
        if !is_meta_key && !is_valid_tag_slug(key_raw) {
            return Err(ExertError::new(
                "E_BAD_FILTER",
                None,
                format!(
                    "filter key '{key_raw}' must be @kind, @id, @enabled, or a lowercase tag slug"
                ),
            ));
        }

        let values: Vec<String> = val_raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        if values.is_empty() {
            return Err(ExertError::new(
                "E_BAD_FILTER",
                None,
                format!("filter '{raw}' requires at least one value"),
            ));
        }

        if !is_meta_key {
            for v in &values {
                if !is_valid_tag_slug(v) {
                    return Err(ExertError::new(
                        "E_BAD_FILTER",
                        None,
                        format!("filter value '{v}' on tag '{key_raw}' must be a lowercase slug"),
                    ));
                }
            }
        }

        Ok(Self {
            key: key_raw.to_string(),
            op,
            values,
        })
    }

    /// Evaluates this filter against a record's `id`, `kind`, `enabled` bit, and interned `tag_bits`.
    pub fn matches(
        &self,
        id: &str,
        kind: &str,
        enabled: bool,
        tag_bits: &SmallBitSet,
        interner: &TagInterner,
    ) -> bool {
        let hit = match self.key.as_str() {
            "@kind" => self.values.iter().any(|v| v == kind),
            "@enabled" => self.values.iter().any(|v| match v.as_str() {
                "true" | "1" => enabled,
                "false" | "0" => !enabled,
                _ => false,
            }),
            "@id" => self.values.iter().any(|pat| glob_matches(pat, id)),
            tag_key => {
                let mut mask = SmallBitSet::new();
                for v in &self.values {
                    if let Some(bit) = interner.bit_of(tag_key, v) {
                        mask.set(bit);
                    }
                }
                !mask.is_empty() && tag_bits.intersects(&mask)
            }
        };
        match self.op {
            FilterOp::Eq => hit,
            FilterOp::Ne => !hit,
        }
    }
}

/// Simple wildcard matcher supporting `*`, `prefix*`, `*suffix`, or exact match.
pub fn glob_matches(pattern: &str, candidate: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        if let Some(mid) = prefix.strip_prefix('*') {
            return candidate.contains(mid);
        }
        return candidate.starts_with(prefix);
    }
    if let Some(suffix) = pattern.strip_prefix('*') {
        return candidate.ends_with(suffix);
    }
    pattern == candidate
}
