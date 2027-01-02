//! Bandeja del sistema para ORBIS.
//!
//! El icono vive mientras exista `TrayHandle`. Los eventos llegan por canales
//! para que la ventana siga siendo la única dueña del estado de la interfaz.

use eframe::egui;
use std::sync::mpsc;
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const ID_SHOW: &str = "orbis.show";
const ID_HIDE: &str = "orbis.hide";
const ID_CHECK_UPDATES: &str = "orbis.check-updates";
const ID_QUIT: &str = "orbis.quit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Hide,
    CheckUpdates,
    Quit,
}

pub struct TrayHandle {
    _icon: TrayIcon,
}

impl TrayHandle {
    pub fn install(ctx: &egui::Context) -> Result<(Self, mpsc::Receiver<TrayAction>), String> {
        let icon_bytes = include_bytes!("../assets/icon.png");
        let image = image::load_from_memory(icon_bytes)
            .map_err(|error| format!("No se pudo cargar el icono de la bandeja: {error}."))?
            .to_rgba8();
        let (width, height) = image.dimensions();
        let icon = Icon::from_rgba(image.into_raw(), width, height)
            .map_err(|error| format!("No se pudo preparar el icono de la bandeja: {error}."))?;

        let menu = Menu::new();
        let show = MenuItem::with_id(ID_SHOW, "Mostrar ORBIS", true, None);
        let hide = MenuItem::with_id(ID_HIDE, "Ocultar ventana", true, None);
        let check_updates = MenuItem::with_id(ID_CHECK_UPDATES, "Buscar actualizaciones", true, None);
        let quit = MenuItem::with_id(ID_QUIT, "Salir de ORBIS", true, None);
        let separator_a = PredefinedMenuItem::separator();
        let separator_b = PredefinedMenuItem::separator();
        menu.append_items(&[
            &show,
            &hide,
            &separator_a,
            &check_updates,
            &separator_b,
            &quit,
        ])
        .map_err(|error| format!("No se pudo construir el menú de la bandeja: {error}."))?;

        let icon = TrayIconBuilder::new()
            .with_id("orbis-tray")
            .with_tooltip("ORBIS · descargador local")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_menu_on_right_click(true)
            .build()
            .map_err(|error| format!("Windows no permitió crear la bandeja del sistema: {error}."))?;

        let (tx, rx) = mpsc::channel::<TrayAction>();
        let menu_tx = tx.clone();
        let menu_ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Some(action) = action_for_menu(&event.id.0) {
                let _ = menu_tx.send(action);
                menu_ctx.request_repaint();
            }
        })));

        let tray_tx = tx;
        let tray_ctx = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            let show = matches!(
                event,
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } | TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            );
            if show {
                let _ = tray_tx.send(TrayAction::Show);
                tray_ctx.request_repaint();
            }
        }));

        Ok((Self { _icon: icon }, rx))
    }
}

fn action_for_menu(id: &str) -> Option<TrayAction> {
    match id {
        ID_SHOW => Some(TrayAction::Show),
        ID_HIDE => Some(TrayAction::Hide),
        ID_CHECK_UPDATES => Some(TrayAction::CheckUpdates),
        ID_QUIT => Some(TrayAction::Quit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_acciones_de_bandeja_se_asignan_por_id_estable() {
        assert_eq!(action_for_menu(ID_SHOW), Some(TrayAction::Show));
        assert_eq!(action_for_menu(ID_HIDE), Some(TrayAction::Hide));
        assert_eq!(
            action_for_menu(ID_CHECK_UPDATES),
            Some(TrayAction::CheckUpdates)
        );
        assert_eq!(action_for_menu(ID_QUIT), Some(TrayAction::Quit));
        assert_eq!(action_for_menu("otro"), None);
    }
}
