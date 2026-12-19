use super::{
    capabilities::{Capabilities, HyperlinkCapability},
    environment_markers::MARKERS,
    ssh,
    terminals::{self, HyperlinkSupport},
    tmux,
};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ClientPlatform {
    #[default]
    Unknown,
    MacOs,
    Linux {
        compositor: Compositor,
        host: LinuxHost,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxHost {
    Native,
    Wsl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Compositor {
    Wayland,
    X11,
    Headless,
}

impl ClientPlatform {
    pub(crate) fn local() -> Self {
        static LOCAL: OnceLock<ClientPlatform> = OnceLock::new();
        *LOCAL.get_or_init(|| {
            if cfg!(target_os = "macos") {
                Self::MacOs
            } else if cfg!(target_os = "linux") {
                Self::linux(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
            } else {
                Self::Unknown
            }
        })
    }

    fn linux(has_env: impl Fn(&str) -> bool) -> Self {
        // XWayland can also set DISPLAY in a Wayland session.
        let compositor = if has_env("WAYLAND_DISPLAY") {
            Compositor::Wayland
        } else if has_env("DISPLAY") {
            Compositor::X11
        } else {
            Compositor::Headless
        };
        let host = if has_env("WSL_INTEROP") || has_env("WSL_DISTRO_NAME") {
            LinuxHost::Wsl
        } else {
            LinuxHost::Native
        };
        Self::Linux { compositor, host }
    }
}

pub(super) fn resolve_hyperlink_support(
    support: HyperlinkSupport,
    platform: ClientPlatform,
) -> HyperlinkCapability {
    let open_hint = match (support, platform) {
        (HyperlinkSupport::Unconfirmed, _) => return HyperlinkCapability::Unconfirmed,
        (HyperlinkSupport::Supported { open_hint }, _) => open_hint,
        (HyperlinkSupport::PlatformSpecific { macos, .. }, ClientPlatform::MacOs) => macos,
        (HyperlinkSupport::PlatformSpecific { linux, .. }, ClientPlatform::Linux { .. }) => linux,
        (HyperlinkSupport::PlatformSpecific { unknown, .. }, ClientPlatform::Unknown) => unknown,
    };
    HyperlinkCapability::Confirmed { open_hint }
}

pub(crate) struct Environment {
    values: HashMap<String, String>,
    clients: Option<Vec<Capabilities>>,
    platform: ClientPlatform,
}

fn terminal_version(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim_start_matches('v').split(['.', '-', '+', ' ']);
    Some([
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next().unwrap_or("0").parse().ok()?,
    ])
}

impl Environment {
    pub(crate) fn current() -> Self {
        let mut environment = Self {
            values: std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
                .collect(),
            clients: None,
            platform: ClientPlatform::local(),
        };
        if std::env::var_os("TMUX").is_some() {
            environment.clients = Some(tmux::client_capabilities(environment.get("TMUX_PANE")));
        }
        environment
    }

    pub(crate) fn from_pairs(pairs: &[(&str, &str)]) -> Self {
        Self {
            values: pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            clients: None,
            platform: ClientPlatform::Unknown,
        }
    }

    pub(crate) fn with_platform(mut self, platform: ClientPlatform) -> Self {
        self.platform = platform;
        self
    }

    pub(crate) fn client_platform(&self) -> ClientPlatform {
        // SSH exposes the server OS, not the terminal's OS. Locale spellings
        // cannot establish that identity, either. Apply this per live tmux client.
        if ssh::from_environment(|key| self.values.get(key).map(String::as_bytes)) {
            ClientPlatform::Unknown
        } else {
            self.platform
        }
    }

    #[cfg(test)]
    pub(crate) fn with_clients(mut self, clients: Vec<Capabilities>) -> Self {
        self.clients = Some(clients);
        self
    }

    pub(crate) fn in_tmux(&self) -> bool {
        self.clients.is_some()
    }

    pub(crate) fn can_probe_glyphs(&self) -> bool {
        // Even with one client, tmux sends passthrough replies to the active
        // pane, which may change before the glyph or DSR reply arrives.
        // https://github.com/tmux/tmux/issues/3068
        !self.in_tmux() && self.capabilities().supports_apc
    }

    fn get(&self, key: &str) -> &str {
        self.values.get(key).map(String::as_str).unwrap_or("")
    }

    pub(crate) fn nerd_font_override(&self) -> Option<bool> {
        self.values.get("NERD_FONT").map(|value| value != "0")
    }

    fn terminal_capabilities(&self) -> Option<terminals::TerminalCapabilities> {
        let program = self.get("TERM_PROGRAM");
        if program.eq_ignore_ascii_case("ghostty") && !self.get("HC_TERMINAL_ID").is_empty() {
            return Some(terminals::HERDR_DESKTOP);
        }
        terminals::from_term_program(program)
            .or_else(|| terminals::from_term(self.get("TERM")))
            .map(|terminal| terminal.capabilities)
    }

    pub(crate) fn capabilities(&self) -> Capabilities {
        if let Some(clients) = &self.clients {
            // Never use the pane's inherited terminal identifiers or markers:
            // they describe the terminal that started it, not today's clients.
            return Capabilities {
                notifications: clients
                    .iter()
                    .map(|client| client.notifications)
                    .reduce(|a, b| a.intersect(b))
                    .unwrap_or_default(),
                local: !clients.is_empty() && clients.iter().all(|client| client.local),
                osc52: !clients.is_empty() && clients.iter().all(|client| client.osc52),
                kitty_clipboard_protocol: !clients.is_empty()
                    && clients.iter().all(|client| client.kitty_clipboard_protocol),
                supports_apc: !clients.is_empty()
                    && clients.iter().all(|client| client.supports_apc),
                osc8: match clients.as_slice() {
                    [] => HyperlinkCapability::Unconfirmed,
                    [client] => client.osc8,
                    clients
                        if clients
                            .iter()
                            .any(|client| client.osc8 == HyperlinkCapability::Unconfirmed) =>
                    {
                        HyperlinkCapability::Unconfirmed
                    }
                    _ => HyperlinkCapability::ConfirmedButUnhintable,
                },
                nerd_font: !clients.is_empty() && clients.iter().all(|client| client.nerd_font),
                symbols_for_legacy_computing: !clients.is_empty()
                    && clients
                        .iter()
                        .all(|client| client.symbols_for_legacy_computing),
            };
        }
        // A recognized terminal is authoritative, even for unconfirmed capabilities.
        // SSH may only forward TERM, so check both identifiers before other signals.
        if let Some(terminal) = self.terminal_capabilities() {
            return Capabilities {
                notifications: terminal.notifications,
                osc52: terminal.osc52,
                kitty_clipboard_protocol: terminal.kitty_clipboard_protocol.is_some_and(
                    |minimum| {
                        terminal_version(self.get("TERM_PROGRAM_VERSION"))
                            .is_none_or(|version| version >= minimum)
                    },
                ),
                local: self.client_platform() != ClientPlatform::Unknown,
                osc8: resolve_hyperlink_support(terminal.osc8, self.client_platform()),
                supports_apc: terminal.supports_apc,
                nerd_font: terminal.nerd_font,
                symbols_for_legacy_computing: terminal.symbols_for_legacy_computing,
            };
        }

        let mut capabilities = MARKERS
            .iter()
            .find_map(|marker| (marker.detect)(self.get(marker.name)))
            .unwrap_or_default();
        capabilities.local = self.client_platform() != ClientPlatform::Unknown;
        capabilities
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: ClientPlatform = ClientPlatform::Linux {
        compositor: Compositor::Headless,
        host: LinuxHost::Native,
    };

    #[test]
    fn herdr_desktop_reports_ghostty_but_has_its_own_capabilities() {
        let identity = [
            ("TERM", "xterm-256color"),
            ("TERM_PROGRAM", "ghostty"),
            ("TERM_PROGRAM_VERSION", "1.3.2-dev"),
            ("HC_TERMINAL_ID", "t14"),
        ];
        for (platform, open_hint) in [
            (LINUX, "Ctrl-Click to open"),
            (ClientPlatform::MacOs, "Cmd-Click to open"),
            (
                ClientPlatform::Unknown,
                "Ctrl-Click to open (Cmd-Click on macOS)",
            ),
        ] {
            let env = Environment::from_pairs(&identity).with_platform(platform);
            assert_eq!(
                env.capabilities(),
                Capabilities {
                    osc8: HyperlinkCapability::Confirmed { open_hint },
                    osc52: true,
                    kitty_clipboard_protocol: false,
                    notifications: super::super::NotificationProtocols::NONE,
                    local: platform != ClientPlatform::Unknown,
                    supports_apc: true,
                    nerd_font: true,
                    symbols_for_legacy_computing: false,
                }
            );
        }

        let ghostty = Environment::from_pairs(&identity[..3]).capabilities();
        assert!(ghostty.notifications.osc777);
        assert!(ghostty.symbols_for_legacy_computing);
        let tui = Environment::from_pairs(&[("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "1")]);
        assert_eq!(tui.capabilities(), Capabilities::default());
    }

    #[test]
    fn linux_detects_wsl_independently_of_the_compositor() {
        for (env, compositor, host) in [
            (
                &["WAYLAND_DISPLAY", "DISPLAY"][..],
                Compositor::Wayland,
                LinuxHost::Native,
            ),
            (&["WAYLAND_DISPLAY"], Compositor::Wayland, LinuxHost::Native),
            (&["DISPLAY"], Compositor::X11, LinuxHost::Native),
            (&[], Compositor::Headless, LinuxHost::Native),
            (&["WSL_INTEROP"], Compositor::Headless, LinuxHost::Wsl),
            (
                &["WSL_DISTRO_NAME", "DISPLAY"],
                Compositor::X11,
                LinuxHost::Wsl,
            ),
            (
                &["WSL_INTEROP", "DISPLAY", "WAYLAND_DISPLAY"],
                Compositor::Wayland,
                LinuxHost::Wsl,
            ),
        ] {
            assert_eq!(
                ClientPlatform::linux(|name| env.contains(&name)),
                ClientPlatform::Linux { compositor, host }
            );
        }
    }

    #[test]
    fn osc52_support_is_independent_of_client_location() {
        for (program, supported) in [
            ("ghostty", true),
            ("terminology", true),
            ("hyper", false),
            ("urxvt", false),
            ("gnome-terminal", false),
            ("Apple_Terminal", false),
            ("unknown", false),
        ] {
            for remote in [false, true] {
                let capabilities = Environment::from_pairs(&[
                    ("TERM_PROGRAM", program),
                    ("SSH_CONNECTION", if remote { "remote" } else { "" }),
                ])
                .with_platform(LINUX)
                .capabilities();
                assert_eq!(capabilities.osc52, supported, "{program}");
                assert_eq!(capabilities.local, !remote, "{program}");
            }
        }
    }

    #[test]
    fn tmux_checks_locality_and_osc52_independently_across_all_clients() {
        let ghostty = Capabilities {
            local: true,
            osc52: true,
            ..Capabilities::default()
        };
        let vte = Capabilities {
            local: true,
            ..Capabilities::default()
        };
        let remote = Capabilities::default();
        for (clients, support, local) in [
            (vec![ghostty], true, true),
            (vec![ghostty, vte], false, true),
            (vec![vte, remote], false, false),
            (vec![], false, false),
        ] {
            let capabilities = Environment::from_pairs(&[("TERM_PROGRAM", "ghostty")])
                .with_clients(clients)
                .capabilities();
            assert_eq!(capabilities.osc52, support);
            assert_eq!(capabilities.local, local);
        }
    }

    #[test]
    fn rex_uses_the_client_clipboard_with_either_terminal_identifier() {
        for identifier in [("TERM", "xterm-rex"), ("TERM_PROGRAM", "rex")] {
            let capabilities = Environment::from_pairs(&[identifier])
                .with_platform(LINUX)
                .capabilities();
            assert!(capabilities.osc52);
            assert!(capabilities.local);
            assert!(capabilities.notifications.osc9);
            assert!(capabilities.notifications.osc777);
            assert!(capabilities.supports_apc);
            assert!(capabilities.nerd_font);
            assert!(capabilities.symbols_for_legacy_computing);
            assert!(matches!(
                capabilities.osc8,
                HyperlinkCapability::Confirmed { .. }
            ));
        }
    }

    #[test]
    fn otty_is_identified_by_term_program_not_generic_term() {
        for program in ["otty", "Otty"] {
            let capabilities = Environment::from_pairs(&[
                ("TERM", "xterm-256color"),
                ("TERM_PROGRAM", program),
                ("SSH_CONNECTION", "remote client"),
            ])
            .with_platform(LINUX)
            .capabilities();
            assert!(capabilities.notifications.osc777);
            assert!(capabilities.notifications.osc9);
            assert!(capabilities.nerd_font);
            assert!(capabilities.supports_apc);
            assert!(!capabilities.symbols_for_legacy_computing);
            assert!(!capabilities.local);
            assert_eq!(
                capabilities.osc8,
                HyperlinkCapability::Confirmed {
                    open_hint: "Cmd-Click to open",
                }
            );
        }
        assert_eq!(
            Environment::from_pairs(&[("TERM", "xterm-256color")]).capabilities(),
            Capabilities::default(),
        );
    }

    #[test]
    fn notification_protocols_follow_outer_terminal_and_common_client_support() {
        let ghostty = Environment::from_pairs(&[("TERM_PROGRAM", "ghostty")]).capabilities();
        let kitty = Environment::from_pairs(&[("TERM", "xterm-kitty")]).capabilities();
        let iterm = Environment::from_pairs(&[("TERM_PROGRAM", "iTerm.app")]).capabilities();
        assert!(ghostty.notifications.osc777);
        assert!(kitty.notifications.osc9);
        assert!(iterm.notifications.osc9);
        let mixed = Environment::from_pairs(&[]).with_clients(vec![ghostty, kitty]);
        assert_eq!(
            mixed.capabilities().notifications,
            super::super::NotificationProtocols::SIMPLE
        );
        let mixed = Environment::from_pairs(&[]).with_clients(vec![ghostty, iterm]);
        assert_eq!(
            mixed.capabilities().notifications,
            super::super::NotificationProtocols::ITERM
        );
        let konsole = Environment::from_pairs(&[("TERM_PROGRAM", "konsole")]).capabilities();
        let mixed = Environment::from_pairs(&[]).with_clients(vec![ghostty, konsole]);
        assert_eq!(
            mixed.capabilities().notifications,
            super::super::NotificationProtocols::URXVT
        );
        let mixed = Environment::from_pairs(&[]).with_clients(vec![iterm, konsole]);
        assert_eq!(mixed.capabilities().notifications, Default::default());
        let unknown = Environment::from_pairs(&[]).with_clients(vec![ghostty, Default::default()]);
        assert_eq!(unknown.capabilities().notifications, Default::default());
        let detached = Environment::from_pairs(&[("TERM_PROGRAM", "ghostty")]).with_clients(vec![]);
        assert_eq!(detached.capabilities().notifications, Default::default());
        assert!(!detached.capabilities().local);
    }

    #[test]
    fn multiple_clients_keep_common_delivery_protocols_in_either_order() {
        let otty = Environment::from_pairs(&[("TERM_PROGRAM", "otty")]).capabilities();
        let kitty = Environment::from_pairs(&[("TERM", "xterm-kitty")]).capabilities();
        for clients in [vec![otty, kitty], vec![kitty, otty]] {
            let mixed = Environment::from_pairs(&[]).with_clients(clients);
            assert_eq!(
                mixed.capabilities().notifications,
                super::super::NotificationProtocols::OTTY
            );
        }
    }

    #[test]
    fn local_notification_fallback_requires_every_client_to_be_known_local() {
        let local = Environment::from_pairs(&[])
            .with_platform(LINUX)
            .capabilities();
        let remote = Environment::from_pairs(&[("SSH_CONNECTION", "connection")])
            .with_platform(LINUX)
            .capabilities();
        assert!(local.local);
        assert!(!remote.local);
        assert!(
            !Environment::from_pairs(&[])
                .with_clients(vec![local, remote])
                .capabilities()
                .local
        );
        assert!(
            Environment::from_pairs(&[])
                .with_clients(vec![local, local])
                .capabilities()
                .local
        );
    }

    #[test]
    fn fallback_markers_identify_apc_support_without_overriding_known_terminals() {
        for marker in [
            ("KITTY_WINDOW_ID", "1"),
            ("WT_SESSION", "session"),
            ("VTE_VERSION", "7600"),
            ("KONSOLE_DBUS_SESSION", "/Sessions/1"),
            ("GNOME_TERMINAL_SCREEN", "/screen/1"),
            ("TERMINATOR_UUID", "session"),
            ("COLORTERM", "xfce4-terminal"),
        ] {
            let local = Environment::from_pairs(&[("TERM", "xterm-256color"), marker]);
            assert!(local.can_probe_glyphs(), "{marker:?}");
            let pane = Environment::from_pairs(&[("TERM_PROGRAM", "Apple_Terminal")])
                .with_clients(vec![local.capabilities()]);
            assert!(pane.capabilities().supports_apc);
            assert!(!pane.can_probe_glyphs());
            assert!(
                !Environment::from_pairs(&[("TERM_PROGRAM", "Apple_Terminal"), marker])
                    .can_probe_glyphs()
            );
        }
    }

    #[test]
    fn foot_and_vte_terminals_have_opening_hints() {
        for (program, expected) in [
            ("foot", "Ctrl-Shift-O, then type the link label to open"),
            ("gnome-terminal", "Ctrl-Click to open"),
            ("xfce4-terminal", "Ctrl-Click to open"),
            ("terminator", "Ctrl-Click to open"),
            ("gnome-console", "Ctrl-Click to open"),
            ("tilix", "Ctrl-Click to open"),
            ("ptyxis", "Ctrl-Click to open"),
            ("guake", "Ctrl-Click to open"),
            ("mate-terminal", "Ctrl-Click to open"),
            ("roxterm", "Ctrl-Click to open"),
        ] {
            let local = Environment::from_pairs(&[("TERM_PROGRAM", program)]).capabilities();
            let expected = HyperlinkCapability::Confirmed {
                open_hint: expected,
            };
            assert_eq!(local.osc8, expected, "{program}");
            assert_eq!(
                Environment::from_pairs(&[])
                    .with_clients(vec![local])
                    .capabilities()
                    .osc8,
                expected,
                "tmux: {program}"
            );
        }
        assert_eq!(
            Environment::from_pairs(&[("VTE_VERSION", "7600")])
                .capabilities()
                .osc8,
            HyperlinkCapability::Confirmed {
                open_hint: "Ctrl-Click to open"
            }
        );
    }

    #[test]
    fn platform_specific_definition_resolves_to_a_concrete_capability() {
        let definition = HyperlinkSupport::PlatformSpecific {
            macos: "Cmd-Shift-Click to open",
            linux: "Ctrl-Shift-Click to open",
            unknown: "Consult this terminal's link bindings",
        };
        for (platform, expected) in [
            (ClientPlatform::MacOs, "Cmd-Shift-Click to open"),
            (LINUX, "Ctrl-Shift-Click to open"),
            (
                ClientPlatform::Unknown,
                "Consult this terminal's link bindings",
            ),
        ] {
            assert_eq!(
                resolve_hyperlink_support(definition, platform),
                HyperlinkCapability::Confirmed {
                    open_hint: expected
                }
            );
        }
    }

    #[test]
    fn tmux_does_not_resolve_confirmed_client_hints_again_using_the_pane_platform() {
        let client = Environment::from_pairs(&[("TERM_PROGRAM", "ghostty")])
            .with_platform(ClientPlatform::MacOs)
            .capabilities();
        let pane = Environment::from_pairs(&[("SSH_TTY", "/dev/pts/1")])
            .with_platform(LINUX)
            .with_clients(vec![client]);
        assert_eq!(pane.capabilities(), client);
        assert_eq!(
            pane.capabilities().osc8,
            HyperlinkCapability::Confirmed {
                open_hint: "Cmd-Shift-Click to open"
            }
        );
    }

    #[test]
    fn direct_terminal_hints_use_local_platform_and_terminal_defaults() {
        for (program, macos, linux, unknown) in [
            (
                "ghostty",
                "Cmd-Shift-Click to open",
                "Ctrl-Shift-Click to open",
                "Ctrl-Shift-Click to open (Cmd-Shift-Click on macOS)",
            ),
            (
                "rio",
                "Cmd-Click to open",
                "Alt-Click to open",
                "Alt-Click to open (Cmd-Click on macOS)",
            ),
            (
                "WezTerm",
                "Shift-Click to open",
                "Shift-Click to open",
                "Shift-Click to open",
            ),
            (
                "kitty",
                "Ctrl-Shift-Click to open",
                "Ctrl-Shift-Click to open",
                "Ctrl-Shift-Click to open",
            ),
            (
                "alacritty",
                "Shift-Click to open",
                "Shift-Click to open",
                "Shift-Click to open",
            ),
        ] {
            for (platform, expected) in [
                (ClientPlatform::MacOs, macos),
                (LINUX, linux),
                (ClientPlatform::Unknown, unknown),
            ] {
                let env =
                    Environment::from_pairs(&[("TERM_PROGRAM", program)]).with_platform(platform);
                assert_eq!(
                    env.capabilities().osc8,
                    HyperlinkCapability::Confirmed {
                        open_hint: expected
                    },
                    "{program}, {platform:?}"
                );
            }
        }
        for (program, platform, expected) in [
            ("iterm.app", ClientPlatform::MacOs, "Cmd-Click to open"),
            (
                "windows_terminal",
                ClientPlatform::Unknown,
                "Ctrl-Click to open",
            ),
        ] {
            let env = Environment::from_pairs(&[("TERM_PROGRAM", program)]).with_platform(platform);
            assert_eq!(
                env.capabilities().osc8,
                HyperlinkCapability::Confirmed {
                    open_hint: expected
                }
            );
        }
    }

    #[test]
    fn ssh_preserves_terminal_specific_hints_with_unknown_client_os() {
        for key in ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"] {
            for platform in [ClientPlatform::MacOs, LINUX, ClientPlatform::Unknown] {
                for (program, expected) in [
                    (
                        "ghostty",
                        "Ctrl-Shift-Click to open (Cmd-Shift-Click on macOS)",
                    ),
                    ("kitty", "Ctrl-Shift-Click to open"),
                    ("rio", "Alt-Click to open (Cmd-Click on macOS)"),
                    ("WezTerm", "Shift-Click to open"),
                    ("iterm.app", "Cmd-Click to open"),
                ] {
                    let env = Environment::from_pairs(&[
                        ("TERM_PROGRAM", program),
                        (key, "remote"),
                        ("LC_CTYPE", "UTF-8"),
                    ])
                    .with_platform(platform);
                    assert_eq!(
                        env.capabilities().osc8,
                        HyperlinkCapability::Confirmed {
                            open_hint: expected
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn multiple_tmux_clients_keep_links_but_never_show_a_hint() {
        let local = Environment::from_pairs(&[("TERM_PROGRAM", "ghostty")])
            .with_platform(LINUX)
            .capabilities();
        let mac = Environment::from_pairs(&[("TERM_PROGRAM", "ghostty")])
            .with_platform(ClientPlatform::MacOs)
            .capabilities();
        let wezterm = Environment::from_pairs(&[("TERM_PROGRAM", "WezTerm")])
            .with_platform(LINUX)
            .capabilities();
        let remote =
            Environment::from_pairs(&[("TERM_PROGRAM", "ghostty"), ("SSH_CONNECTION", "remote")])
                .with_platform(LINUX)
                .capabilities();
        for clients in [
            vec![local, local],
            vec![local, mac],
            vec![local, wezterm],
            vec![local, remote],
            vec![remote, local],
            vec![remote, remote],
        ] {
            let env = Environment::from_pairs(&[]).with_clients(clients);
            assert_eq!(
                env.capabilities().osc8,
                HyperlinkCapability::ConfirmedButUnhintable
            );
        }
    }

    #[test]
    fn osc8_support_uses_known_terminals_then_markers_not_nerd_font_overrides() {
        for (program, supported) in [
            ("ghostty", true),
            ("rio", true),
            ("WezTerm", true),
            ("alacritty", true),
            ("kitty", true),
            ("foot", true),
            ("iTerm.app", true),
            ("vscode", true),
            ("gnome-terminal", true),
            ("Hyper", true),
            ("Apple_Terminal", false),
            ("konsole", false),
            ("unrecognized", false),
        ] {
            for override_value in ["0", "1"] {
                let env = Environment::from_pairs(&[
                    ("TERM_PROGRAM", program),
                    ("NERD_FONT", override_value),
                ]);
                assert_eq!(
                    env.capabilities().osc8 != HyperlinkCapability::Unconfirmed,
                    supported,
                    "{program}"
                );
            }
        }
        assert_eq!(
            Environment::from_pairs(&[("VTE_VERSION", "4900")])
                .capabilities()
                .osc8,
            HyperlinkCapability::Unconfirmed
        );
        assert_eq!(
            Environment::from_pairs(&[("VTE_VERSION", "5004")])
                .capabilities()
                .osc8,
            HyperlinkCapability::Confirmed {
                open_hint: "Ctrl-Click to open"
            }
        );
        assert!(matches!(
            Environment::from_pairs(&[("WT_SESSION", "session")])
                .capabilities()
                .osc8,
            HyperlinkCapability::Confirmed { .. }
        ));
    }

    #[test]
    fn ssh_uses_term_without_a_recognized_term_program() {
        for (term, supports_apc, nerd_font, symbols_for_legacy_computing) in [
            ("xterm-ghostty", true, true, true),
            ("xterm-kitty", true, false, true),
            ("wezterm", true, true, false),
            ("rio", true, true, false),
            ("alacritty", true, false, false),
            ("alacritty-direct", true, false, false),
            ("foot", true, false, true),
            ("foot-extra", true, false, true),
            ("foot-direct", true, false, true),
            ("rxvt-unicode-256color", false, false, false),
        ] {
            for program in [None, Some(""), Some("tmux"), Some("unrecognized")] {
                let mut pairs = vec![("TERM", term), ("SSH_TTY", "/dev/pts/1")];
                if let Some(program) = program {
                    pairs.push(("TERM_PROGRAM", program));
                }
                assert_eq!(
                    Environment::from_pairs(&pairs)
                        .with_platform(LINUX)
                        .capabilities(),
                    Capabilities {
                        osc52: term != "rxvt-unicode-256color",
                        kitty_clipboard_protocol: matches!(term, "xterm-ghostty" | "xterm-kitty"),
                        notifications: match term {
                            "xterm-ghostty" | "wezterm" | "rio" =>
                                super::super::NotificationProtocols::SIMPLE,
                            "xterm-kitty" | "foot" | "foot-extra" | "foot-direct" =>
                                super::super::NotificationProtocols::KITTY,
                            _ => Default::default(),
                        },
                        local: false,
                        supports_apc,
                        nerd_font,
                        symbols_for_legacy_computing,
                        osc8: match term {
                            "rxvt-unicode-256color" => HyperlinkCapability::Unconfirmed,
                            "rio" => HyperlinkCapability::Confirmed {
                                open_hint: "Alt-Click to open (Cmd-Click on macOS)"
                            },
                            "foot" | "foot-extra" | "foot-direct" =>
                                HyperlinkCapability::Confirmed {
                                    open_hint: "Ctrl-Shift-O, then type the link label to open"
                                },
                            "xterm-ghostty" => HyperlinkCapability::Confirmed {
                                open_hint: "Ctrl-Shift-Click to open (Cmd-Shift-Click on macOS)"
                            },
                            "xterm-kitty" => HyperlinkCapability::Confirmed {
                                open_hint: "Ctrl-Shift-Click to open"
                            },
                            _ => HyperlinkCapability::Confirmed {
                                open_hint: "Shift-Click to open"
                            },
                        },
                    },
                    "{term}, {program:?}"
                );
            }
        }
    }

    #[test]
    fn ssh_generic_term_does_not_claim_capabilities() {
        for term in [
            "xterm",
            "xterm-256color",
            "screen",
            "screen-256color",
            "tmux-256color",
            "dumb",
        ] {
            let env = Environment::from_pairs(&[("TERM", term), ("SSH_TTY", "/dev/pts/1")]);
            assert_eq!(env.capabilities(), Capabilities::default(), "{term}");
        }
    }

    #[test]
    fn term_program_provides_capabilities_when_term_is_generic() {
        for term in ["xterm-256color", "screen-256color", "tmux-256color"] {
            let env = Environment::from_pairs(&[("TERM", term), ("TERM_PROGRAM", "ghostty")]);
            assert_eq!(
                env.capabilities(),
                Capabilities {
                    osc52: true,
                    kitty_clipboard_protocol: true,
                    notifications: super::super::NotificationProtocols::SIMPLE,
                    local: false,
                    supports_apc: true,
                    nerd_font: true,
                    symbols_for_legacy_computing: true,
                    osc8: HyperlinkCapability::Confirmed {
                        open_hint: "Ctrl-Shift-Click to open (Cmd-Shift-Click on macOS)"
                    },
                }
            );
        }
    }

    #[test]
    fn windows_terminal_and_wt_session_confirm_legacy_mosaic_corners() {
        for identity in [
            ("TERM_PROGRAM", "windows_terminal"),
            ("TERM_PROGRAM", "windowsterminal"),
            ("WT_SESSION", "session-id"),
        ] {
            let capabilities =
                Environment::from_pairs(&[("TERM", "xterm-256color"), identity]).capabilities();
            assert!(capabilities.symbols_for_legacy_computing, "{identity:?}");
            assert!(!capabilities.nerd_font);
            assert_eq!(
                capabilities.osc8,
                HyperlinkCapability::Confirmed {
                    open_hint: "Ctrl-Click to open"
                }
            );
        }
        // An unrelated inherited marker must not override a recognized terminal.
        let apple = Environment::from_pairs(&[
            ("TERM_PROGRAM", "Apple_Terminal"),
            ("WT_SESSION", "inherited-session"),
        ]);
        assert_eq!(apple.capabilities(), Capabilities::default());
    }

    #[test]
    fn markers_provide_legacy_capabilities_for_unidentified_terminals() {
        for marker in [
            ("KITTY_WINDOW_ID", "1"),
            ("KONSOLE_DBUS_SESSION", "/Sessions/1"),
            ("VTE_VERSION", "7600"),
            ("GNOME_TERMINAL_SCREEN", "/org/gnome/Terminal/screen/1"),
            ("TERMINATOR_UUID", "session"),
            ("COLORTERM", "xfce4-terminal"),
        ] {
            for term in ["xterm-256color", "tmux-256color"] {
                let env = Environment::from_pairs(&[("TERM", term), marker]);
                assert_eq!(
                    env.capabilities(),
                    Capabilities {
                        osc52: marker.0 == "KITTY_WINDOW_ID",
                        kitty_clipboard_protocol: marker.0 == "KITTY_WINDOW_ID",
                        notifications: match marker.0 {
                            "KITTY_WINDOW_ID" => super::super::NotificationProtocols::KITTY,
                            "KONSOLE_DBUS_SESSION" => super::super::NotificationProtocols::URXVT,
                            _ => Default::default(),
                        },
                        local: false,
                        supports_apc: true,
                        nerd_font: false,
                        symbols_for_legacy_computing: true,
                        osc8: match marker.0 {
                            "KITTY_WINDOW_ID" => HyperlinkCapability::Confirmed {
                                open_hint: "Ctrl-Shift-Click to open"
                            },
                            "VTE_VERSION" => HyperlinkCapability::Confirmed {
                                open_hint: "Ctrl-Click to open"
                            },
                            _ => HyperlinkCapability::Unconfirmed,
                        },
                    },
                    "{term}, {marker:?}"
                );
            }
        }
    }

    #[test]
    fn empty_or_unrelated_markers_do_not_claim_capabilities() {
        for marker in [
            ("KITTY_WINDOW_ID", ""),
            ("KONSOLE_DBUS_SESSION", ""),
            ("VTE_VERSION", ""),
            ("GNOME_TERMINAL_SCREEN", ""),
            ("TERMINATOR_UUID", ""),
            ("COLORTERM", "truecolor"),
            ("XTERM_VERSION", "XTerm(390)"),
        ] {
            let env = Environment::from_pairs(&[("TERM", "xterm-256color"), marker]);
            assert_eq!(env.capabilities(), Capabilities::default(), "{marker:?}");
        }
    }

    #[test]
    fn tmux_uses_outer_term_when_term_program_is_missing() {
        for (term, nerd_font, symbols_for_legacy_computing) in [
            ("xterm-ghostty", true, true),
            ("xterm-kitty", false, true),
            ("wezterm", true, false),
            ("rio", true, false),
            ("alacritty-direct", false, false),
            ("foot-direct", false, true),
        ] {
            let env = Environment::from_pairs(&[
                ("TMUX", "/tmp/tmux-test/default,123,0"),
                ("TERM_PROGRAM", "tmux"),
                ("TERM", "tmux-256color"),
            ])
            .with_clients(vec![
                Environment::from_pairs(&[("TERM", term)]).capabilities()
            ]);
            assert_eq!(
                env.capabilities(),
                Capabilities {
                    osc52: true,
                    kitty_clipboard_protocol: matches!(term, "xterm-ghostty" | "xterm-kitty"),
                    notifications: match term {
                        "xterm-ghostty" | "wezterm" | "rio" =>
                            super::super::NotificationProtocols::SIMPLE,
                        "xterm-kitty" | "foot-direct" => super::super::NotificationProtocols::KITTY,
                        _ => Default::default(),
                    },
                    local: false,
                    supports_apc: true,
                    nerd_font,
                    symbols_for_legacy_computing,
                    osc8: match term {
                        "rio" => HyperlinkCapability::Confirmed {
                            open_hint: "Alt-Click to open (Cmd-Click on macOS)"
                        },
                        "foot-direct" => HyperlinkCapability::Confirmed {
                            open_hint: "Ctrl-Shift-O, then type the link label to open"
                        },
                        "xterm-ghostty" => HyperlinkCapability::Confirmed {
                            open_hint: "Ctrl-Shift-Click to open (Cmd-Shift-Click on macOS)"
                        },
                        "xterm-kitty" => HyperlinkCapability::Confirmed {
                            open_hint: "Ctrl-Shift-Click to open"
                        },
                        _ => HyperlinkCapability::Confirmed {
                            open_hint: "Shift-Click to open"
                        },
                    },
                },
                "{term}"
            );
        }
    }

    #[test]
    fn tmux_checks_program_and_term_like_local_detection() {
        for (program, term, supports_apc, nerd_font, symbols_for_legacy_computing) in [
            ("WezTerm", "xterm-256color", true, true, false),
            ("ghostty", "xterm-ghostty", true, true, true),
            ("unrecognized", "xterm-ghostty", true, true, true),
            ("Apple_Terminal", "xterm-256color", false, false, false),
            ("Apple_Terminal", "xterm-ghostty", false, false, false),
            ("tmux", "screen-256color", false, false, false),
        ] {
            let env =
                Environment::from_pairs(&[("TERM_PROGRAM", "tmux"), ("TERM", "tmux-256color")])
                    .with_clients(vec![Environment::from_pairs(&[
                        ("TERM_PROGRAM", program),
                        ("TERM", term),
                    ])
                    .capabilities()]);
            assert_eq!(
                env.capabilities(),
                Capabilities {
                    osc52: matches!(program, "WezTerm" | "ghostty" | "unrecognized"),
                    kitty_clipboard_protocol: matches!(program, "ghostty" | "unrecognized"),
                    notifications: if matches!(program, "WezTerm" | "ghostty" | "unrecognized") {
                        super::super::NotificationProtocols::SIMPLE
                    } else {
                        Default::default()
                    },
                    local: false,
                    supports_apc,
                    nerd_font,
                    symbols_for_legacy_computing,
                    osc8: match program {
                        "WezTerm" => HyperlinkCapability::Confirmed {
                            open_hint: "Shift-Click to open"
                        },
                        "ghostty" | "unrecognized" => HyperlinkCapability::Confirmed {
                            open_hint: "Ctrl-Shift-Click to open (Cmd-Shift-Click on macOS)"
                        },
                        _ => HyperlinkCapability::Unconfirmed,
                    },
                },
                "{program}, {term}"
            );
            assert_eq!(
                env.capabilities(),
                Environment::from_pairs(&[("TERM_PROGRAM", program), ("TERM", term)])
                    .capabilities(),
            );
        }
    }

    #[test]
    fn tmux_outer_program_provides_capabilities() {
        for (program, supports_apc, nerd_font, symbols_for_legacy_computing) in [
            ("ghostty", true, true, true),
            ("WezTerm", true, true, false),
            ("Apple_Terminal", false, false, false),
            ("gnome-terminal", true, false, true),
            ("vscode", true, false, true),
        ] {
            let env =
                Environment::from_pairs(&[("TERM_PROGRAM", "tmux"), ("TERM", "tmux-256color")])
                    .with_clients(vec![
                        Environment::from_pairs(&[("TERM_PROGRAM", program)]).capabilities()
                    ]);
            assert_eq!(
                env.capabilities(),
                Capabilities {
                    osc52: matches!(program, "WezTerm" | "ghostty" | "vscode"),
                    kitty_clipboard_protocol: program == "ghostty",
                    notifications: if matches!(program, "WezTerm" | "ghostty") {
                        super::super::NotificationProtocols::SIMPLE
                    } else {
                        Default::default()
                    },
                    local: false,
                    supports_apc,
                    nerd_font,
                    symbols_for_legacy_computing,
                    osc8: match program {
                        "Apple_Terminal" => HyperlinkCapability::Unconfirmed,
                        "gnome-terminal" => HyperlinkCapability::Confirmed {
                            open_hint: "Ctrl-Click to open"
                        },
                        "ghostty" => HyperlinkCapability::Confirmed {
                            open_hint: "Ctrl-Shift-Click to open (Cmd-Shift-Click on macOS)"
                        },
                        "WezTerm" => HyperlinkCapability::Confirmed {
                            open_hint: "Shift-Click to open"
                        },
                        _ => HyperlinkCapability::Confirmed {
                            open_hint: "Ctrl-Click to open (Cmd-Click on macOS)"
                        },
                    },
                }
            );
        }
    }

    #[test]
    fn every_attached_client_must_support_a_capability() {
        let ghostty = Environment::from_pairs(&[("TERM_PROGRAM", "ghostty")]).capabilities();
        let wezterm = Environment::from_pairs(&[("TERM_PROGRAM", "WezTerm")]).capabilities();
        let apple = Environment::from_pairs(&[("TERM_PROGRAM", "Apple_Terminal")]).capabilities();
        for (clients, expected) in [
            (vec![ghostty], ghostty),
            (
                vec![ghostty, ghostty],
                Capabilities {
                    osc8: HyperlinkCapability::ConfirmedButUnhintable,
                    ..ghostty
                },
            ),
            (
                vec![ghostty, wezterm],
                Capabilities {
                    osc8: HyperlinkCapability::ConfirmedButUnhintable,
                    ..wezterm
                },
            ),
            (vec![ghostty, apple], apple),
            (vec![Capabilities::default()], Capabilities::default()),
            (
                vec![ghostty, Capabilities::default()],
                Capabilities::default(),
            ),
            (vec![], Capabilities::default()),
        ] {
            // A pane inherited Ghostty at startup; clients may since have changed.
            let env = Environment::from_pairs(&[("TERM_PROGRAM", "ghostty")]).with_clients(clients);
            assert_eq!(env.capabilities(), expected);
            assert!(!env.can_probe_glyphs());
        }
    }
}
