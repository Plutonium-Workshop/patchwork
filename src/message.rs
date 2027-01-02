//! The root message type. Each feature owns a message enum in `state.rs`; the root
//! `Message` routes them to the matching update handler.

use crate::state::*;
use iced::keyboard;
use iced::window;
use std::time::Instant;

#[derive(Debug, Clone)]
pub enum Message {
    Tick(Instant),
    /// 30 fps frame tick used only while a short animation is running.
    AnimTick(Instant),
    TermEvent(crate::terminal::TermEvent),
    Keyboard(keyboard::Event),
    WindowEvent(window::Id, window::Event),
    WindowId(Option<window::Id>),
    OpenUrl(String),
    WindowDrag,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    Nav(Route),
    NavBack,
    SidebarToggle,
    Palette(PaletteMsg),
    Tutorial(TutorialMsg),
    GlobalSearchChanged(String),
    GlobalSearchSubmit,
    ToastDismiss(u64),
    Modal(ModalMsg),
    Command(CommandId),
    Login(LoginMsg),
    Repos(ReposMsg),
    Remote(RemoteMsg),
    Issue(IssueMsg),
    Pull(PullMsg),
    Issues(IssuesMsg),
    Pulls(PullsMsg),
    Actions(ActionsMsg),
    Notifications(NotificationsMsg),
    Search(SearchMsg),
    Social(SocialMsg),
    Activity(ActivityMsg),
    Local(LocalMsg),
    History(HistoryMsg),
    Compare(CompareMsg),
    Workspace(WorkspaceMsg),
    TerminalUi(TerminalMsg),
    Editor(EditorMsg),
    SettingsUi(SettingsMsg),
    Update(UpdateMsg),
    Ports(PortsMsg),
    CloneStarted(Result<(), String>),
    CloneEvent(crate::clone::CloneEvent),
    ChainPushProgress(crate::git::ChainPushProgress),
    GitHistory(GitHistoryMsg),
    Templates(TemplatesMsg),
    Cloudflare(CloudflareMsg),
    AvatarLoaded { url: String, result: Result<Vec<u8>, String> },
    MarkdownImageLoaded(String),
    InboxCheck,
}
