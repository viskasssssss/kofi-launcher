mod microsoft;
mod minecraft;
mod skin;

use slint::{ComponentHandle, Image};

slint::include_modules!();

const CLIENT_ID: &str = "a5044a46-4b2b-4156-9a7e-e906a0db153f";

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;

    let ui_handle = ui.as_weak();
    ui.on_avatar_clicked(move || {
        let Some(ui) = ui_handle.upgrade() else { return; };

        if ui.get_signed_in() {
            ui.set_signed_in(false);
            ui.set_avatar(Image::default());
            ui.set_error_message("".into());
            return;
        }
        if ui.get_signing_in() {
            return;
        }

        ui.set_signing_in(true);
        ui.set_error_message("".into());

        let ui_handle = ui.as_weak();
        std::thread::spawn(move || {
            let result = load_avatar();
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = ui_handle.upgrade() else { return; };
                ui.set_signing_in(false);
                match result {
                    Ok((name, pixels)) => {
                        println!("Signed in as {name}");
                        ui.set_avatar(skin::display_image(pixels));
                        ui.set_signed_in(true);
                    }
                    Err(message) => {
                        eprintln!("Sign-in failed: {message}");
                        ui.set_error_message(message.into());
                    }
                }
            });
        });
    });

    let ui_handle = ui.as_weak();
    ui.on_instance_selected(move |index| {
        if ui_handle.upgrade().is_some() {
            println!("Selected instance: {index}");
        }
    });

    ui.run()
}

fn load_avatar() -> Result<(String, Vec<u8>), String> {
    let session = microsoft::sign_in(CLIENT_ID)?;
    let account = minecraft::load_account(&session.access_token)?;
    let pixels = skin::head_pixels(&account.skin_png)?;
    Ok((account.name, pixels))
}
