use async_trait::async_trait;
use macroquad::{camera::Camera2D, math::Rect};

use crate::{
    ClientId, Prefabs, font_loader::FontLoader, material_loader::MaterialLoader, space::Space,
    texture_loader::ClientTextureLoader, tile::Tile,
};

// we dont use the traditional tick context for draw calls because the draw order is independent of object hierarchy
pub struct DrawContext<'a> {
    pub space: &'a Space,
    pub textures: &'a ClientTextureLoader,
    pub prefabs: &'a Prefabs,
    pub fonts: &'a FontLoader,
    pub materials: &'a MaterialLoader,
    pub camera_rect: &'a Rect,
    pub tiles: &'a Vec<Vec<Option<Tile>>>,
    pub elapsed_time: &'a web_time::Duration,
    pub default_camera: &'a Camera2D,
    pub editor: bool,
    pub id: ClientId,
}
#[async_trait]
pub trait Drawable {
    async fn draw(&mut self, draw_context: &DrawContext);

    fn draw_layer(&self) -> u32;
}
