//! Native application menu (macOS). Items that navigate emit `menu://<id>`
//! events which the renderer handles (navigation, sidebar toggle). On Windows
//! the native title bar has no menu bar; the same actions use in-app shortcuts.

use tauri::menu::{AboutMetadata, Menu, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Runtime};

pub const NAV_ITEMS: [(&str, &str, &str); 8] = [
    ("go:overview", "Overview", "CmdOrCtrl+1"),
    ("go:courses", "Courses", "CmdOrCtrl+2"),
    ("go:planner", "Planner", "CmdOrCtrl+3"),
    ("go:assignments", "Assignments", "CmdOrCtrl+4"),
    ("go:timer", "Timer", "CmdOrCtrl+5"),
    ("go:analytics", "Analytics", "CmdOrCtrl+6"),
    ("go:revision", "Revision", "CmdOrCtrl+7"),
    ("go:cheatsheets", "Cheat Sheets", "CmdOrCtrl+8"),
];

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let settings = MenuItemBuilder::with_id("go:settings", "Settings…").accelerator("CmdOrCtrl+,").build(app)?;
    let app_menu = SubmenuBuilder::new(app, "StudySpace")
        .item(&PredefinedMenuItem::about(app, Some("About StudySpace"), Some(AboutMetadata::default()))?)
        .separator()
        .item(&settings)
        .separator()
        .item(&PredefinedMenuItem::services(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::hide(app, None)?)
        .item(&PredefinedMenuItem::hide_others(app, None)?)
        .item(&PredefinedMenuItem::show_all(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::quit(app, None)?)
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .item(&PredefinedMenuItem::undo(app, None)?)
        .item(&PredefinedMenuItem::redo(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::cut(app, None)?)
        .item(&PredefinedMenuItem::copy(app, None)?)
        .item(&PredefinedMenuItem::paste(app, None)?)
        .item(&PredefinedMenuItem::select_all(app, None)?)
        .build()?;
    let toggle_sidebar = MenuItemBuilder::with_id("view:toggle-sidebar", "Toggle Sidebar").accelerator("Ctrl+CmdOrCtrl+S").build(app)?;
    let view = SubmenuBuilder::new(app, "View")
        .item(&toggle_sidebar)
        .separator()
        .item(&PredefinedMenuItem::fullscreen(app, None)?)
        .build()?;
    let mut go = SubmenuBuilder::new(app, "Go");
    for (id, label, accel) in NAV_ITEMS {
        go = go.item(&MenuItemBuilder::with_id(id, label).accelerator(accel).build(app)?);
    }
    let go = go.build()?;
    let timer_toggle = MenuItemBuilder::with_id("study:timer-toggle", "Start or Pause Timer").accelerator("CmdOrCtrl+Shift+T").build(app)?;
    let study = SubmenuBuilder::new(app, "Study").item(&timer_toggle).build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .item(&PredefinedMenuItem::minimize(app, None)?)
        .item(&PredefinedMenuItem::maximize(app, Some("Zoom"))?)
        .separator()
        .item(&PredefinedMenuItem::close_window(app, None)?)
        .build()?;
    Menu::with_items(app, &[&app_menu, &edit, &view, &go, &study, &window])
}

/// Forward custom menu item clicks to the renderer.
pub fn forward_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    if id.starts_with("go:") || id.starts_with("view:") || id.starts_with("study:") {
        let _ = app.emit("menu", id.to_string());
    }
}
