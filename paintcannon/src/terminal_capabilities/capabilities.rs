/// Resolved OSC 8 support with instructions for the connected client(s).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HyperlinkCapability {
    #[default]
    Unconfirmed,
    ConfirmedButUnhintable,
    Confirmed {
        open_hint: &'static str,
    },
}

/// Capabilities confirmed by an environment signal. False means unconfirmed.
/// Glyph capabilities can also be established by the glyph protocol; OSC 8
/// has no universal query.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Capabilities {
    pub(crate) osc8: HyperlinkCapability,
    /// Clipboard writes are expected to work with the terminal's default settings.
    pub(crate) osc52: bool,
    /// Mode 5522 paste events and OSC 5522 reads, independent of OSC 52 writes.
    pub(crate) kitty_clipboard_protocol: bool,
    pub(crate) notifications: NotificationProtocols,
    /// Local desktop commands must never target an SSH server's desktop.
    pub(crate) local: bool,
    pub(crate) supports_apc: bool,
    pub(crate) nerd_font: bool,
    pub(crate) symbols_for_legacy_computing: bool,
}

/// One-way OSC 99 features, ordered so the minimum is the common subset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Osc99 {
    #[default]
    Unconfirmed,
    TitleAndBody,
    WithControls,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NotificationProtocols {
    pub(crate) osc9: bool,
    pub(crate) osc777: bool,
    pub(crate) osc99: Osc99,
}

impl NotificationProtocols {
    pub(crate) const NONE: Self = Self {
        osc9: false,
        osc777: false,
        osc99: Osc99::Unconfirmed,
    };
    pub(crate) const SIMPLE: Self = Self {
        osc9: true,
        osc777: true,
        ..Self::NONE
    };
    pub(crate) const KITTY: Self = Self {
        osc99: Osc99::WithControls,
        ..Self::SIMPLE
    };
    pub(crate) const OTTY: Self = Self {
        osc99: Osc99::TitleAndBody,
        ..Self::SIMPLE
    };
    pub(crate) const ITERM: Self = Self {
        osc9: true,
        ..Self::NONE
    };
    pub(crate) const URXVT: Self = Self {
        osc777: true,
        ..Self::NONE
    };

    pub(crate) fn intersect(self, other: Self) -> Self {
        Self {
            osc9: self.osc9 && other.osc9,
            osc777: self.osc777 && other.osc777,
            osc99: self.osc99.min(other.osc99),
        }
    }
}
