// SPDX-License-Identifier: GPL-3.0-only
//! Manage the optional RDP service in the current user's graphical session.
use cosmic::widget::{button, settings, text, toggler};
use cosmic::{Apply, Element, Task};
use cosmic_settings_page::{self as page, Section, section};
use slotmap::SlotMap;
use std::path::PathBuf;
use tokio::process::Command;

const UNIT: &str = "cosmic-ext-rdp-server.service";

pub fn editor() -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    std::env::home_dir()
        .map(|home| home.join(".local/bin"))
        .into_iter()
        .chain([PathBuf::from("/usr/local/bin"), PathBuf::from("/usr/bin")])
        .map(|bin| bin.join("cosmic-ext-rdp-settings"))
        .find(|path| {
            path.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

#[derive(Clone, Debug)]
pub enum Message {
    Refresh,
    Toggle(bool),
    Status(Result<bool, String>),
    Configure,
    EditorClosed(bool),
}

#[derive(Default)]
pub struct Page {
    active: Option<bool>,
    pending: bool,
    error: Option<String>,
}

impl page::AutoBind<crate::pages::Message> for Page {}

impl page::Page<crate::pages::Message> for Page {
    fn info(&self) -> page::Info {
        page::Info::new(
            "remote-desktop",
            "preferences-desktop-remote-desktop-symbolic",
        )
        .title(fl!("rdp-title"))
        .description(fl!("rdp-description"))
    }

    fn on_enter(&mut self) -> Task<crate::pages::Message> {
        self.update(Message::Refresh)
    }

    fn subscription(
        &self,
        _core: &cosmic::Core,
    ) -> cosmic::iced::Subscription<crate::pages::Message> {
        cosmic::iced::time::every(std::time::Duration::from_secs(3))
            .map(|_| crate::pages::Message::RemoteDesktop(Message::Refresh))
    }

    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<crate::pages::Message>>,
    ) -> Option<page::Content> {
        crate::slab!(descriptions {
            share = fl!("rdp-share");
            details = fl!("rdp-description");
            preferences = fl!("rdp-preferences");
        });
        let section =
            Section::default()
                .descriptions(descriptions)
                .view::<Page>(move |_, page, section| {
                    let desc = &section.descriptions;
                    let toggle = toggler(page.active.unwrap_or(false)).on_toggle_maybe(
                        page.active
                            .filter(|_| !page.pending)
                            .map(|_| Message::Toggle),
                    );
                    let mut body = settings::section()
                        .add(
                            settings::item::builder(&*desc[share])
                                .description(&*desc[details])
                                .flex_control(toggle),
                        )
                        .add(settings::item(
                            &*desc[preferences],
                            button::standard(fl!("rdp-configure")).on_press(Message::Configure),
                        ));
                    if let Some(error) = &page.error {
                        body = body.add(text::body(error.as_str()));
                    }
                    body.apply(Element::from)
                        .map(crate::pages::Message::RemoteDesktop)
                });
        Some(vec![sections.insert(section)])
    }
}

impl Page {
    pub fn update(&mut self, message: Message) -> Task<crate::pages::Message> {
        match message {
            Message::Configure => {
                self.error = None;
                if let Some(path) = editor() {
                    return Task::future(async move {
                        let ok = Command::new(path).status().await.is_ok_and(|s| s.success());
                        crate::pages::Message::RemoteDesktop(Message::EditorClosed(ok))
                    });
                }
                self.error = Some(fl!("rdp-editor-error"));
            }
            Message::EditorClosed(ok) => {
                if !ok {
                    self.error = Some(fl!("rdp-editor-error"));
                }
            }
            Message::Status(result) => {
                self.pending = false;
                match result {
                    Ok(active) => {
                        self.active = Some(active);
                        if active {
                            self.error = None;
                        }
                    }
                    Err(reason) => {
                        self.active = None;
                        self.error = Some(reason);
                    }
                }
            }
            Message::Toggle(_) | Message::Refresh if self.pending => {}
            Message::Toggle(_) | Message::Refresh => {
                self.pending = true;
                let action = if let Message::Toggle(enable) = message {
                    self.error = None;
                    Some(if enable { "start" } else { "stop" })
                } else {
                    None
                };
                return Task::future(async move {
                    crate::pages::Message::RemoteDesktop(Message::Status(control(action).await))
                });
            }
        }
        Task::none()
    }
}

/// Never enable autostart or modify a system service.
async fn control(action: Option<&str>) -> Result<bool, String> {
    if let Some(action) = action {
        let out = Command::new("systemctl")
            .args(["--user", action, UNIT])
            .output()
            .await
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            tracing::warn!("RDP service: {}", String::from_utf8_lossy(&out.stderr));
            return Err(fl!("rdp-service-error"));
        }
    }
    let state = Command::new("systemctl")
        .args(["--user", "show", "--property=ActiveState", "--value", UNIT])
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !state.status.success() {
        return Err(fl!("rdp-service-error"));
    }
    match state.stdout.trim_ascii() {
        b"active" | b"activating" | b"reloading" => Ok(true),
        b"inactive" | b"deactivating" => Ok(false),
        b"failed" => Ok(false),
        _ => Err(fl!("rdp-service-error")),
    }
}
