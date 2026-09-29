use interceptors_lib::load_assets;
use macroquad::{
    input::show_mouse,
    miniquad::{
        conf::{Icon, Platform},
        window::request_quit,
    },
    prelude::ImageFormat,
    texture::Image,
    window::Conf,
};

use crate::{
    client::Client,
    main_menu::{MainMenu, MainMenuResult},
};

mod client;
mod main_menu;
mod shaders;

#[cfg(target_family = "wasm")]
unsafe extern "C" {
    fn __wasm_call_ctors();
}

fn load_img(bytes: &'static [u8]) -> Image {
    return Image::from_file_with_format(bytes, Some(ImageFormat::Png)).unwrap();
}

fn populate_array(img: Image, array: &mut [u8]) {
    let mut index: usize = 0;
    for pixel in img.get_image_data() {
        for value in pixel.iter() {
            array[index] = *value;
            index += 1;
        }
    }
}

pub fn set() -> Icon {
    let mut array_small: [u8; 1024] = [0; 1024];
    let mut array_medium: [u8; 4096] = [0; 4096];
    let mut array_big: [u8; 16384] = [0; 16384];

    populate_array(
        load_img(include_bytes!("../../assets/macos_icons/16.png")),
        &mut array_small,
    );
    populate_array(
        load_img(include_bytes!("../../assets/macos_icons/32.png")),
        &mut array_medium,
    );
    populate_array(
        load_img(include_bytes!("../../assets/macos_icons/64.png")),
        &mut array_big,
    );

    let custom_icon = Icon {
        small: array_small,
        medium: array_medium,
        big: array_big,
    };
    return custom_icon;
}

fn window_conf() -> Conf {
    let conf = Conf {
        window_title: "Interceptors".to_owned(),
        window_width: 1920,
        window_height: 1080,
        window_resizable: true,
        fullscreen: false,
        platform: Platform::default(),
        sample_count: 5,
        ..Default::default()
    };

    //conf.platform.swap_interval = Some(-1); // disable vsync
    conf
}
#[macroquad::main(window_conf)]
async fn main() {
    #[cfg(target_family = "wasm")]
    unsafe {
        __wasm_call_ctors();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pretty_env_logger::init_timed();

    #[cfg(target_arch = "wasm32")]
    wasm_logger::init(Config::default());

    #[cfg(feature = "discord")]
    {
        let client_id: i64 = 1461559630462451868;
        let sdk = DiscordSDK::new(&client_id.to_string()).unwrap();
        sdk.ready().await.unwrap();
    }


    let assets = load_assets().await;
    let mut main_menu = MainMenu::new(assets.clone()).await;

    show_mouse(false);

    let mut client = Client::connect(assets.clone()).await;

    client.run().await;

    match main_menu.run().await {
        MainMenuResult::Quit => {
            request_quit();
        }
        MainMenuResult::Connect => {
            let mut client = Client::connect(assets.clone()).await;

            client.run().await;
        }
    }
}
