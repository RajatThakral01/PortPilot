//! Port value objects.

use serde::{Deserialize, Serialize};

use crate::DomainError;

/// Lowest port LPM will ever allocate or accept as a pin.
pub const MIN_PORT: u16 = 1024;

/// A validated TCP port in `1024..=65535`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u16")]
pub struct Port(u16);

impl Port {
    /// Validates and wraps a port number.
    pub fn new(value: u32) -> Result<Self, DomainError> {
        if (MIN_PORT as u32..=65535).contains(&value) {
            Ok(Self(value as u16))
        } else {
            Err(DomainError::InvalidPort(value))
        }
    }

    /// Raw port number.
    pub fn get(self) -> u16 {
        self.0
    }
}

impl TryFrom<u32> for Port {
    type Error = DomainError;
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Port> for u16 {
    fn from(p: Port) -> Self {
        p.0
    }
}

impl std::fmt::Display for Port {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// Inclusive port range LPM allocates from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortRange {
    /// First port (inclusive).
    pub start: u16,
    /// Last port (inclusive).
    pub end: u16,
}

impl PortRange {
    /// Validates `start < end` and `start >= 1024`.
    pub fn new(start: u32, end: u32) -> Result<Self, DomainError> {
        if start < MIN_PORT as u32 || end > 65535 || start >= end {
            return Err(DomainError::InvalidPortRange { start, end });
        }
        Ok(Self {
            start: start as u16,
            end: end as u16,
        })
    }

    /// True if `port` lies inside the range.
    pub fn contains(&self, port: u16) -> bool {
        (self.start..=self.end).contains(&port)
    }

    /// Iterates all ports of the range in ascending order.
    pub fn iter(&self) -> impl Iterator<Item = u16> {
        self.start..=self.end
    }
}

impl Default for PortRange {
    fn default() -> Self {
        Self {
            start: 3100,
            end: 3999,
        }
    }
}
