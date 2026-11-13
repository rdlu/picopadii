//! The logical buttons.
//!
//! Bits 0 to 13 are the same as in GP2040-CE (design §4.1), so hotkey
//! masks and captures stay comparable. Bits 14 to 16 are the Switch 2
//! Pro Controller's extra buttons (C, GL, GR; design §5.2). Only the
//! Switch 2 Pro identity sends them; every other identity ignores them.
//! The names are the neutral Linux gamepad names that go on the wire
//! (design §8.4).

/// The logical buttons, one bit each. The D-pad is separate ([`Dpad`]).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Buttons(pub u32);

impl Buttons {
    pub const NONE: Self = Self(0);
    /// B1: A on Xbox, Cross on PlayStation.
    pub const SOUTH: Self = Self(1 << 0);
    /// B2: B on Xbox, Circle on PlayStation.
    pub const EAST: Self = Self(1 << 1);
    /// B3: X on Xbox, Square on PlayStation.
    pub const WEST: Self = Self(1 << 2);
    /// B4: Y on Xbox, Triangle on PlayStation.
    pub const NORTH: Self = Self(1 << 3);
    /// L1.
    pub const TL: Self = Self(1 << 4);
    /// R1.
    pub const TR: Self = Self(1 << 5);
    /// L2.
    pub const TL2: Self = Self(1 << 6);
    /// R2.
    pub const TR2: Self = Self(1 << 7);
    /// S1: Back, Select, Minus.
    pub const SELECT: Self = Self(1 << 8);
    /// S2: Start, Plus.
    pub const START: Self = Self(1 << 9);
    /// L3.
    pub const THUMBL: Self = Self(1 << 10);
    /// R3.
    pub const THUMBR: Self = Self(1 << 11);
    /// A1: Guide, Home, PS.
    pub const MODE: Self = Self(1 << 12);
    /// A2: Capture.
    pub const MISC1: Self = Self(1 << 13);
    /// C: the chat button of the Switch 2 Pro Controller (Linux `BTN_C`).
    pub const C: Self = Self(1 << 14);
    /// GL: the left grip button of the Switch 2 Pro Controller (Linux
    /// `BTN_GRIPL`).
    pub const GRIPL: Self = Self(1 << 15);
    /// GR: the right grip button of the Switch 2 Pro Controller (Linux
    /// `BTN_GRIPR`).
    pub const GRIPR: Self = Self(1 << 16);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl core::ops::BitOr for Buttons {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl core::ops::BitOrAssign for Buttons {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// The D-pad directions, one bit each, before any cleaning.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Dpad(pub u8);

impl Dpad {
    pub const NONE: Self = Self(0);
    pub const UP: Self = Self(1 << 0);
    pub const DOWN: Self = Self(1 << 1);
    pub const LEFT: Self = Self(1 << 2);
    pub const RIGHT: Self = Self(1 << 3);
    /// The vertical axis: up and down.
    pub const VERTICAL: Self = Self(Self::UP.0 | Self::DOWN.0);
    /// The horizontal axis: left and right.
    pub const HORIZONTAL: Self = Self(Self::LEFT.0 | Self::RIGHT.0);
    /// The four directions.
    pub const ALL: Self = Self(0x0F);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 & Self::ALL.0 == 0
    }

    /// Both directions of an axis at once (up + down, or left + right).
    pub const fn has_opposing(self) -> bool {
        self.contains(Self::VERTICAL) || self.contains(Self::HORIZONTAL)
    }
}

impl core::ops::BitOr for Dpad {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl core::ops::BitOrAssign for Dpad {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl core::ops::BitAnd for Dpad {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl core::ops::Not for Dpad {
    type Output = Self;
    /// The other directions, within the four.
    fn not(self) -> Self {
        Self(!self.0 & Self::ALL.0)
    }
}
